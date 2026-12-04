use crate::auth::AuthUser;
use crate::routes::settings::load_settings_map;
use crate::state::AppState;
use axum::{
    extract::{Query, State},
    http::{header, StatusCode},
    response::IntoResponse,
    routing::get,
    Json, Router,
};
use chrono::{Datelike, NaiveDate, NaiveTime};
use rust_xlsxwriter::{Color, Format, FormatAlign, FormatBorder, Workbook};
use serde::{Deserialize, Serialize};
use sqlx::{FromRow, SqlitePool};
use std::collections::BTreeMap;

#[derive(Serialize, Clone, Debug)]
pub struct DailyReportRow {
    pub emp_code: String,
    pub full_name: String,
    pub department: String,
    pub date: String,
    pub weekday: String,
    pub in_times: Vec<String>,
    pub out_times: Vec<String>,
}

#[derive(Serialize)]
pub struct ReportResponse {
    pub split_time: String,
    pub max_in: usize,
    pub max_out: usize,
    pub rows: Vec<DailyReportRow>,
}

#[derive(Serialize)]
pub struct MonthlySummaryRow {
    pub emp_code: String,
    pub full_name: String,
    pub department: String,
    pub days_present: usize,
    pub total_punches: usize,
}

#[derive(Serialize)]
pub struct MonthlyReportResponse {
    pub month: String,
    pub split_time: String,
    pub max_in: usize,
    pub max_out: usize,
    pub summary: Vec<MonthlySummaryRow>,
    pub details: Vec<DailyReportRow>,
}

#[derive(Deserialize)]
pub struct DailyQuery {
    pub from_date: Option<String>,
    pub to_date: Option<String>,
    pub date: Option<String>,
    pub department: Option<String>,
}

#[derive(Deserialize)]
pub struct MonthlyQuery {
    pub month: String, // YYYY-MM
    pub department: Option<String>,
}

#[derive(Deserialize)]
pub struct EmployeeMonthlyQuery {
    pub emp_code: Option<String>,
    pub emp_codes: Option<String>, // Danh sách cách nhau bởi dấu phẩy, VD: "101,102"
    pub month: String,             // YYYY-MM
}

#[derive(Serialize)]
pub struct EmployeeMonthlySheet {
    pub emp_code: String,
    pub full_name: String,
    pub department: String,
    pub rows: Vec<DailyReportRow>,
}

#[derive(Serialize)]
pub struct MultiEmployeeReportResponse {
    pub month: String,
    pub split_time: String,
    pub max_in: usize,
    pub max_out: usize,
    pub employees: Vec<EmployeeMonthlySheet>,
}

#[derive(FromRow)]
struct EmpRow {
    emp_code: String,
    full_name: String,
    department: String,
}

#[derive(FromRow)]
struct LogRow {
    emp_code: String,
    punch_time: String,
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/api/reports/daily", get(daily_report))
        .route("/api/reports/monthly", get(monthly_report))
        .route("/api/reports/employee", get(employee_monthly_report))
        .route("/api/reports/export/daily", get(export_daily_excel))
        .route("/api/reports/export/monthly", get(export_monthly_excel))
        .route("/api/reports/export/employee", get(export_employee_excel))
}

fn vietnamese_weekday(d: NaiveDate) -> &'static str {
    match d.weekday() {
        chrono::Weekday::Mon => "Thứ 2",
        chrono::Weekday::Tue => "Thứ 3",
        chrono::Weekday::Wed => "Thứ 4",
        chrono::Weekday::Thu => "Thứ 5",
        chrono::Weekday::Fri => "Thứ 6",
        chrono::Weekday::Sat => "Thứ 7",
        chrono::Weekday::Sun => "Chủ nhật",
    }
}

/// Phân loại danh sách giờ chấm (đã sắp xếp tăng dần) theo mốc giờ (VD "12:00")
pub fn split_in_out(times: &[String], split_time_hm: &str) -> (Vec<String>, Vec<String>) {
    let cutoff = NaiveTime::parse_from_str(split_time_hm.trim(), "%H:%M")
        .unwrap_or_else(|_| NaiveTime::from_hms_opt(12, 0, 0).unwrap());

    let mut ins = Vec::new();
    let mut outs = Vec::new();

    for t in times {
        let time_part = t.split_whitespace().nth(1).unwrap_or(t.as_str());
        let parsed = NaiveTime::parse_from_str(time_part, "%H:%M:%S")
            .or_else(|_| NaiveTime::parse_from_str(time_part, "%H:%M"));
        let display = time_part.get(0..5).unwrap_or(time_part).to_string();

        if let Ok(nt) = parsed {
            if nt < cutoff {
                ins.push(display);
            } else {
                outs.push(display);
            }
        }
    }
    (ins, outs)
}

async fn get_split_time(pool: &SqlitePool) -> String {
    load_settings_map(pool)
        .await
        .ok()
        .and_then(|m| m.get("split_time").cloned())
        .unwrap_or_else(|| "12:00".to_string())
}

async fn build_daily_rows(
    pool: &SqlitePool,
    date_str: &str,
    department: &str,
) -> anyhow::Result<(String, usize, usize, Vec<DailyReportRow>)> {
    let split_time = get_split_time(pool).await;
    let d = NaiveDate::parse_from_str(date_str.trim(), "%Y-%m-%d")?;
    let weekday = vietnamese_weekday(d).to_string();

    let employees = sqlx::query_as::<_, EmpRow>(
        "SELECT emp_code, full_name, department FROM employees
         WHERE is_deleted = 0 AND status = 'active' AND (? = '' OR department = ?)
         ORDER BY emp_code ASC",
    )
    .bind(department)
    .bind(department)
    .fetch_all(pool)
    .await?;

    let from_dt = format!("{} 00:00:00", date_str.trim());
    let to_dt = format!("{} 23:59:59", date_str.trim());
    let logs = sqlx::query_as::<_, LogRow>(
        "SELECT emp_code, punch_time FROM attendance_logs
         WHERE punch_time >= ? AND punch_time <= ?
         ORDER BY punch_time ASC",
    )
    .bind(&from_dt)
    .bind(&to_dt)
    .fetch_all(pool)
    .await?;

    let mut log_map: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for l in logs {
        log_map.entry(l.emp_code).or_default().push(l.punch_time);
    }

    let mut max_in = 3usize;
    let mut max_out = 3usize;
    let mut rows = Vec::with_capacity(employees.len());

    for emp in employees {
        let times = log_map.get(&emp.emp_code).map(|v| v.as_slice()).unwrap_or(&[]);
        let (in_times, out_times) = split_in_out(times, &split_time);
        max_in = max_in.max(in_times.len());
        max_out = max_out.max(out_times.len());
        rows.push(DailyReportRow {
            emp_code: emp.emp_code,
            full_name: emp.full_name,
            department: emp.department,
            date: date_str.trim().to_string(),
            weekday: weekday.clone(),
            in_times,
            out_times,
        });
    }

    Ok((split_time, max_in, max_out, rows))
}

fn month_bounds(month: &str) -> anyhow::Result<(NaiveDate, NaiveDate)> {
    let first = NaiveDate::parse_from_str(&format!("{}-01", month.trim()), "%Y-%m-%d")?;
    let next_month = if first.month() == 12 {
        NaiveDate::from_ymd_opt(first.year() + 1, 1, 1).unwrap()
    } else {
        NaiveDate::from_ymd_opt(first.year(), first.month() + 1, 1).unwrap()
    };
    let last = next_month.pred_opt().unwrap();
    Ok((first, last))
}

async fn build_monthly_data(
    pool: &SqlitePool,
    month: &str,
    department: &str,
) -> anyhow::Result<MonthlyReportResponse> {
    let split_time = get_split_time(pool).await;
    let (first, last) = month_bounds(month)?;

    let employees = sqlx::query_as::<_, EmpRow>(
        "SELECT emp_code, full_name, department FROM employees
         WHERE is_deleted = 0 AND status = 'active' AND (? = '' OR department = ?)
         ORDER BY emp_code ASC",
    )
    .bind(department)
    .bind(department)
    .fetch_all(pool)
    .await?;

    let from_dt = format!("{} 00:00:00", first.format("%Y-%m-%d"));
    let to_dt = format!("{} 23:59:59", last.format("%Y-%m-%d"));

    let logs = sqlx::query_as::<_, LogRow>(
        "SELECT emp_code, punch_time FROM attendance_logs
         WHERE punch_time >= ? AND punch_time <= ?
         ORDER BY punch_time ASC",
    )
    .bind(&from_dt)
    .bind(&to_dt)
    .fetch_all(pool)
    .await?;

    // Map (emp_code, date) -> Vec<punch_time>
    let mut by_emp_date: BTreeMap<(String, String), Vec<String>> = BTreeMap::new();
    for l in logs {
        let d_str = l.punch_time.get(0..10).unwrap_or("").to_string();
        by_emp_date
            .entry((l.emp_code, d_str))
            .or_default()
            .push(l.punch_time);
    }

    let mut max_in = 3usize;
    let mut max_out = 3usize;
    let mut summary = Vec::with_capacity(employees.len());
    let mut details = Vec::new();

    for emp in &employees {
        let mut days_present = 0usize;
        let mut total_punches = 0usize;
        let mut cur = first;
        while cur <= last {
            let d_str = cur.format("%Y-%m-%d").to_string();
            if let Some(times) = by_emp_date.get(&(emp.emp_code.clone(), d_str.clone())) {
                days_present += 1;
                total_punches += times.len();
                let (in_times, out_times) = split_in_out(times, &split_time);
                max_in = max_in.max(in_times.len());
                max_out = max_out.max(out_times.len());
                details.push(DailyReportRow {
                    emp_code: emp.emp_code.clone(),
                    full_name: emp.full_name.clone(),
                    department: emp.department.clone(),
                    date: d_str,
                    weekday: vietnamese_weekday(cur).to_string(),
                    in_times,
                    out_times,
                });
            }
            cur = cur.succ_opt().unwrap();
        }
        summary.push(MonthlySummaryRow {
            emp_code: emp.emp_code.clone(),
            full_name: emp.full_name.clone(),
            department: emp.department.clone(),
            days_present,
            total_punches,
        });
    }

    Ok(MonthlyReportResponse {
        month: month.trim().to_string(),
        split_time,
        max_in,
        max_out,
        summary,
        details,
    })
}

async fn build_employee_monthly_rows(
    pool: &SqlitePool,
    emp_code: &str,
    month: &str,
) -> anyhow::Result<(String, usize, usize, Vec<DailyReportRow>)> {
    let split_time = get_split_time(pool).await;
    let (first, last) = month_bounds(month)?;

    let emp = sqlx::query_as::<_, EmpRow>(
        "SELECT emp_code, full_name, department FROM employees WHERE emp_code = ?",
    )
    .bind(emp_code.trim())
    .fetch_optional(pool)
    .await?
    .unwrap_or(EmpRow {
        emp_code: emp_code.trim().to_string(),
        full_name: emp_code.trim().to_string(),
        department: String::new(),
    });

    let from_dt = format!("{} 00:00:00", first.format("%Y-%m-%d"));
    let to_dt = format!("{} 23:59:59", last.format("%Y-%m-%d"));

    let logs = sqlx::query_as::<_, LogRow>(
        "SELECT emp_code, punch_time FROM attendance_logs
         WHERE emp_code = ? AND punch_time >= ? AND punch_time <= ?
         ORDER BY punch_time ASC",
    )
    .bind(emp_code.trim())
    .bind(&from_dt)
    .bind(&to_dt)
    .fetch_all(pool)
    .await?;

    let mut by_date: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for l in logs {
        let d_str = l.punch_time.get(0..10).unwrap_or("").to_string();
        by_date.entry(d_str).or_default().push(l.punch_time);
    }

    let mut max_in = 3usize;
    let mut max_out = 3usize;
    let mut rows = Vec::new();
    let mut cur = first;
    while cur <= last {
        let d_str = cur.format("%Y-%m-%d").to_string();
        let times = by_date.get(&d_str).map(|v| v.as_slice()).unwrap_or(&[]);
        let (in_times, out_times) = split_in_out(times, &split_time);
        max_in = max_in.max(in_times.len());
        max_out = max_out.max(out_times.len());
        rows.push(DailyReportRow {
            emp_code: emp.emp_code.clone(),
            full_name: emp.full_name.clone(),
            department: emp.department.clone(),
            date: d_str,
            weekday: vietnamese_weekday(cur).to_string(),
            in_times,
            out_times,
        });
        cur = cur.succ_opt().unwrap();
    }

    Ok((split_time, max_in, max_out, rows))
}

fn resolve_daily_range(q: &DailyQuery) -> (String, String) {
    let today = chrono::Local::now().format("%Y-%m-%d").to_string();
    let from = q
        .from_date
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .or(q.date.as_deref().filter(|s| !s.trim().is_empty()))
        .unwrap_or(&today)
        .trim()
        .to_string();
    let to = q
        .to_date
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(&from)
        .trim()
        .to_string();
    (from, to)
}

async fn build_daily_range_rows(
    pool: &SqlitePool,
    from_date: &str,
    to_date: &str,
    department: &str,
) -> anyhow::Result<(String, usize, usize, Vec<DailyReportRow>)> {
    let d_from = NaiveDate::parse_from_str(from_date.trim(), "%Y-%m-%d")?;
    let d_to = NaiveDate::parse_from_str(to_date.trim(), "%Y-%m-%d")?;
    if d_to < d_from {
        anyhow::bail!("Đến ngày phải lớn hơn hoặc bằng Từ ngày");
    }
    if (d_to - d_from).num_days() > 366 {
        anyhow::bail!("Khoảng ngày báo cáo tối đa 366 ngày");
    }

    let mut split_time = get_split_time(pool).await;
    let mut max_in = 3usize;
    let mut max_out = 3usize;
    let mut all_rows = Vec::new();
    let mut cur = d_from;
    while cur <= d_to {
        let ds = cur.format("%Y-%m-%d").to_string();
        let (st, mi, mo, mut day_rows) = build_daily_rows(pool, &ds, department).await?;
        split_time = st;
        max_in = max_in.max(mi);
        max_out = max_out.max(mo);
        all_rows.append(&mut day_rows);
        cur = cur.succ_opt().unwrap();
    }
    Ok((split_time, max_in, max_out, all_rows))
}

async fn daily_report(
    State(state): State<AppState>,
    _auth: AuthUser,
    Query(q): Query<DailyQuery>,
) -> Result<Json<ReportResponse>, (StatusCode, Json<serde_json::Value>)> {
    let pool = state.get_pool().await;
    let (from_date, to_date) = resolve_daily_range(&q);
    let (split_time, max_in, max_out, rows) =
        build_daily_range_rows(&pool, &from_date, &to_date, q.department.as_deref().unwrap_or(""))
            .await
            .map_err(|e| (StatusCode::BAD_REQUEST, Json(serde_json::json!({ "error": e.to_string() }))))?;

    Ok(Json(ReportResponse {
        split_time,
        max_in,
        max_out,
        rows,
    }))
}

async fn monthly_report(
    State(state): State<AppState>,
    _auth: AuthUser,
    Query(q): Query<MonthlyQuery>,
) -> Result<Json<MonthlyReportResponse>, (StatusCode, Json<serde_json::Value>)> {
    let pool = state.get_pool().await;
    let data = build_monthly_data(&pool, &q.month, q.department.as_deref().unwrap_or(""))
        .await
        .map_err(|e| (StatusCode::BAD_REQUEST, Json(serde_json::json!({ "error": e.to_string() }))))?;
    Ok(Json(data))
}

fn parse_emp_codes(q: &EmployeeMonthlyQuery) -> Vec<String> {
    let raw = q
        .emp_codes
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .or(q.emp_code.as_deref())
        .unwrap_or("");
    let mut out = Vec::new();
    for part in raw.split(',') {
        let code = part.trim();
        if !code.is_empty() && !out.iter().any(|x| x == code) {
            out.push(code.to_string());
        }
    }
    out
}

async fn build_multi_employee_reports(
    pool: &SqlitePool,
    emp_codes: &[String],
    month: &str,
) -> anyhow::Result<MultiEmployeeReportResponse> {
    if emp_codes.is_empty() {
        anyhow::bail!("Vui lòng chọn ít nhất 1 nhân viên");
    }
    let mut split_time = get_split_time(pool).await;
    let mut max_in = 3usize;
    let mut max_out = 3usize;
    let mut employees = Vec::with_capacity(emp_codes.len());

    for code in emp_codes {
        let (st, mi, mo, rows) = build_employee_monthly_rows(pool, code, month).await?;
        split_time = st;
        max_in = max_in.max(mi);
        max_out = max_out.max(mo);
        let (full_name, department) = rows
            .first()
            .map(|r| (r.full_name.clone(), r.department.clone()))
            .unwrap_or_else(|| (code.clone(), String::new()));
        employees.push(EmployeeMonthlySheet {
            emp_code: code.clone(),
            full_name,
            department,
            rows,
        });
    }

    Ok(MultiEmployeeReportResponse {
        month: month.trim().to_string(),
        split_time,
        max_in,
        max_out,
        employees,
    })
}

async fn employee_monthly_report(
    State(state): State<AppState>,
    _auth: AuthUser,
    Query(q): Query<EmployeeMonthlyQuery>,
) -> Result<Json<MultiEmployeeReportResponse>, (StatusCode, Json<serde_json::Value>)> {
    let pool = state.get_pool().await;
    let codes = parse_emp_codes(&q);
    let data = build_multi_employee_reports(&pool, &codes, &q.month)
        .await
        .map_err(|e| (StatusCode::BAD_REQUEST, Json(serde_json::json!({ "error": e.to_string() }))))?;

    Ok(Json(data))
}

struct ExcelFormats {
    company: Format,
    title: Format,
    meta: Format,
    header: Format,
    cell: Format,
    cell_center: Format,
    sunday: Format,
    sunday_center: Format,
    footer: Format,
}

fn excel_formats() -> ExcelFormats {
    ExcelFormats {
        company: Format::new()
            .set_bold()
            .set_font_size(11)
            .set_font_color(Color::RGB(0x0F172A)),
        title: Format::new()
            .set_bold()
            .set_font_size(15)
            .set_font_color(Color::RGB(0x1D63B8))
            .set_align(FormatAlign::Center),
        meta: Format::new()
            .set_italic()
            .set_font_size(10)
            .set_font_color(Color::RGB(0x475569)),
        header: Format::new()
            .set_bold()
            .set_background_color(Color::RGB(0x1D63B8))
            .set_font_color(Color::White)
            .set_align(FormatAlign::Center)
            .set_align(FormatAlign::VerticalCenter)
            .set_border(FormatBorder::Thin),
        cell: Format::new()
            .set_border(FormatBorder::Thin)
            .set_align(FormatAlign::VerticalCenter),
        cell_center: Format::new()
            .set_border(FormatBorder::Thin)
            .set_align(FormatAlign::Center)
            .set_align(FormatAlign::VerticalCenter),
        sunday: Format::new()
            .set_border(FormatBorder::Thin)
            .set_background_color(Color::RGB(0xFEE2E2))
            .set_font_color(Color::RGB(0x991B1B))
            .set_align(FormatAlign::VerticalCenter),
        sunday_center: Format::new()
            .set_border(FormatBorder::Thin)
            .set_background_color(Color::RGB(0xFEE2E2))
            .set_font_color(Color::RGB(0x991B1B))
            .set_align(FormatAlign::Center)
            .set_align(FormatAlign::VerticalCenter),
        footer: Format::new()
            .set_bold()
            .set_border(FormatBorder::Thin)
            .set_background_color(Color::RGB(0xF1F5F9)),
    }
}

async fn get_company_name(pool: &SqlitePool) -> String {
    sqlx::query_as::<_, (String,)>("SELECT value FROM settings WHERE key = 'company_name'")
        .fetch_optional(pool)
        .await
        .ok()
        .flatten()
        .map(|(v,)| v.trim().to_string())
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| "CÔNG TY / ĐƠN VỊ".to_string())
}

fn write_in_out_sheet(
    ws: &mut rust_xlsxwriter::Worksheet,
    company_name: &str,
    title: &str,
    subtitle: &str,
    _split_time: &str,
    max_in: usize,
    max_out: usize,
    rows: &[DailyReportRow],
) -> anyhow::Result<()> {
    let fmts = excel_formats();
    let mut headers = vec![
        "Ngày".to_string(),
        "Thứ".to_string(),
        "Mã NV".to_string(),
        "Họ tên".to_string(),
        "Phòng ban".to_string(),
    ];
    for i in 1..=max_in {
        headers.push(format!("Vào {}", i));
    }
    for i in 1..=max_out {
        headers.push(format!("Ra {}", i));
    }
    let last_col = (headers.len().saturating_sub(1)) as u16;
    let exported_at = chrono::Local::now().format("%d/%m/%Y %H:%M").to_string();

    ws.merge_range(0, 0, 0, last_col, &company_name.to_uppercase(), &fmts.company)?;
    ws.set_row_height(0, 20)?;
    ws.merge_range(1, 0, 1, last_col, title, &fmts.title)?;
    ws.set_row_height(1, 28)?;
    ws.merge_range(2, 0, 2, last_col, subtitle, &fmts.meta)?;
    ws.merge_range(
        3,
        0,
        3,
        last_col,
        &format!("Ngày xuất báo cáo: {}", exported_at),
        &fmts.meta,
    )?;

    ws.set_row_height(5, 24)?;
    for (c, h) in headers.iter().enumerate() {
        ws.write_string_with_format(5, c as u16, h, &fmts.header)?;
        let width = match c {
            0 => 13.0,
            1 => 12.0,
            2 => 12.0,
            3 => 25.0,
            4 => 20.0,
            _ => 10.5,
        };
        ws.set_column_width(c as u16, width)?;
    }

    let mut worked_count = 0usize;
    for (idx, r) in rows.iter().enumerate() {
        let row_idx = (idx + 6) as u32;
        ws.set_row_height(row_idx, 20)?;
        let is_sunday = r.weekday.eq_ignore_ascii_case("Chủ nhật") || r.weekday == "Chủ nhật";
        let f_txt = if is_sunday { &fmts.sunday } else { &fmts.cell };
        let f_ctr = if is_sunday { &fmts.sunday_center } else { &fmts.cell_center };
        if !r.in_times.is_empty() || !r.out_times.is_empty() {
            worked_count += 1;
        }

        ws.write_string_with_format(row_idx, 0, &r.date, f_ctr)?;
        ws.write_string_with_format(row_idx, 1, &r.weekday, f_ctr)?;
        ws.write_string_with_format(row_idx, 2, &r.emp_code, f_ctr)?;
        ws.write_string_with_format(row_idx, 3, &r.full_name, f_txt)?;
        ws.write_string_with_format(row_idx, 4, &r.department, f_txt)?;
        for i in 0..max_in {
            let val = r.in_times.get(i).map(|s| s.as_str()).unwrap_or("");
            ws.write_string_with_format(row_idx, (5 + i) as u16, val, f_ctr)?;
        }
        for i in 0..max_out {
            let val = r.out_times.get(i).map(|s| s.as_str()).unwrap_or("");
            ws.write_string_with_format(row_idx, (5 + max_in + i) as u16, val, f_ctr)?;
        }
    }

    let footer_row = (rows.len() + 6) as u32;
    ws.merge_range(
        footer_row,
        0,
        footer_row,
        last_col,
        &format!("Tổng số dòng: {}  |  Số dòng có dữ liệu chấm công: {}", rows.len(), worked_count),
        &fmts.footer,
    )?;
    Ok(())
}

fn xlsx_response(bytes: Vec<u8>, filename: &str) -> impl IntoResponse {
    (
        StatusCode::OK,
        [
            (
                header::CONTENT_TYPE,
                "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet".to_string(),
            ),
            (
                header::CONTENT_DISPOSITION,
                format!("attachment; filename=\"{}\"", filename),
            ),
        ],
        bytes,
    )
}

async fn export_daily_excel(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(q): Query<DailyQuery>,
) -> Result<impl IntoResponse, (StatusCode, Json<serde_json::Value>)> {
    let pool = state.get_pool().await;
    let dept_filter = q.department.as_deref().unwrap_or("").trim().to_string();
    let (from_date, to_date) = resolve_daily_range(&q);
    let (split_time, max_in, max_out, rows) =
        build_daily_range_rows(&pool, &from_date, &to_date, &dept_filter)
            .await
            .map_err(|e| (StatusCode::BAD_REQUEST, Json(serde_json::json!({ "error": e.to_string() }))))?;
    let company_name = get_company_name(&pool).await;

    let title = if from_date == to_date {
        format!("BÁO CÁO CHẤM CÔNG NGÀY {}", from_date)
    } else {
        format!("BÁO CÁO CHẤM CÔNG TỪ NGÀY {} ĐẾN NGÀY {}", from_date, to_date)
    };
    let subtitle = format!(
        "Phòng ban: {}  |  Tổng số bản ghi: {}",
        if dept_filter.is_empty() { "Tất cả phòng ban" } else { &dept_filter },
        rows.len()
    );
    let fname = if from_date == to_date {
        format!("bao_cao_ngay_{}.xlsx", from_date)
    } else {
        format!("bao_cao_ngay_{}_den_{}.xlsx", from_date, to_date)
    };

    let mut wb = Workbook::new();
    let ws = wb.add_worksheet();
    ws.set_name("Bao cao ngay").ok();
    write_in_out_sheet(ws, &company_name, &title, &subtitle, &split_time, max_in, max_out, &rows)
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "error": e.to_string() }))))?;

    let bytes = wb
        .save_to_buffer()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "error": e.to_string() }))))?;
    crate::routes::audit::record_audit(&pool, &auth.username, "Xuất báo cáo ngày Excel", &fname, &subtitle).await;
    Ok(xlsx_response(bytes, &fname))
}

async fn export_monthly_excel(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(q): Query<MonthlyQuery>,
) -> Result<impl IntoResponse, (StatusCode, Json<serde_json::Value>)> {
    let pool = state.get_pool().await;
    let dept_filter = q.department.as_deref().unwrap_or("").trim().to_string();
    let data = build_monthly_data(&pool, &q.month, &dept_filter)
        .await
        .map_err(|e| (StatusCode::BAD_REQUEST, Json(serde_json::json!({ "error": e.to_string() }))))?;
    let company_name = get_company_name(&pool).await;
    let dept_label = if dept_filter.is_empty() { "Tất cả phòng ban" } else { &dept_filter };
    let exported_at = chrono::Local::now().format("%d/%m/%Y %H:%M").to_string();

    let mut wb = Workbook::new();
    let fmts = excel_formats();

    // Sheet 1: Tổng hợp tháng
    let ws_sum = wb.add_worksheet();
    ws_sum.set_name("Tong hop thang").ok();
    ws_sum.merge_range(0, 0, 0, 4, &company_name.to_uppercase(), &fmts.company).ok();
    ws_sum.set_row_height(0, 20).ok();
    ws_sum
        .merge_range(1, 0, 1, 4, &format!("BẢNG TỔNG HỢP CHẤM CÔNG THÁNG {}", data.month), &fmts.title)
        .ok();
    ws_sum.set_row_height(1, 28).ok();
    ws_sum
        .merge_range(2, 0, 2, 4, &format!("Phòng ban: {}  |  Ngày xuất: {}", dept_label, exported_at), &fmts.meta)
        .ok();
    let sum_headers = ["Mã NV", "Họ tên", "Phòng ban", "Số ngày có chấm công", "Tổng lượt chấm"];
    ws_sum.set_row_height(4, 24).ok();
    for (c, h) in sum_headers.iter().enumerate() {
        ws_sum.write_string_with_format(4, c as u16, *h, &fmts.header).ok();
        let w = match c { 0 => 14.0, 1 => 26.0, 2 => 22.0, _ => 20.0 };
        ws_sum.set_column_width(c as u16, w).ok();
    }
    for (i, s) in data.summary.iter().enumerate() {
        let r = (i + 5) as u32;
        ws_sum.set_row_height(r, 20).ok();
        ws_sum.write_string_with_format(r, 0, &s.emp_code, &fmts.cell_center).ok();
        ws_sum.write_string_with_format(r, 1, &s.full_name, &fmts.cell).ok();
        ws_sum.write_string_with_format(r, 2, &s.department, &fmts.cell).ok();
        ws_sum.write_number_with_format(r, 3, s.days_present as f64, &fmts.cell_center).ok();
        ws_sum.write_number_with_format(r, 4, s.total_punches as f64, &fmts.cell_center).ok();
    }
    let sum_footer = (data.summary.len() + 5) as u32;
    ws_sum
        .merge_range(sum_footer, 0, sum_footer, 4, &format!("Tổng số nhân viên: {}", data.summary.len()), &fmts.footer)
        .ok();

    // Sheet 2: Chi tiết theo ngày
    let ws_det = wb.add_worksheet();
    ws_det.set_name("Chi tiet ngay").ok();
    write_in_out_sheet(
        ws_det,
        &company_name,
        &format!("CHI TIẾT CHẤM CÔNG THÁNG {}", data.month),
        &format!("Phòng ban: {}  |  Tổng số nhân viên: {}", dept_label, data.summary.len()),
        &data.split_time,
        data.max_in,
        data.max_out,
        &data.details,
    )
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "error": e.to_string() }))))?;

    let bytes = wb
        .save_to_buffer()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "error": e.to_string() }))))?;
    let m_fname = format!("bao_cao_thang_{}.xlsx", data.month);
    crate::routes::audit::record_audit(&pool, &auth.username, "Xuất báo cáo tháng Excel", &m_fname, dept_label).await;
    Ok(xlsx_response(bytes, &m_fname))
}

fn sanitize_sheet_name(raw: &str, used: &mut Vec<String>) -> String {
    let cleaned: String = raw
        .chars()
        .map(|c| match c {
            '\\' | '/' | '?' | '*' | '[' | ']' | ':' => '_',
            _ => c,
        })
        .collect();
    let base: String = cleaned.trim().chars().take(31).collect();
    let base = if base.is_empty() {
        "NhanVien".to_string()
    } else {
        base
    };

    let mut candidate = base.clone();
    let mut idx = 2usize;
    while used.iter().any(|u| u.eq_ignore_ascii_case(&candidate)) {
        let suffix = format!("_{}", idx);
        let max_len = 31usize.saturating_sub(suffix.len());
        let prefix: String = base.chars().take(max_len).collect();
        candidate = format!("{}{}", prefix, suffix);
        idx += 1;
    }
    used.push(candidate.clone());
    candidate
}

fn sanitize_filename_part(raw: &str) -> String {
    let ascii = crate::routes::employees::to_vietnamese_ascii(raw.trim());
    let mut out = String::with_capacity(ascii.len());
    let mut prev_underscore = false;
    for ch in ascii.chars() {
        if ch.is_ascii_alphanumeric() || ch == '-' {
            out.push(ch);
            prev_underscore = false;
        } else if !prev_underscore && !out.is_empty() {
            out.push('_');
            prev_underscore = true;
        }
    }
    let trimmed = out.trim_matches('_');
    if trimmed.is_empty() {
        "nhan_vien".to_string()
    } else {
        trimmed.to_string()
    }
}

fn build_single_employee_workbook(
    emp: &EmployeeMonthlySheet,
    month: &str,
    split_time: &str,
    max_in: usize,
    max_out: usize,
    company_name: &str,
) -> anyhow::Result<Vec<u8>> {
    let mut wb = Workbook::new();
    let mut used_names = Vec::new();
    let sheet_name = sanitize_sheet_name(&format!("{} - {}", emp.emp_code, emp.full_name), &mut used_names);
    let ws = wb.add_worksheet();
    ws.set_name(&sheet_name)?;
    let dept_str = if emp.department.trim().is_empty() { "-" } else { &emp.department };
    write_in_out_sheet(
        ws,
        company_name,
        &format!("BẢNG CHẤM CÔNG CÁ NHÂN THÁNG {}", month),
        &format!("Mã nhân viên: {}  |  Họ tên: {}  |  Phòng ban: {}", emp.emp_code, emp.full_name, dept_str),
        split_time,
        max_in,
        max_out,
        &emp.rows,
    )?;
    Ok(wb.save_to_buffer()?)
}

#[cfg(test)]
fn build_multi_employee_workbook(data: &MultiEmployeeReportResponse) -> anyhow::Result<Vec<u8>> {
    build_multi_employee_workbook_with_company(data, "CÔNG TY / ĐƠN VỊ")
}

#[cfg(test)]
fn build_multi_employee_workbook_with_company(
    data: &MultiEmployeeReportResponse,
    company_name: &str,
) -> anyhow::Result<Vec<u8>> {
    let mut wb = Workbook::new();
    let mut used_names = Vec::new();

    for emp in &data.employees {
        let sheet_name = sanitize_sheet_name(
            &format!("{} - {}", emp.emp_code, emp.full_name),
            &mut used_names,
        );
        let ws = wb.add_worksheet();
        ws.set_name(&sheet_name)?;
        let dept_str = if emp.department.trim().is_empty() { "-" } else { &emp.department };
        write_in_out_sheet(
            ws,
            company_name,
            &format!("BẢNG CHẤM CÔNG CÁ NHÂN THÁNG {}", data.month),
            &format!("Mã nhân viên: {}  |  Họ tên: {}  |  Phòng ban: {}", emp.emp_code, emp.full_name, dept_str),
            &data.split_time,
            data.max_in,
            data.max_out,
            &emp.rows,
        )?;
    }

    Ok(wb.save_to_buffer()?)
}

async fn export_employee_excel(
    State(state): State<AppState>,
    auth: AuthUser,
    Query(q): Query<EmployeeMonthlyQuery>,
) -> Result<axum::response::Response, (StatusCode, Json<serde_json::Value>)> {
    use axum::response::IntoResponse;
    use std::io::Write;

    let pool = state.get_pool().await;
    let codes = parse_emp_codes(&q);
    let data = build_multi_employee_reports(&pool, &codes, &q.month)
        .await
        .map_err(|e| (StatusCode::BAD_REQUEST, Json(serde_json::json!({ "error": e.to_string() }))))?;
    let company_name = get_company_name(&pool).await;

    if data.employees.len() == 1 {
        let emp = &data.employees[0];
        let bytes = build_single_employee_workbook(
            emp,
            &data.month,
            &data.split_time,
            data.max_in,
            data.max_out,
            &company_name,
        )
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "error": e.to_string() }))))?;
        let fname = format!(
            "{}_{}_{}.xlsx",
            sanitize_filename_part(&emp.emp_code),
            sanitize_filename_part(&emp.full_name),
            data.month
        );
        crate::routes::audit::record_audit(&pool, &auth.username, "Xuất báo cáo từng NV Excel", &fname, &emp.emp_code).await;
        return Ok(xlsx_response(bytes, &fname).into_response());
    }

    let mut cursor = std::io::Cursor::new(Vec::new());
    {
        let mut zip = zip::ZipWriter::new(&mut cursor);
        let opts = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        for emp in &data.employees {
            let bytes = build_single_employee_workbook(
                emp,
                &data.month,
                &data.split_time,
                data.max_in,
                data.max_out,
                &company_name,
            )
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "error": e.to_string() }))))?;
            let entry_name = format!(
                "{}_{}_{}.xlsx",
                sanitize_filename_part(&emp.emp_code),
                sanitize_filename_part(&emp.full_name),
                data.month
            );
            zip.start_file(&entry_name, opts)
                .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "error": e.to_string() }))))?;
            zip.write_all(&bytes)
                .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "error": e.to_string() }))))?;
        }
        zip.finish()
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "error": e.to_string() }))))?;
    }
    let zip_bytes = cursor.into_inner();
    let zip_name = format!("bao_cao_nhan_vien_{}.zip", data.month);
    crate::routes::audit::record_audit(
        &pool,
        &auth.username,
        "Xuất báo cáo từng NV Excel",
        &zip_name,
        &format!("{} nhân viên", data.employees.len()),
    )
    .await;
    Ok((
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, "application/zip".to_string()),
            (header::CONTENT_DISPOSITION, format!("attachment; filename=\"{}\"", zip_name)),
        ],
        zip_bytes,
    )
        .into_response())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::init_db;

    #[test]
    fn test_split_in_out_by_cutoff() {
        let times = vec![
            "2026-12-04 07:55:10".to_string(),
            "2026-12-04 11:59:59".to_string(),
            "2026-12-04 12:00:00".to_string(),
            "2026-12-04 13:05:00".to_string(),
            "2026-12-04 17:30:00".to_string(),
        ];

        let (ins, outs) = split_in_out(&times, "12:00");
        assert_eq!(ins, vec!["07:55", "11:59"]);
        assert_eq!(outs, vec!["12:00", "13:05", "17:30"]);

        // Đổi mốc sang 13:00 -> 12:00 trở thành Vào 3
        let (ins2, outs2) = split_in_out(&times, "13:00");
        assert_eq!(ins2, vec!["07:55", "11:59", "12:00"]);
        assert_eq!(outs2, vec!["13:05", "17:30"]);
    }

    #[tokio::test]
    async fn test_daily_report_and_excel_export() {
        let pool = init_db(":memory:").await.unwrap();
        sqlx::query("INSERT INTO employees (emp_code, full_name, department) VALUES ('101', 'Nguyễn Văn A', 'Kỹ thuật')")
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("INSERT INTO attendance_logs (emp_code, punch_time) VALUES ('101', '2026-12-04 08:01:00'), ('101', '2026-12-04 17:35:00')")
            .execute(&pool)
            .await
            .unwrap();

        let (split_time, max_in, max_out, rows) =
            build_daily_range_rows(&pool, "2026-12-04", "2026-12-05", "").await.unwrap();
        assert_eq!(split_time, "12:00");
        assert_eq!(max_in, 3);
        assert_eq!(max_out, 3);
        assert_eq!(rows.len(), 2); // 2 ngày x 1 nhân viên
        assert_eq!(rows[0].in_times, vec!["08:01"]);
        assert_eq!(rows[0].out_times, vec!["17:35"]);

        let mut wb = Workbook::new();
        let ws = wb.add_worksheet();
        write_in_out_sheet(ws, "Công ty Test", "Test", "Phòng ban: Tất cả", &split_time, max_in, max_out, &rows).unwrap();
        let bytes = wb.save_to_buffer().unwrap();
        // File .xlsx là định dạng ZIP nên 2 byte đầu là 'PK'
        assert!(bytes.len() > 100);
        assert_eq!(&bytes[0..2], b"PK");
    }

    #[tokio::test]
    async fn test_multi_employee_excel_sheets() {
        let pool = init_db(":memory:").await.unwrap();
        sqlx::query("INSERT INTO employees (emp_code, full_name, department) VALUES ('101', 'Nguyễn Văn A', 'Kỹ thuật'), ('102', 'Trần Thị B: Kế toán', 'Kế toán')")
            .execute(&pool)
            .await
            .unwrap();

        let codes = vec!["101".to_string(), "102".to_string()];
        let data = build_multi_employee_reports(&pool, &codes, "2026-12")
            .await
            .unwrap();
        assert_eq!(data.employees.len(), 2);
        assert_eq!(data.employees[0].rows.len(), 31);
        assert_eq!(data.employees[1].rows.len(), 31);

        let bytes = build_multi_employee_workbook(&data).unwrap();
        assert!(bytes.len() > 200);
        assert_eq!(&bytes[0..2], b"PK");

        // Kiểm tra sanitize tên sheet
        let mut used = Vec::new();
        let s1 = sanitize_sheet_name("102 - Trần Thị B: [Kế toán]/1", &mut used);
        assert!(!s1.contains(':'));
        assert!(!s1.contains('/'));
        assert!(s1.chars().count() <= 31);
        let s2 = sanitize_sheet_name("102 - Trần Thị B: [Kế toán]/1", &mut used);
        assert_ne!(s1, s2);
    }
}
