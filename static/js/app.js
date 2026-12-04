(async function () {
  if (!API.getToken()) {
    window.location.href = '/login.html';
    return;
  }

  let currentUser = null;
  try {
    currentUser = await API.get('/api/auth/me');
    document.getElementById('current-user-label').textContent = currentUser.full_name || currentUser.username;
    const badge = document.getElementById('current-role-badge');
    badge.textContent = currentUser.role;
    badge.className = `role-pill ${currentUser.role === 'admin' ? 'role-admin' : 'role-user'}`;
    if (currentUser.role !== 'admin') {
      document.querySelectorAll('.admin-only').forEach(el => el.classList.add('hidden'));
    }
  } catch {
    return;
  }

  const isAdmin = currentUser.role === 'admin';

  API.get('/api/version').then(v => {
    document.getElementById('sidebar-version').textContent = 'v' + v.version;
  }).catch(() => {});

  const today = new Date().toISOString().slice(0, 10);
  const thisMonth = today.slice(0, 7);
  document.getElementById('log-from').value = today;
  document.getElementById('log-to').value = today;
  document.getElementById('rep-daily-from').value = today;
  document.getElementById('rep-daily-to').value = today;
  document.getElementById('rep-monthly-month').value = thisMonth;
  document.getElementById('rep-emp-month').value = thisMonth;

  // Chuyển đổi tiếng Việt có dấu -> không dấu trên client (khớp với backend)
  function toAsciiClient(str) {
    return (str || '')
      .replace(/[áàảãạăắằẳẵặâấầẩẫậ]/g, 'a')
      .replace(/[ÁÀẢÃẠĂẮẰẲẴẶÂẤẦẨẪẬ]/g, 'A')
      .replace(/đ/g, 'd').replace(/Đ/g, 'D')
      .replace(/[éèẻẽẹêếềểễệ]/g, 'e')
      .replace(/[ÉÈẺẼẸÊẾỀỂỄỆ]/g, 'E')
      .replace(/[íìỉĩị]/g, 'i').replace(/[ÍÌỈĨỊ]/g, 'I')
      .replace(/[óòỏõọôốồổỗộơớờởỡợ]/g, 'o')
      .replace(/[ÓÒỎÕỌÔỐỒỔỖỘƠỚỜỞỠỢ]/g, 'O')
      .replace(/[úùủũụưứừửữự]/g, 'u')
      .replace(/[ÚÙỦŨỤƯỨỪỬỮỰ]/g, 'U')
      .replace(/[ýỳỷỹỵ]/g, 'y').replace(/[ÝỲỶỸỴ]/g, 'Y');
  }

  // Popup Toast nổi góc phải (không làm xô lệch layout)
  function showToast(msg, isErr = false) {
    const container = document.getElementById('toast-container');
    const item = document.createElement('div');
    item.className = `toast-item ${isErr ? 'toast-err' : 'toast-ok'}`;
    item.innerHTML = `<span>${msg}</span><button class="toast-close" title="Đóng">✕</button>`;
    item.querySelector('.toast-close').onclick = () => item.remove();
    container.appendChild(item);
    setTimeout(() => { if (item.parentNode) item.remove(); }, 4500);
  }

  function openModal(title, html, onSubmit, options = {}) {
    document.getElementById('modal-title').textContent = title;
    document.getElementById('modal-body').innerHTML = html;
    const modalEl = document.querySelector('#modal-backdrop .modal');
    if (modalEl) {
      modalEl.classList.toggle('modal-wide', Boolean(options.wide));
    }
    document.getElementById('modal-backdrop').classList.add('open');
    const form = document.querySelector('#modal-body form');
    if (form && onSubmit) {
      form.addEventListener('submit', async (e) => {
        e.preventDefault();
        await onSubmit(form);
      });
    }
  }

  function closeModal() {
    document.getElementById('modal-backdrop').classList.remove('open');
    const modalEl = document.querySelector('#modal-backdrop .modal');
    if (modalEl) {
      modalEl.classList.remove('modal-wide');
    }
  }
  document.getElementById('modal-close').onclick = closeModal;

  document.getElementById('btn-logout').onclick = () => {
    API.clearAuth();
    window.location.href = '/login.html';
  };

  document.getElementById('btn-open-change-pw').onclick = () => {
    openModal('Đổi mật khẩu cá nhân', `
      <form>
        <div class="form-group">
          <label for="m-old-pw">Mật khẩu hiện tại</label>
          <input type="password" id="m-old-pw" class="w-full" required />
        </div>
        <div class="form-grid-2">
          <div class="form-group">
            <label for="m-new-pw">Mật khẩu mới</label>
            <input type="password" id="m-new-pw" class="w-full" required />
          </div>
          <div class="form-group">
            <label for="m-new-pw2">Nhập lại mật khẩu</label>
            <input type="password" id="m-new-pw2" class="w-full" required />
          </div>
        </div>
        <div class="modal-footer" style="margin-top:6px;">
          <button type="button" class="btn btn-secondary" id="btn-cancel-pw">Hủy</button>
          <button type="submit" class="btn btn-primary">Cập nhật</button>
        </div>
      </form>
    `, async () => {
      const p1 = document.getElementById('m-new-pw').value;
      const p2 = document.getElementById('m-new-pw2').value;
      if (p1 !== p2) return showToast('Mật khẩu nhập lại không khớp', true);
      try {
        await API.post('/api/auth/change-password', {
          old_password: document.getElementById('m-old-pw').value,
          new_password: p1
        });
        closeModal();
        showToast('Đổi mật khẩu thành công');
      } catch (e) { showToast(e.message, true); }
    });
    document.getElementById('btn-cancel-pw')?.addEventListener('click', closeModal);
  };

  function renderPagination(containerId, pageData, onPageChange) {
    const el = document.getElementById(containerId);
    if (!el) return;
    el.innerHTML = `
      <span>Trang ${pageData.page} / ${pageData.total_pages} (Tổng ${pageData.total} dòng, ${pageData.page_size} dòng/trang)</span>
      <div class="pagination-btns">
        <button class="btn btn-secondary btn-sm" ${pageData.page <= 1 ? 'disabled' : ''} id="${containerId}-prev">« Trước</button>
        <button class="btn btn-secondary btn-sm" ${pageData.page >= pageData.total_pages ? 'disabled' : ''} id="${containerId}-next">Sau »</button>
      </div>
    `;
    const prev = document.getElementById(`${containerId}-prev`);
    const next = document.getElementById(`${containerId}-next`);
    if (prev && pageData.page > 1) prev.onclick = () => onPageChange(pageData.page - 1);
    if (next && pageData.page < pageData.total_pages) next.onclick = () => onPageChange(pageData.page + 1);
  }

  function renderOnlineBadge(d) {
    const tcpTag = d.is_tcp_connected ? ' <span class="badge badge-info" title="Đang giữ phiên kết nối TCP">TCP</span>' : '';
    const title = (d.status_message || '').replace(/"/g, '&quot;');
    if (d.online_status === 'online') {
      return `<span class="status-pill status-online" title="${title}"><span class="status-dot"></span>Online</span>${tcpTag}`;
    }
    if (d.online_status === 'offline') {
      return `<span class="status-pill status-offline" title="${title}"><span class="status-dot"></span>Offline</span>`;
    }
    return `<span class="status-pill status-unknown" title="Bấm Test hoặc Kiểm tra Online"><span class="status-dot"></span>Chưa KT</span>`;
  }

  // Điều hướng
  const pageTitles = {
    dashboard: 'Tổng quan hệ thống',
    devices: 'Quản lý Máy chấm công',
    'backup-sync': 'Backup & Đồng bộ Dữ liệu',
    departments: 'Quản lý Phòng ban',
    employees: 'Quản lý Nhân viên & Sinh trắc học',
    attendance: 'Quản lý Dữ liệu công',
    reports: 'Báo cáo & Xuất Excel',
    'audit-logs': 'Nhật ký thao tác hệ thống',
    settings: 'Cài đặt & Tài khoản'
  };

  function applyTheme(theme) {
    const t = ['blue', 'green', 'red', 'orange', 'yellow', 'purple'].includes(theme) ? theme : 'blue';
    document.documentElement.setAttribute('data-theme', t);
    localStorage.setItem('cc_theme', t);
    document.querySelectorAll('#theme-picker .theme-swatch').forEach(btn => {
      btn.classList.toggle('active', btn.dataset.themeVal === t);
    });
  }
  applyTheme(localStorage.getItem('cc_theme') || 'blue');
  document.querySelectorAll('#theme-picker .theme-swatch').forEach(btn => {
    btn.addEventListener('click', () => {
      applyTheme(btn.dataset.themeVal);
      const label = btn.getAttribute('aria-label') || btn.getAttribute('title') || btn.dataset.themeVal;
      showToast(`Đã đổi màu giao diện: ${label}`);
    });
  });

  const toggleSidebarBtn = document.getElementById('btn-toggle-sidebar');
  const closeSidebarBtn = document.getElementById('btn-close-sidebar');
  const sidebarBackdrop = document.getElementById('sidebar-backdrop');

  function setSidebarOpen(open) {
    document.body.classList.toggle('sidebar-open', open);
    if (toggleSidebarBtn) {
      toggleSidebarBtn.setAttribute('aria-expanded', open ? 'true' : 'false');
    }
  }

  toggleSidebarBtn?.addEventListener('click', () => {
    setSidebarOpen(!document.body.classList.contains('sidebar-open'));
  });
  closeSidebarBtn?.addEventListener('click', () => setSidebarOpen(false));
  sidebarBackdrop?.addEventListener('click', () => setSidebarOpen(false));
  document.addEventListener('keydown', (e) => {
    if (e.key === 'Escape' && document.body.classList.contains('sidebar-open')) {
      setSidebarOpen(false);
    }
  });

  document.querySelectorAll('.nav-item').forEach(btn => {
    btn.addEventListener('click', () => {
      const page = btn.dataset.page;
      document.querySelectorAll('.nav-item').forEach(b => b.classList.remove('active'));
      btn.classList.add('active');
      document.querySelectorAll('.page').forEach(p => p.classList.add('hidden'));
      document.getElementById(`page-${page}`).classList.remove('hidden');
      document.getElementById('page-title').textContent = pageTitles[page] || '';
      setSidebarOpen(false);
      loadPage(page);
    });
  });

  async function loadPage(page) {
    if (page === 'dashboard') await loadDashboard();
    else if (page === 'devices') await loadDevices();
    else if (page === 'backup-sync') { await loadDevices(); await loadBackups(1); await loadHistories(1); }
    else if (page === 'departments') await loadDepartments();
    else if (page === 'employees') { await loadDepartmentsCache(); await loadEmployees(); }
    else if (page === 'attendance') await loadLogs(1);
    else if (page === 'reports') { await loadDepartmentsCache(); await loadEmployeesForSelect(); await loadDailyReport(); }
    else if (page === 'audit-logs') await loadAuditLogs(1);
    else if (page === 'settings') await loadSettingsPage();
  }

  // RIGHT SIDEBAR & DASHBOARD
  function renderRightSidebar(d) {
    // 1. Máy chấm công
    document.getElementById('rs-devices-list').innerHTML = (d.device_statuses && d.device_statuses.length)
      ? d.device_statuses.map(dev => `
        <div class="rs-item" style="display:flex; justify-content:space-between; align-items:center; gap:6px;">
          <div>
            <strong>${dev.name}</strong>
            <div class="rs-sub">${dev.host}:${dev.port}</div>
          </div>
          ${renderOnlineBadge(dev)}
        </div>
      `).join('')
      : '<div style="font-size:12px; color:var(--muted);">Chưa có máy chấm công</div>';

    // 2. Báo lỗi & Cảnh báo
    const errs = [];
    (d.device_statuses || []).filter(x => x.online_status === 'offline').forEach(x => {
      errs.push(`<div class="rs-item rs-item-err"><strong>${x.name} Offline</strong><div class="rs-sub">${x.status_message || 'Mất kết nối'}</div></div>`);
    });
    (d.recent_errors || []).forEach(e => {
      errs.push(`<div class="rs-item rs-item-err"><strong>Lỗi ${e.device_name}</strong><div class="rs-sub">${e.message} (${e.created_at})</div></div>`);
    });
    if (d.missing_today && d.missing_today.length) {
      errs.push(`<div class="rs-item rs-item-warn"><strong>${d.missing_today.length} NV thiếu giờ Vào/Ra hôm nay</strong></div>`);
    }
    document.getElementById('rs-errors-list').innerHTML = errs.length
      ? errs.join('')
      : '<div class="rs-item" style="color:#166534; background:#ecfdf5; border-color:#a7f3d0;">Hệ thống hoạt động bình thường</div>';

    // 3. Chấm công gần đây (compact feed)
    document.getElementById('rs-recent-list').innerHTML = (d.recent_logs && d.recent_logs.length)
      ? d.recent_logs.map(l => {
        const initials = (l.full_name || l.emp_code || '?').trim().split(/\s+/).slice(-2).map(w => w[0]).join('').toUpperCase().slice(0, 2);
        const timeShort = (l.punch_time || '').length >= 16 ? l.punch_time.slice(11, 19) : l.punch_time;
        const dateShort = (l.punch_time || '').length >= 10 ? l.punch_time.slice(5, 10) : '';
        return `
          <div class="rs-recent-item" title="${l.punch_time} • ${l.device_name}">
            <div class="rs-recent-avatar">${initials}</div>
            <div class="rs-recent-info">
              <div class="rs-recent-name">${l.full_name} <span style="color:var(--muted);font-weight:400;">(${l.emp_code})</span></div>
              <div class="rs-recent-meta">
                <span>${l.device_name}</span>
                <span class="rs-recent-time">${dateShort} ${timeShort}</span>
              </div>
            </div>
          </div>
        `;
      }).join('')
      : '<div style="font-size:12px; color:var(--muted);">Chưa có lượt chấm công</div>';
  }

  async function refreshSummaryData() {
    try {
      const d = await API.get('/api/dashboard/summary');
      renderRightSidebar(d);
      return d;
    } catch {
      return null;
    }
  }

  document.getElementById('btn-rs-refresh').onclick = async () => {
    await refreshSummaryData();
    showToast('Đã làm mới thông tin');
  };

  document.getElementById('btn-rs-check-online').onclick = async () => {
    try {
      await API.post('/api/devices/check-online');
      await refreshSummaryData();
      showToast('Đã kiểm tra trạng thái Online các máy');
    } catch (e) { showToast(e.message, true); }
  };

  async function loadDashboard() {
    const d = await refreshSummaryData();
    if (!d) return;
    document.getElementById('stat-devices').textContent = `${d.active_devices} / ${d.total_devices}`;
    document.getElementById('stat-employees').textContent = `${d.active_employees} / ${d.total_departments}`;
    document.getElementById('stat-today').textContent = `${d.today_punches} / ${d.today_employees_punched}`;
    const todayPct = d.active_employees > 0 ? Math.min(100, Math.round((d.today_employees_punched / d.active_employees) * 100)) : 0;
    const todayBar = document.getElementById('stat-today-bar');
    if (todayBar) {
      todayBar.style.width = `${todayPct}%`;
      todayBar.title = `Tỷ lệ chấm công hôm nay: ${todayPct}% (${d.today_employees_punched}/${d.active_employees} NV)`;
    }
    document.getElementById('stat-split-time').textContent = `Mốc ${d.split_time}`;

    const syncOn = d.auto_sync_label && !d.auto_sync_label.toLowerCase().includes('tắt');
    const bkpOn = d.auto_backup_label && !d.auto_backup_label.toLowerCase().includes('tắt');
    document.getElementById('dash-schedule-info').innerHTML = `
      <div class="dash-schedule-grid">
        <div class="schedule-pill ${syncOn ? 'is-on' : 'is-off'}" ${isAdmin ? 'style="cursor:pointer" onclick="document.querySelector(\'.nav-item[data-page=settings]\')?.click()"' : ''} title="Bấm để cấu hình lịch tự động">
          <div class="schedule-pill-left">
            <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><circle cx="12" cy="12" r="9"/><polyline points="12 7 12 12 15 14"/></svg>
            <span>Lịch tự động tải công</span>
          </div>
          <span class="schedule-pill-badge">${d.auto_sync_label}</span>
        </div>
        <div class="schedule-pill ${bkpOn ? 'is-on' : 'is-off'}" ${isAdmin ? 'style="cursor:pointer" onclick="document.querySelector(\'.nav-item[data-page=settings]\')?.click()"' : ''} title="Bấm để cấu hình lịch Backup">
          <div class="schedule-pill-left">
            <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M19 21H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h11l5 5v11a2 2 0 0 1-2 2z"/><polyline points="17 21 17 13 7 13 7 21"/></svg>
            <span>Lịch tự động Backup máy MCC</span>
          </div>
          <span class="schedule-pill-badge">${d.auto_backup_label}</span>
        </div>
      </div>
    `;

    const maxVal = Math.max(1, ...d.chart_7_days.map(x => x.punch_count));
    document.getElementById('dash-chart').innerHTML = d.chart_7_days.map(x => {
      const pct = Math.round((x.punch_count / maxVal) * 100);
      const isSun = x.date ? (new Date(x.date + 'T00:00:00').getDay() === 0) : false;
      return `
        <div class="chart-col" title="${x.date}: ${x.punch_count} lượt (${x.emp_count} NV)">
          <div class="chart-val">${x.punch_count}</div>
          <div class="chart-bar ${isSun ? 'is-sunday' : ''}" style="height: ${Math.max(4, pct)}%;"></div>
          <div class="chart-lbl" ${isSun ? 'style="color:#dc2626;font-weight:700;"' : ''}>${x.label}</div>
        </div>
      `;
    }).join('');

    document.getElementById('dash-missing-tbody').innerHTML = d.missing_today.length
      ? d.missing_today.map(m => `
        <tr class="row-warning">
          <td><strong>${m.emp_code}</strong></td>
          <td>${m.full_name}</td>
          <td><span class="badge badge-warn">${m.status_text}</span></td>
        </tr>`).join('')
      : '<tr><td colspan="3" style="color:var(--muted); text-align:center;">Không có cảnh báo thiếu lượt hôm nay</td></tr>';
  }

  function formatFetchLogsSummary(results) {
    if (!Array.isArray(results) || !results.length) {
      return 'Không có máy chấm công nào đang bật để tải công.';
    }
    const okCount = results.filter(r => r.status === 'success').length;
    const errCount = results.length - okCount;
    const totalFetched = results.reduce((acc, r) => acc + (r.records_fetched || 0), 0);
    const totalInserted = results.reduce((acc, r) => acc + (r.records_inserted || 0), 0);
    let msg = `Đã tải công từ ${okCount}/${results.length} máy: ${totalFetched} lượt (lưu mới ${totalInserted} lượt)`;
    if (errCount > 0) msg += ` • ${errCount} máy lỗi`;
    return msg;
  }

  document.getElementById('btn-quick-sync-all').onclick = async () => {
    try {
      const res = await API.post('/api/devices/fetch-all-logs');
      showToast(formatFetchLogsSummary(res));
      loadDashboard();
    } catch (e) { showToast(e.message, true); }
  };

  document.getElementById('btn-quick-sync-emp').onclick = async () => {
    try {
      const res = await API.post('/api/devices/fetch-all-employees', {});
      showToast(res.message);
      loadDashboard();
    } catch (e) { showToast(e.message, true); }
  };

  const btnQuickExport = document.getElementById('btn-quick-export-report');
  if (btnQuickExport) {
    btnQuickExport.onclick = () => {
      document.querySelector('.nav-item[data-page="reports"]')?.click();
    };
  }

  // 2. DEVICES
  let cachedDevices = [];
  let histPage = 1;
  let backupPage = 1;
  let deviceViewMode = localStorage.getItem('cc_dev_view') || 'grid';

  function applyDeviceViewMode() {
    const gridEl = document.getElementById('devices-grid');
    const listEl = document.getElementById('devices-list-wrap');
    const btnGrid = document.getElementById('btn-dev-view-grid');
    const btnList = document.getElementById('btn-dev-view-list');
    if (!gridEl || !listEl) return;
    const isGrid = deviceViewMode !== 'list';
    gridEl.classList.toggle('hidden', !isGrid);
    listEl.classList.toggle('hidden', isGrid);
    if (btnGrid) btnGrid.classList.toggle('active', isGrid);
    if (btnList) btnList.classList.toggle('active', !isGrid);
  }

  const btnDevGrid = document.getElementById('btn-dev-view-grid');
  const btnDevList = document.getElementById('btn-dev-view-list');
  if (btnDevGrid) btnDevGrid.onclick = () => { deviceViewMode = 'grid'; localStorage.setItem('cc_dev_view', 'grid'); applyDeviceViewMode(); };
  if (btnDevList) btnDevList.onclick = () => { deviceViewMode = 'list'; localStorage.setItem('cc_dev_view', 'list'); applyDeviceViewMode(); };

  function renderDeviceActionIcons(d) {
    return `
      <div class="icon-actions">
        <button class="btn-icon" title="Thông tin máy (Model, Serial, Firmware...)" onclick="window._showDeviceInfo(${d.id})">
          <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><circle cx="12" cy="12" r="10"/><line x1="12" y1="16" x2="12" y2="12"/><line x1="12" y1="8" x2="12.01" y2="8"/></svg>
        </button>
        <button class="btn-icon" title="Kiểm tra kết nối (Test)" onclick="window._devAction('test', ${d.id})">
          <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M5 12.55a11 11 0 0 1 14.08 0"/><path d="M1.42 9a16 16 0 0 1 21.16 0"/><path d="M8.53 16.11a6 6 0 0 1 6.95 0"/><line x1="12" y1="20" x2="12.01" y2="20"/></svg>
        </button>
        <button class="btn-icon" title="Tải nhân viên từ máy" onclick="window._devAction('emp', ${d.id})">
          <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M17 21v-2a4 4 0 0 0-4-4H5a4 4 0 0 0-4 4v2"/><circle cx="9" cy="7" r="4"/><path d="M23 11l-4 4-4-4"/><path d="M19 15V5"/></svg>
        </button>
        <button class="btn-icon btn-icon-success" title="Tải dữ liệu chấm công" onclick="window._devAction('logs', ${d.id})">
          <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/><polyline points="7 10 12 15 17 10"/><line x1="12" y1="15" x2="12" y2="3"/></svg>
        </button>
        <button class="btn-icon" title="Backup dữ liệu máy (.zip)" onclick="window._devAction('backup', ${d.id})">
          <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M19 21H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h11l5 5v11a2 2 0 0 1-2 2z"/><polyline points="17 21 17 13 7 13 7 21"/><polyline points="7 3 7 8 15 8"/></svg>
        </button>
        <button class="btn-icon" title="Đồng bộ giờ máy chấm công" onclick="window._openSyncTimeModal(${d.id})">
          <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><circle cx="12" cy="12" r="9"/><polyline points="12 7 12 12 15 14"/></svg>
        </button>
        ${isAdmin ? `
          <button class="btn-icon" title="Sửa cấu hình máy" onclick="window._editDevice(${d.id})">
            <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M11 4H4a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h14a2 2 0 0 0 2-2v-7"/><path d="M18.5 2.5a2.121 2.121 0 0 1 3 3L12 15l-4 1 1-4 9.5-9.5z"/></svg>
          </button>
          <button class="btn-icon btn-icon-danger" title="Xóa máy chấm công" onclick="window._delDevice(${d.id})">
            <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><polyline points="3 6 5 6 21 6"/><path d="M19 6v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6m3 0V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2"/></svg>
          </button>
        ` : ''}
      </div>
    `;
  }

  async function loadDevices() {
    try {
      cachedDevices = await API.get('/api/devices');
      applyDeviceViewMode();

      const gridEl = document.getElementById('devices-grid');
      if (gridEl) {
        gridEl.innerHTML = cachedDevices.length
          ? cachedDevices.map(d => {
            const st = d.online_status === 'online' ? 'online' : (d.online_status === 'offline' ? 'offline' : 'unknown');
            return `
              <div class="device-card">
                <div class="device-card-top">
                  <div class="device-icon-box ${st}" title="${(d.status_message || '').replace(/"/g, '&quot;')}">
                    <svg width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
                      <rect x="4" y="2" width="16" height="20" rx="2"/>
                      <rect x="7" y="5" width="10" height="5" rx="1"/>
                      <circle cx="9" cy="14" r="1"/><circle cx="12" cy="14" r="1"/><circle cx="15" cy="14" r="1"/>
                      <circle cx="9" cy="17" r="1"/><circle cx="12" cy="17" r="1"/><circle cx="15" cy="17" r="1"/>
                    </svg>
                  </div>
                  <div style="flex:1; min-width:0;">
                    <div class="device-card-title">#${d.id} • ${d.name}</div>
                    <div class="device-card-host">${d.host}:${d.port}</div>
                  </div>
                </div>
                <div class="device-card-meta">
                  <span class="badge badge-info">${d.driver_type.toUpperCase()}</span>
                  ${d.is_active ? '<span class="badge badge-ok">Bật</span>' : '<span class="badge badge-err">Tắt</span>'}
                  ${renderOnlineBadge(d)}
                </div>
                <div class="device-card-details">
                  <div class="device-detail-item">
                    <span class="device-detail-label">IP / Domain</span>
                    <span class="device-detail-value" title="${d.host}">${d.host}</span>
                  </div>
                  <div class="device-detail-item">
                    <span class="device-detail-label">Port / Mã KN</span>
                    <span class="device-detail-value">${d.port} / ${d.comm_key ?? 0}</span>
                  </div>
                  <div class="device-detail-item">
                    <span class="device-detail-label">Lần tải cuối</span>
                    <span class="device-detail-value" title="${d.last_sync_at || '-'}">${d.last_sync_at || 'Chưa tải'}</span>
                  </div>
                  <div class="device-detail-item">
                    <span class="device-detail-label">Phiên TCP</span>
                    <span class="device-detail-value">${d.is_tcp_connected ? 'Đang kết nối' : 'Đã đóng'}</span>
                  </div>
                </div>
                ${d.status_message ? `<div class="device-status-msg ${st}">${d.status_message}</div>` : ''}
                <div class="device-card-footer">
                  ${renderDeviceActionIcons(d)}
                </div>
              </div>
            `;
          }).join('')
          : '<div style="color:var(--muted);">Chưa có máy chấm công nào.</div>';
      }

      document.getElementById('devices-tbody').innerHTML = cachedDevices.map(d => `
        <tr>
          <td>${d.id}</td>
          <td><strong>${d.name}</strong>${d.serial_number ? `<div style="font-size:11px;color:var(--muted);">SN: ${d.serial_number}</div>` : ''}</td>
          <td>${d.host}</td>
          <td>${d.port}</td>
          <td><span class="badge badge-info">${d.driver_type.toUpperCase()}</span>${d.connection_mode && d.connection_mode !== 'pull' ? ` <span class="badge badge-ok">${d.connection_mode.toUpperCase()}</span>` : ''}</td>
          <td>${d.is_active ? '<span class="badge badge-ok">Bật</span>' : '<span class="badge badge-err">Tắt</span>'}</td>
          <td>${renderOnlineBadge(d)}</td>
          <td>${d.last_sync_at || '-'}</td>
          <td>${renderDeviceActionIcons(d)}</td>
        </tr>
      `).join('');
    } catch (e) { showToast(e.message, true); }
  }

  window._showDeviceInfo = async (id) => {
    const dev = cachedDevices.find(d => d.id === id);
    openModal(`Thông tin máy chấm công: ${dev ? dev.name : id}`, `<div style="padding:12px; color:var(--muted);">Đang kết nối và đọc thông tin máy...</div>`, null);
    try {
      const info = await API.get(`/api/devices/${id}/info`);
      const fmtCap = (cap, used) => {
        const u = (used !== null && used !== undefined) ? used : '-';
        if (cap !== null && cap !== undefined) return `${cap} / ${u}`;
        return `${u}`;
      };
      const fmtFeat = (val) => {
        if (val === true) return '<span class="badge badge-ok">Enable</span>';
        if (val === false) return '<span class="badge badge-err">Disable</span>';
        return '<span style="color:var(--muted);">-</span>';
      };
      document.getElementById('modal-body').innerHTML = `
        <div class="form-grid-2" style="gap:8px;">
          <div class="rs-item"><div class="rs-sub">Device Name</div><strong>${info.device_name || (dev ? dev.driver_type.toUpperCase() : '-')}</strong></div>
          <div class="rs-item"><div class="rs-sub">Serial Number</div><strong>${info.serial_number || 'Không hỗ trợ'}</strong></div>
          <div class="rs-item"><div class="rs-sub">Produce Date</div><strong>${info.produce_date || '-'}</strong></div>
          <div class="rs-item"><div class="rs-sub">IP Address / MAC</div><strong>${info.ip_address || (dev ? dev.host : '-')} ${info.mac_address ? `(${info.mac_address})` : ''}</strong></div>
          <div class="rs-item"><div class="rs-sub">Loại máy &amp; Màn hình</div><strong>${info.device_type || '-'}</strong></div>
          <div class="rs-item"><div class="rs-sub">Platform / OEM</div><strong>${info.platform || '-'} ${info.oem_vendor ? `(${info.oem_vendor})` : ''}</strong></div>
          <div class="rs-item"><div class="rs-sub">Firmware / Thuật toán FP</div><strong>${info.firmware_version || '-'} ${info.zkfp_version ? `• FP v${info.zkfp_version}` : ''}</strong></div>
          <div class="rs-item"><div class="rs-sub">Giờ hiện tại trên máy</div><strong>${info.device_time || '-'}</strong></div>
        </div>
        <div style="display:grid; grid-template-columns:repeat(3, 1fr); gap:8px; margin-top:8px;">
          <div class="rs-item"><div class="rs-sub">User capacity</div><strong>${fmtCap(info.user_capacity, info.user_count)}</strong></div>
          <div class="rs-item"><div class="rs-sub">Transaction capacity</div><strong>${fmtCap(info.log_capacity, info.log_count)}</strong></div>
          <div class="rs-item"><div class="rs-sub">Finger capacity</div><strong>${fmtCap(info.fp_capacity, info.fp_count)}</strong></div>
        </div>
        <div class="form-grid-2" style="gap:8px; margin-top:8px;">
          <div class="rs-item" style="display:flex;justify-content:space-between;align-items:center;"><span>Lock</span>${fmtFeat(info.lock_enabled)}</div>
          <div class="rs-item" style="display:flex;justify-content:space-between;align-items:center;"><span>RF Card</span>${fmtFeat(info.rf_card_enabled)}</div>
          <div class="rs-item" style="display:flex;justify-content:space-between;align-items:center;"><span>Short Message Management</span>${fmtFeat(info.sms_enabled)}</div>
          <div class="rs-item" style="display:flex;justify-content:space-between;align-items:center;"><span>Usb Disk</span>${fmtFeat(info.usb_disk_enabled)}</div>
          <div class="rs-item" style="display:flex;justify-content:space-between;align-items:center;"><span>Usb Client</span>${fmtFeat(info.usb_client_enabled)}</div>
          <div class="rs-item" style="display:flex;justify-content:space-between;align-items:center;"><span>Remote Identification Server</span>${fmtFeat(info.remote_id_enabled)}</div>
          <div class="rs-item" style="display:flex;justify-content:space-between;align-items:center;"><span>Face Recognition</span>${fmtFeat(info.face_enabled)}</div>
        </div>
        <div style="margin-top:10px; font-size:12.5px; color:#15803d; background:#dcfce7; padding:8px 10px; border-radius:6px;">
          ${info.message || 'Kết nối thành công'}
        </div>
      `;
    } catch (e) {
      document.getElementById('modal-body').innerHTML = `
        <div style="color:#b91c1c; background:#fee2e2; padding:12px; border-radius:6px;">
          Không đọc được thông tin máy: ${e.message}
        </div>
      `;
    }
  };

  document.getElementById('btn-check-all-online').onclick = async () => {
    try {
      await API.post('/api/devices/check-online');
      showToast('Đã kiểm tra kết nối tất cả máy chấm công');
      loadDevices();
      refreshSummaryData();
    } catch (e) { showToast(e.message, true); }
  };

  window._openSyncTimeModal = (id) => {
    const dev = cachedDevices.find(d => d.id === id);
    const pad = (n) => String(n).padStart(2, '0');
    const toLocalInput = (dt) => `${dt.getFullYear()}-${pad(dt.getMonth() + 1)}-${pad(dt.getDate())}T${pad(dt.getHours())}:${pad(dt.getMinutes())}`;
    const now = new Date();
    openModal(`Đồng bộ thời gian: ${dev ? dev.name : id}`, `
      <form>
        <p style="font-size:12.5px; color:var(--muted); margin-bottom:10px;">
          Mặc định đồng bộ theo giờ máy tính. Bạn có thể nhập số phút <strong>nhanh (+) / chậm (-)</strong> hoặc chỉnh trực tiếp ngày giờ bên dưới:
        </p>
        <div class="form-group">
          <label>Chênh lệch so với giờ thực tế (phút, VD: 5 hoặc -5)</label>
          <input type="number" id="m-sync-offset" class="w-full" value="0" step="1" />
        </div>
        <div class="form-group">
          <label>Thời gian sẽ đặt lên máy chấm công</label>
          <input type="datetime-local" id="m-sync-dt" class="w-full" value="${toLocalInput(now)}" required />
        </div>
        <div class="modal-footer">
          <button type="submit" class="btn btn-primary">Đồng bộ lên máy</button>
        </div>
      </form>
    `, async () => {
      const dtVal = document.getElementById('m-sync-dt').value;
      const target_time = dtVal ? (dtVal.replace('T', ' ') + ':00') : undefined;
      try {
        const res = await API.post(`/api/devices/${id}/sync-time`, { target_time });
        closeModal();
        showToast(res.message || 'Đã đồng bộ giờ thành công');
        loadDevices();
        refreshSummaryData();
      } catch (e) { showToast(e.message, true); }
    });
    const offsetEl = document.getElementById('m-sync-offset');
    const dtEl = document.getElementById('m-sync-dt');
    offsetEl.addEventListener('input', () => {
      const mins = Number(offsetEl.value) || 0;
      const d = new Date(Date.now() + mins * 60000);
      dtEl.value = toLocalInput(d);
    });
  };

  window._devAction = async (type, id) => {
    try {
      let url = '';
      if (type === 'test') url = `/api/devices/${id}/test`;
      else if (type === 'emp') url = `/api/devices/${id}/fetch-employees`;
      else if (type === 'logs') url = `/api/devices/${id}/fetch-logs`;
      else if (type === 'time') url = `/api/devices/${id}/sync-time`;
      else if (type === 'backup') url = `/api/devices/${id}/backup`;
      const res = await API.post(url);
      showToast(res.message || 'Thao tác thành công');
      if (type === 'emp') {
        refreshDeletedCount();
        loadDepartmentsCache();
      }
      loadDevices(); refreshSummaryData();
    } catch (e) { showToast(e.message, true); loadDevices(); refreshSummaryData(); }
  };

  function showDeviceModal(dev = null) {
    openModal(dev ? 'Sửa máy chấm công' : 'Thêm máy chấm công', `
      <form>
        <div class="form-group"><label>Tên máy</label><input id="m-dev-name" class="w-full" value="${dev ? dev.name : ''}" required /></div>
        <div class="form-group"><label>Địa chỉ IP hoặc Domain</label><input id="m-dev-host" class="w-full" value="${dev ? dev.host : ''}" placeholder="192.168.1.201 hoặc chamcong.domain.vn" required /></div>
        <div class="form-grid-2">
          <div class="form-group"><label>Port</label><input type="number" id="m-dev-port" class="w-full" value="${dev ? dev.port : 4370}" /></div>
          <div class="form-group"><label>CommKey</label><input type="number" id="m-dev-key" class="w-full" value="${dev ? dev.comm_key : 0}" /></div>
          <div class="form-group">
            <label>Serial Number (SN - ADMS)</label>
            <input id="m-dev-sn" class="w-full" value="${dev && dev.serial_number ? dev.serial_number : ''}" placeholder="VD: B1234567890" />
          </div>
          <div class="form-group">
            <label>Chế độ kết nối</label>
            <select id="m-dev-mode" class="w-full">
              <option value="pull" ${!dev || dev.connection_mode==='pull'?'selected':''}>Kéo TCP (4370)</option>
              <option value="adms" ${dev && dev.connection_mode==='adms'?'selected':''}>ADMS Push (HTTP)</option>
              <option value="both" ${dev && dev.connection_mode==='both'?'selected':''}>Cả hai (TCP + ADMS)</option>
            </select>
          </div>
          <div class="form-group">
            <label>Hệ máy (Driver)</label>
            <select id="m-dev-driver" class="w-full">
              <option value="zkteco" ${!dev || dev.driver_type==='zkteco'?'selected':''}>ZKTeco (Mặc định)</option>
              <option value="hikvision" ${dev && dev.driver_type==='hikvision'?'selected':''}>Hikvision (Mở rộng)</option>
              <option value="dahua" ${dev && dev.driver_type==='dahua'?'selected':''}>Dahua (Mở rộng)</option>
            </select>
          </div>
          <div class="form-group">
            <label>Trạng thái</label>
            <select id="m-dev-active" class="w-full">
              <option value="1" ${!dev || dev.is_active===1?'selected':''}>Kích hoạt</option>
              <option value="0" ${dev && dev.is_active===0?'selected':''}>Tạm tắt</option>
            </select>
          </div>
        </div>
        <div style="font-size:12px; color:var(--muted); background:#f8fafc; border:1px solid var(--border); padding:8px 10px; border-radius:6px; margin-bottom:10px;">
          <strong>Gợi ý ADMS:</strong> Trên máy ZKTeco (Cloud Server Settings), trỏ về máy chủ <code>${window.location.hostname}</code> cổng <code>${window.location.port || 80}</code> (đường dẫn mặc định <code>/iclock</code>).
        </div>
        <div class="modal-footer"><button type="submit" class="btn btn-primary">Lưu máy</button></div>
      </form>
    `, async () => {
      const payload = {
        name: document.getElementById('m-dev-name').value,
        host: document.getElementById('m-dev-host').value,
        port: Number(document.getElementById('m-dev-port').value) || 4370,
        comm_key: Number(document.getElementById('m-dev-key').value) || 0,
        serial_number: document.getElementById('m-dev-sn').value.trim(),
        connection_mode: document.getElementById('m-dev-mode').value,
        driver_type: document.getElementById('m-dev-driver').value,
        is_active: Number(document.getElementById('m-dev-active').value)
      };
      try {
        if (dev) await API.put(`/api/devices/${dev.id}`, payload);
        else await API.post('/api/devices', payload);
        closeModal(); showToast('Đã lưu thông tin máy chấm công'); loadDevices(); refreshSummaryData();
      } catch (e) { showToast(e.message, true); }
    });
  }
  document.getElementById('btn-add-device').onclick = () => showDeviceModal(null);

  const btnScanDevices = document.getElementById('btn-scan-devices');
  if (btnScanDevices) {
    btnScanDevices.onclick = () => {
      openModal('Quét máy chấm công trong mạng LAN', `
        <form id="scan-mcc-form">
          <div class="scan-inline-row">
            <div class="form-group">
              <label for="m-scan-subnet">Dải IP /24 hoặc IP máy</label>
              <input id="m-scan-subnet" class="w-full" placeholder="Tự nhận LAN, VD: 192.168.1 hoặc 192.168.1.201" />
            </div>
            <div class="form-group">
              <label for="m-scan-port">Cổng / Dải cổng</label>
              <input type="text" id="m-scan-port" class="w-full" value="4370" placeholder="VD: 4370,4371" />
            </div>
            <button type="submit" class="btn btn-primary" id="btn-run-scan-mcc">Bắt đầu quét</button>
          </div>
          <div style="display:flex; flex-wrap:wrap; align-items:center; justify-content:space-between; gap:8px; margin-top:8px;">
            <div style="display:flex; flex-wrap:wrap; gap:6px;">
              <button type="button" class="btn btn-secondary btn-sm" id="btn-scan-preset-common">Cổng phổ biến (6 cổng)</button>
              <button type="button" class="btn btn-secondary btn-sm" id="btn-scan-preset-wide">Quét mọi cổng (1 IP)</button>
            </div>
            <label class="multi-emp-only-chk"><input type="checkbox" id="m-scan-verify" checked /> Chỉ hiện thiết bị xác thực ZKTeco</label>
          </div>
          <div id="scan-mcc-results" class="scan-results-wrap" style="font-size:13px; color:var(--muted);">Nhập dải IP (VD: 192.168.1) hoặc IP máy cụ thể (VD: 192.168.1.201) nếu máy đã đổi cổng, rồi nhấn "Bắt đầu quét".</div>
          <div class="modal-footer" style="margin-top:14px;">
            <button type="button" class="btn btn-secondary" id="btn-close-scan-mcc">Đóng</button>
          </div>
        </form>
      `, async () => {
        const btn = document.getElementById('btn-run-scan-mcc');
        const box = document.getElementById('scan-mcc-results');
        btn.disabled = true;
        btn.textContent = 'Đang quét...';
        box.innerHTML = '<div style="color:var(--muted);">Đang quét mạng LAN, vui lòng chờ...</div>';
        try {
          const subnet = document.getElementById('m-scan-subnet').value.trim();
          const ports = document.getElementById('m-scan-port').value.trim() || '4370';
          const verify_zkteco = Boolean(document.getElementById('m-scan-verify')?.checked);
          const res = await API.post('/api/devices/scan', { subnet: subnet || undefined, ports, verify_zkteco });
          if (!document.getElementById('m-scan-subnet').value && res.subnet) {
            document.getElementById('m-scan-subnet').value = res.subnet;
          }
          const list = res.devices || [];
          const targetDesc = res.target || `${res.subnet}.0/24`;
          if (!list.length) {
            box.innerHTML = `<div style="color:#991b1b; background:#fee2e2; padding:10px; border-radius:6px;">Không tìm thấy thiết bị nào tại ${targetDesc}.</div>`;
          } else {
            box.innerHTML = `
              <div style="margin-bottom:6px; font-weight:600; color:#15803d;">Tìm thấy ${list.length} thiết bị (${targetDesc}):</div>
              <div class="table-wrap">
                <table>
                  <thead><tr><th>IP</th><th>Port</th><th>Tên máy / Serial</th><th>Trạng thái</th><th>Thao tác</th></tr></thead>
                  <tbody>
                    ${list.map((d, idx) => `
                      <tr>
                        <td><strong>${d.host}</strong></td>
                        <td>${d.port}</td>
                        <td>${d.device_name || 'ZKTeco / RJ'}${d.serial_number ? `<div style="font-size:11px;color:var(--muted);">SN: ${d.serial_number}</div>` : ''}</td>
                        <td>${d.already_added ? '<span class="badge badge-info">Đã thêm</span>' : '<span class="badge badge-ok">Mới</span>'}</td>
                        <td>${d.already_added ? '-' : `<button type="button" class="btn btn-primary btn-sm" id="btn-add-scanned-${idx}" onclick="window._addScannedDevice('${d.host}', ${d.port}, '${(d.device_name || 'MCC ' + d.host).replace(/'/g, "\\'")}', ${idx})">+ Thêm máy</button>`}</td>
                      </tr>
                    `).join('')}
                  </tbody>
                </table>
              </div>
            `;
          }
        } catch (e) {
          box.innerHTML = `<div style="color:#991b1b; background:#fee2e2; padding:10px; border-radius:6px;">Lỗi quét: ${e.message}</div>`;
        } finally {
          btn.disabled = false;
          btn.textContent = 'Quét lại';
        }
      }, { wide: true });
      document.getElementById('btn-close-scan-mcc')?.addEventListener('click', closeModal);
      document.getElementById('btn-scan-preset-common')?.addEventListener('click', () => {
        document.getElementById('m-scan-port').value = '4370,4371,4372,5005,8000,14370';
      });
      document.getElementById('btn-scan-preset-wide')?.addEventListener('click', () => {
        document.getElementById('m-scan-port').value = '1024-65535';
        const ipInput = document.getElementById('m-scan-subnet');
        if (ipInput && ipInput.value.trim().split('.').length < 4) {
          showToast('Hãy nhập đủ IP máy cần tìm cổng (VD: 192.168.1.201)', true);
          ipInput.focus();
        }
      });
    };
  }

  window._addScannedDevice = async (host, port, name, idx) => {
    const btn = document.getElementById(`btn-add-scanned-${idx}`);
    if (btn) { btn.disabled = true; btn.textContent = 'Đang thêm...'; }
    try {
      await API.post('/api/devices', { name, host, port, comm_key: 0, driver_type: 'zkteco', is_active: 1 });
      showToast(`Đã thêm máy ${name} (${host}:${port})`);
      if (btn) { btn.textContent = 'Đã thêm'; btn.className = 'btn btn-secondary btn-sm'; }
      loadDevices();
      refreshSummaryData();
    } catch (e) {
      showToast(e.message, true);
      if (btn) { btn.disabled = false; btn.textContent = '+ Thêm máy'; }
    }
  };
  window._editDevice = (id) => showDeviceModal(cachedDevices.find(d => d.id === id));
  window._delDevice = async (id) => {
    if (!confirm('Xóa máy chấm công này?')) return;
    try { await API.del(`/api/devices/${id}`); loadDevices(); refreshSummaryData(); showToast('Đã xóa'); }
    catch (e) { showToast(e.message, true); }
  };

  // 3. BACKUP & SYNC PAGE
  async function loadHistories(page = histPage) {
    histPage = page;
    try {
      const data = await API.get(`/api/sync-histories?page=${page}`);
      document.getElementById('histories-tbody').innerHTML = data.items.map(h => `
        <tr>
          <td>${h.created_at}</td>
          <td>${h.device_name}</td>
          <td>${h.sync_type === 'employees' ? 'Nhân viên' : 'Dữ liệu công'}</td>
          <td>${h.triggered_by === 'scheduler' ? 'Tự động' : 'Thủ công'}</td>
          <td><span class="badge ${h.status === 'success' ? 'badge-ok' : 'badge-err'}">${h.status}</span></td>
          <td>${h.message}</td>
        </tr>
      `).join('');
      renderPagination('histories-pagination', data, loadHistories);
    } catch (e) { showToast(e.message, true); }
  }

  async function loadBackups(page = backupPage) {
    backupPage = page;
    try {
      const data = await API.get(`/api/device-backups?page=${page}`);
      document.getElementById('backups-tbody').innerHTML = data.items.map(b => `
        <tr>
          <td>${b.created_at}</td>
          <td><strong>${b.device_name}</strong></td>
          <td>${b.driver_type.toUpperCase()}</td>
          <td>${b.employee_count}</td>
          <td>${b.fingerprint_count}</td>
          <td>${b.triggered_by === 'scheduler' ? 'Lịch tự động' : 'Thủ công'}</td>
          <td>
            ${isAdmin ? `
              <button class="btn btn-primary btn-sm" onclick="window._restoreBackupModal(${b.id})">Khôi phục sang máy...</button>
              <button class="btn btn-secondary btn-sm" onclick="API.downloadExcel('/api/device-backups/${b.id}/download')">Tải .zip</button>
              <button class="btn btn-danger btn-sm" onclick="window._delBackup(${b.id})">Xóa</button>
            ` : '-'}
          </td>
        </tr>
      `).join('');
      renderPagination('backups-pagination', data, loadBackups);
    } catch (e) { showToast(e.message, true); }
  }

  document.getElementById('btn-refresh-histories').onclick = () => loadHistories(1);
  document.getElementById('btn-refresh-backups').onclick = () => loadBackups(1);
  document.getElementById('btn-download-db-2').onclick = () => API.downloadExcel('/api/system/backup-db');

  document.getElementById('btn-sync-all-logs').onclick = async () => {
    try {
      const res = await API.post('/api/devices/fetch-all-logs');
      showToast(formatFetchLogsSummary(res));
      loadHistories(1); refreshSummaryData();
    } catch (e) { showToast(e.message, true); }
  };

  document.getElementById('btn-backup-all-devices').onclick = async () => {
    try {
      const res = await API.post('/api/devices/backup-all', {});
      showToast(res.message);
      loadBackups(1);
    } catch (e) { showToast(e.message, true); }
  };

  document.getElementById('btn-manual-backup-modal').onclick = async () => {
    if (!cachedDevices.length) await loadDevices();
    const listHtml = cachedDevices.map(d => `
      <label class="multi-emp-item">
        <input type="checkbox" class="bk-dev-chk" value="${d.id}" ${d.is_active ? 'checked' : ''} />
        <span><strong>${d.name}</strong> (${d.host})</span>
      </label>
    `).join('');
    openModal('Backup máy chấm công thủ công', `
      <form>
        <div class="form-group">
          <label>Chọn máy cần Backup (xuất gói .zip gồm user.dat, template.fp10.1 &amp; 1_attlog.dat):</label>
          <div class="multi-emp-list">${listHtml}</div>
        </div>
        <div class="modal-footer"><button type="submit" class="btn btn-primary">Backup ngay</button></div>
      </form>
    `, async () => {
      const device_ids = Array.from(document.querySelectorAll('.bk-dev-chk:checked')).map(c => Number(c.value));
      try {
        const res = await API.post('/api/devices/backup-all', { device_ids });
        closeModal(); showToast(res.message); loadBackups(1);
      } catch (e) { showToast(e.message, true); }
    });
  };

  document.getElementById('btn-sync-multi-emp').onclick = async () => {
    if (!cachedDevices.length) await loadDevices();
    const listHtml = cachedDevices.map(d => `
      <label class="multi-emp-item">
        <input type="checkbox" class="sync-dev-chk" value="${d.id}" ${d.is_active ? 'checked' : ''} />
        <span><strong>${d.name}</strong> (${d.host})</span>
      </label>
    `).join('');
    openModal('Tải nhân viên từ nhiều máy', `
      <form>
        <div class="form-group"><label>Chọn các máy cần tải nhân viên (kèm quyền, mật khẩu, vân tay, ảnh):</label>
          <div class="multi-emp-list">${listHtml}</div>
        </div>
        <div class="modal-footer"><button type="submit" class="btn btn-primary">Bắt đầu tải</button></div>
      </form>
    `, async () => {
      const ids = Array.from(document.querySelectorAll('.sync-dev-chk:checked')).map(c => Number(c.value));
      try {
        const res = await API.post('/api/devices/fetch-all-employees', { device_ids: ids });
        closeModal(); showToast(res.message); loadHistories(1);
      } catch (e) { showToast(e.message, true); }
    });
  };

  window._restoreBackupModal = async (backupId) => {
    if (!cachedDevices.length) await loadDevices();
    const opts = cachedDevices.map(d => `<option value="${d.id}">${d.name} (${d.host})</option>`).join('');
    openModal('Khôi phục Backup lên máy chấm công', `
      <form>
        <div class="form-group">
          <label>Chọn máy chấm công đích (có thể là máy mới thay thế):</label>
          <select id="m-restore-dev" class="w-full">${opts}</select>
        </div>
        <p style="font-size:12.5px; color:var(--muted);">Toàn bộ nhân viên, quyền, thẻ, mật khẩu và vân tay từ user.dat &amp; template.fp10.1 sẽ được đẩy lên máy đích.</p>
        <div class="modal-footer"><button type="submit" class="btn btn-primary">Khôi phục ngay</button></div>
      </form>
    `, async () => {
      try {
        const target_device_id = Number(document.getElementById('m-restore-dev').value);
        const res = await API.post(`/api/device-backups/${backupId}/restore`, { target_device_id });
        closeModal(); showToast(res.message);
      } catch (e) { showToast(e.message, true); }
    });
  };

  window._delBackup = async (id) => {
    if (!confirm('Xóa bản backup này?')) return;
    try { await API.del(`/api/device-backups/${id}`); loadBackups(1); showToast('Đã xóa bản backup'); }
    catch (e) { showToast(e.message, true); }
  };

  // 4. DEPARTMENTS
  let cachedDepartments = [];
  async function loadDepartmentsCache() {
    try {
      cachedDepartments = await API.get('/api/departments');
      const opts = '<option value="">Tất cả phòng ban</option>' +
        cachedDepartments.map(d => `<option value="${d.name}">${d.name}</option>`).join('');
      ['emp-dept-filter', 'rep-daily-dept', 'rep-monthly-dept', 'rep-emp-dept'].forEach(id => {
        const el = document.getElementById(id);
        if (el) el.innerHTML = opts;
      });
    } catch {}
  }

  async function loadDepartments() {
    await loadDepartmentsCache();
    document.getElementById('departments-tbody').innerHTML = cachedDepartments.map(d => `
      <tr>
        <td>${d.id}</td>
        <td><strong>${d.name}</strong> ${d.is_default ? '<span class="badge badge-info">Mặc định</span>' : ''}</td>
        <td>${d.description || '-'}</td>
        <td><span class="badge badge-info">${d.employee_count} NV</span></td>
        <td>
          <button class="btn btn-secondary btn-sm" onclick="window._editDept(${d.id})">Sửa</button>
          ${(!isAdmin || d.is_default) ? '' : `<button class="btn btn-danger btn-sm" onclick="window._delDept(${d.id})">Xóa</button>`}
        </td>
      </tr>
    `).join('');
  }

  function showDeptModal(dept = null) {
    openModal(dept ? 'Sửa phòng ban' : 'Thêm phòng ban', `
      <form>
        <div class="form-group"><label>Tên phòng ban</label><input id="m-dept-name" class="w-full" value="${dept ? dept.name : ''}" required /></div>
        <div class="form-group"><label>Mô tả</label><input id="m-dept-desc" class="w-full" value="${dept ? dept.description : ''}" /></div>
        <div class="modal-footer"><button type="submit" class="btn btn-primary">Lưu phòng ban</button></div>
      </form>
    `, async () => {
      try {
        const payload = { name: document.getElementById('m-dept-name').value, description: document.getElementById('m-dept-desc').value };
        if (dept) await API.put(`/api/departments/${dept.id}`, payload);
        else await API.post('/api/departments', payload);
        closeModal(); showToast('Đã lưu phòng ban'); loadDepartments();
      } catch (e) { showToast(e.message, true); }
    });
  }
  document.getElementById('btn-add-dept').onclick = () => showDeptModal(null);
  window._editDept = (id) => showDeptModal(cachedDepartments.find(d => d.id === id));
  window._delDept = async (id) => {
    if (!confirm('Xóa phòng ban này?')) return;
    try { await API.del(`/api/departments/${id}`); loadDepartments(); showToast('Đã xóa phòng ban'); }
    catch (e) { showToast(e.message, true); }
  };

  // 5. EMPLOYEES (Active & Deleted Trash)
  let cachedEmployees = [];
  let currentEmpTab = 'active'; // 'active' | 'deleted'

  function privilegeLabel(p) {
    if (p === 14) return '<span class="badge badge-err">Quản trị MCC</span>';
    if (p === 6) return '<span class="badge badge-warn">Quản lý</span>';
    if (p === 2) return '<span class="badge badge-info">Đăng ký viên</span>';
    return '<span class="badge badge-ok">Nhân viên</span>';
  }

  document.querySelectorAll('[data-emp-tab]').forEach(btn => {
    btn.addEventListener('click', () => {
      currentEmpTab = btn.dataset.empTab;
      document.querySelectorAll('[data-emp-tab]').forEach(b => b.classList.remove('active'));
      btn.classList.add('active');
      document.getElementById('emp-actions-active').classList.toggle('hidden', currentEmpTab !== 'active');
      document.getElementById('emp-actions-deleted').classList.toggle('hidden', currentEmpTab !== 'deleted');
      document.getElementById('chk-all-emps').checked = false;
      loadEmployees();
    });
  });

  async function refreshDeletedCount() {
    if (!isAdmin) return;
    try {
      const delList = await API.get('/api/employees?deleted=1');
      document.getElementById('deleted-emp-count').textContent = delList.length;
    } catch {}
  }

  async function loadEmployees() {
    try {
      const q = document.getElementById('emp-search').value || '';
      const dept = document.getElementById('emp-dept-filter').value || '';
      const delParam = currentEmpTab === 'deleted' ? 1 : 0;
      cachedEmployees = await API.get(`/api/employees?q=${encodeURIComponent(q)}&department=${encodeURIComponent(dept)}&deleted=${delParam}`);
      refreshDeletedCount();

      document.getElementById('employees-tbody').innerHTML = cachedEmployees.map(e => {
        const avatar = e.photo_base64
          ? `<img class="avatar-thumb" src="${e.photo_base64}" alt="avatar" />`
          : `<span class="avatar-placeholder">${(e.full_name || e.emp_code).slice(0, 1).toUpperCase()}</span>`;
        const passCol = isAdmin
          ? `<td>${e.device_password ? `<span id="pw-${e.id}">••••••</span> <button class="btn btn-secondary btn-sm" onclick="window._togglePw(${e.id}, '${e.device_password.replace(/'/g, "\\'")}')">Hiện</button>` : '-'}</td>`
          : '';
        const actionBtns = currentEmpTab === 'active'
          ? `
            <button class="btn btn-secondary btn-sm" onclick="window._viewEmpBio(${e.id})">Chi tiết</button>
            <button class="btn btn-secondary btn-sm" onclick="window._editEmp(${e.id})">Sửa</button>
            ${isAdmin ? `<button class="btn btn-danger btn-sm" onclick="window._delEmp(${e.id})">Xóa</button>` : ''}
          `
          : `
            <button class="btn btn-success btn-sm" onclick="window._restoreEmp(${e.id})">Khôi phục</button>
            <button class="btn btn-danger btn-sm" onclick="window._permDelEmp(${e.id})">Xóa vĩnh viễn</button>
          `;
        return `
          <tr>
            <td><input type="checkbox" class="emp-row-chk" value="${e.emp_code}" /></td>
            <td>${avatar}</td>
            <td><strong>${e.emp_code}</strong></td>
            <td>
              <div><strong>${e.full_name}</strong></div>
              <div style="font-size:11.5px; color:var(--muted);">MCC: ${e.full_name_ascii || toAsciiClient(e.full_name)}</div>
            </td>
            <td>${e.department || '-'}</td>
            <td>${privilegeLabel(e.device_privilege)}</td>
            <td>${e.card_number || '-'}</td>
            ${passCol}
            <td><span class="badge badge-info">${e.fingerprint_count}/10</span></td>
            <td>${e.is_deleted ? `<span class="badge badge-err">Đã xóa</span>` : (e.status === 'active' ? '<span class="badge badge-ok">Đang làm</span>' : '<span class="badge badge-warn">Nghỉ việc</span>')}</td>
            <td>${actionBtns}</td>
          </tr>
        `;
      }).join('');
    } catch (e) { showToast(e.message, true); }
  }

  window._togglePw = (id, realPw) => {
    const el = document.getElementById(`pw-${id}`);
    if (!el) return;
    el.textContent = el.textContent === '••••••' ? realPw : '••••••';
  };

  document.getElementById('btn-search-emp').onclick = loadEmployees;
  document.getElementById('btn-export-emps').onclick = () => API.downloadExcel('/api/employees/export');
  document.getElementById('chk-all-emps').addEventListener('change', (ev) => {
    document.querySelectorAll('.emp-row-chk').forEach(c => { c.checked = ev.target.checked; });
  });

  window._viewEmpBio = async (id) => {
    try {
      const bio = await API.get(`/api/employees/${id}/biometrics`);
      const fingerChips = Array.from({ length: 10 }, (_, idx) => {
        const has = bio.finger_indices.includes(idx);
        return `<span class="finger-chip ${has ? 'has' : ''}">Ngón ${idx}</span>`;
      }).join('');
      const imgHtml = bio.photo_base64
        ? `<img src="${bio.photo_base64}" style="width:90px;height:90px;border-radius:10px;border:1px solid var(--border);object-fit:cover;" />`
        : '<div style="color:var(--muted);font-size:13px;">Chưa có ảnh từ máy chấm công</div>';

      openModal(`Thông tin sinh trắc học - ${bio.full_name} (${bio.emp_code})`, `
        <div style="display:flex; gap:16px; align-items:center; margin-bottom:14px;">
          ${imgHtml}
          <div>
            <div><strong>Mã NV:</strong> ${bio.emp_code}</div>
            <div><strong>Quyền MCC:</strong> ${privilegeLabel(bio.device_privilege)}</div>
            <div><strong>Mã thẻ:</strong> ${bio.card_number || 'Không có'}</div>
            ${isAdmin ? `<div><strong>Mật khẩu MCC:</strong> ${bio.device_password || 'Không có'}</div>` : ''}
          </div>
        </div>
        <div class="form-group">
          <label>Dữ liệu vân tay đã tải (${bio.finger_indices.length}/10 ngón):</label>
          <div class="finger-grid">${fingerChips}</div>
        </div>
      `);
    } catch (e) { showToast(e.message, true); }
  };

  async function showEmpModal(emp = null) {
    if (!cachedDepartments.length) await loadDepartmentsCache();
    const defDept = cachedDepartments.find(d => d.is_default) || cachedDepartments[0];
    const selectedDeptId = emp && emp.department_id ? emp.department_id : (defDept ? defDept.id : 0);
    const deptOpts = cachedDepartments.map(d =>
      `<option value="${d.id}" ${selectedDeptId === d.id ? 'selected' : ''}>${d.name}${d.is_default ? ' (Mặc định)' : ''}</option>`
    ).join('');

    openModal(emp ? 'Sửa nhân viên (ID cố định)' : 'Thêm nhân viên', `
      <form>
        <div class="form-grid-2">
          <div class="form-group">
            <label>Mã chấm công (ID)</label>
            <input id="m-emp-code" class="w-full" value="${emp ? emp.emp_code : ''}" ${emp ? 'readonly disabled' : 'required'} />
          </div>
          <div class="form-group">
            <label>Họ và tên (Có dấu)</label>
            <input id="m-emp-name" class="w-full" value="${emp ? emp.full_name : ''}" required />
          </div>
          <div class="form-group">
            <label>Tên không dấu (Đồng bộ MCC)</label>
            <input id="m-emp-name-ascii" class="w-full" value="${emp ? (emp.full_name_ascii || toAsciiClient(emp.full_name)) : ''}" />
          </div>
          <div class="form-group">
            <label>Phòng ban</label>
            <select id="m-emp-dept" class="w-full">${deptOpts}</select>
          </div>
          <div class="form-group">
            <label>Chức vụ</label>
            <input id="m-emp-pos" class="w-full" value="${emp ? emp.position : ''}" />
          </div>
          <div class="form-group">
            <label>Quyền trên máy MCC ${isAdmin ? '' : '<span style="font-size:11px;color:var(--muted);">(Chỉ Admin)</span>'}</label>
            <select id="m-emp-priv" class="w-full" ${isAdmin ? '' : 'disabled'}>
              <option value="0" ${!emp || emp.device_privilege===0?'selected':''}>Nhân viên (0)</option>
              <option value="2" ${emp && emp.device_privilege===2?'selected':''}>Đăng ký viên (2)</option>
              <option value="6" ${emp && emp.device_privilege===6?'selected':''}>Quản lý (6)</option>
              <option value="14" ${emp && emp.device_privilege===14?'selected':''}>Quản trị máy (14)</option>
            </select>
          </div>
          <div class="form-group">
            <label>Mã thẻ từ</label>
            <input id="m-emp-card" class="w-full" value="${emp ? emp.card_number : ''}" />
          </div>
          ${isAdmin ? `
          <div class="form-group">
            <label>Mật khẩu chấm công (Admin)</label>
            <input id="m-emp-devpw" class="w-full" value="${emp && emp.device_password ? emp.device_password : ''}" />
          </div>
          ` : ''}
          <div class="form-group">
            <label>Trạng thái</label>
            <select id="m-emp-status" class="w-full">
              <option value="active" ${!emp || emp.status==='active'?'selected':''}>Đang làm</option>
              <option value="inactive" ${emp && emp.status==='inactive'?'selected':''}>Đã nghỉ</option>
            </select>
          </div>
        </div>
        <div class="modal-footer">
          <button type="submit" class="btn btn-primary">Lưu nhân viên</button>
        </div>
      </form>
    `, async () => {
      const deptId = Number(document.getElementById('m-emp-dept').value) || null;
      const payload = {
        emp_code: emp ? undefined : document.getElementById('m-emp-code').value,
        full_name: document.getElementById('m-emp-name').value,
        full_name_ascii: document.getElementById('m-emp-name-ascii').value,
        department_id: deptId,
        position: document.getElementById('m-emp-pos').value,
        device_privilege: Number(document.getElementById('m-emp-priv').value),
        card_number: document.getElementById('m-emp-card').value,
        device_password: document.getElementById('m-emp-devpw') ? document.getElementById('m-emp-devpw').value : undefined,
        status: document.getElementById('m-emp-status').value
      };
      try {
        if (emp) await API.put(`/api/employees/${emp.id}`, payload);
        else await API.post('/api/employees', payload);
        closeModal(); showToast('Đã lưu nhân viên'); loadEmployees();
      } catch (e) { showToast(e.message, true); }
    });

    // Tự động cập nhật tên không dấu khi nhập họ tên (nếu chưa sửa tay)
    let asciiTouched = false;
    const nameInput = document.getElementById('m-emp-name');
    const asciiInput = document.getElementById('m-emp-name-ascii');
    asciiInput.addEventListener('input', () => { asciiTouched = true; });
    nameInput.addEventListener('input', () => {
      if (!asciiTouched) asciiInput.value = toAsciiClient(nameInput.value);
    });
  }

  const btnEmpFetchDev = document.getElementById('btn-emp-fetch-device');
  if (btnEmpFetchDev) {
    btnEmpFetchDev.onclick = async () => {
      if (!cachedDevices.length) {
        try { cachedDevices = await API.get('/api/devices'); } catch {}
      }
      const activeDevs = cachedDevices.filter(d => d.is_active);
      if (!activeDevs.length) {
        return showToast('Chưa có máy chấm công nào đang Bật', true);
      }
      openModal('Tải nhân viên từ máy chấm công', `
        <form>
          <p style="font-size:13px; color:var(--muted); margin-bottom:10px;">Chọn máy chấm công cần tải danh sách nhân viên và vân tay về hệ thống:</p>
          <div style="display:flex; flex-direction:column; gap:6px; max-height:220px; overflow:auto; border:1px solid var(--border); padding:8px; border-radius:6px;">
            ${activeDevs.map(d => `<label style="display:flex; gap:8px; align-items:center; font-size:13px;"><input type="checkbox" class="chk-emp-fetch-dev" value="${d.id}" checked /> ${d.name} (${d.host}:${d.port})</label>`).join('')}
          </div>
          <div class="modal-footer"><button type="submit" class="btn btn-primary">Bắt đầu tải nhân viên</button></div>
        </form>
      `, async () => {
        const device_ids = Array.from(document.querySelectorAll('.chk-emp-fetch-dev:checked')).map(c => Number(c.value));
        if (!device_ids.length) return showToast('Vui lòng chọn ít nhất 1 máy', true);
        try {
          const res = await API.post('/api/devices/fetch-all-employees', { device_ids });
          closeModal();
          showToast(res.message || 'Đã tải nhân viên thành công');
          await loadDepartmentsCache();
          loadEmployees();
          refreshSummaryData();
        } catch (e) { showToast(e.message, true); }
      });
    };
  }

  document.getElementById('btn-add-emp').onclick = () => showEmpModal(null);
  window._editEmp = (id) => showEmpModal(cachedEmployees.find(e => e.id === id));
  window._delEmp = async (id) => {
    if (!confirm('Chuyển nhân viên này vào Danh sách đã xóa?')) return;
    try { await API.del(`/api/employees/${id}`); loadEmployees(); showToast('Đã chuyển vào danh sách đã xóa'); }
    catch (e) { showToast(e.message, true); }
  };
  window._restoreEmp = async (id) => {
    try { await API.post(`/api/employees/${id}/restore`); loadEmployees(); showToast('Đã khôi phục nhân viên'); }
    catch (e) { showToast(e.message, true); }
  };
  window._permDelEmp = async (id) => {
    if (!confirm('Xóa VĨNH VIỄN nhân viên này khỏi CSDL phần mềm?')) return;
    try { await API.del(`/api/employees/${id}/permanent`); loadEmployees(); showToast('Đã xóa vĩnh viễn'); }
    catch (e) { showToast(e.message, true); }
  };

  // Custom đồng bộ nhân viên lên máy MCC
  document.getElementById('btn-push-selected-emps').onclick = async () => {
    const empCodes = Array.from(document.querySelectorAll('.emp-row-chk:checked')).map(c => c.value);
    if (!empCodes.length) return showToast('Vui lòng tick chọn ít nhất 1 nhân viên', true);
    if (!cachedDevices.length) await loadDevices();
    const listHtml = cachedDevices.map(d => `
      <label class="multi-emp-item">
        <input type="checkbox" class="push-dev-chk" value="${d.id}" ${d.is_active ? 'checked' : ''} />
        <span><strong>${d.name}</strong> (${d.host})</span>
      </label>
    `).join('');
    openModal(`Đồng bộ ${empCodes.length} nhân viên lên máy MCC`, `
      <form>
        <div class="form-group">
          <label>1. Chọn các trường dữ liệu muốn đồng bộ (Custom):</label>
          <div class="multi-emp-list" style="max-height:120px;">
            <label class="multi-emp-item"><input type="checkbox" id="opt-sync-name" checked /><span>Tên NV (Không dấu)</span></label>
            ${isAdmin ? '<label class="multi-emp-item"><input type="checkbox" id="opt-sync-priv" checked /><span>Quyền trên máy MCC</span></label>' : ''}
            <label class="multi-emp-item"><input type="checkbox" id="opt-sync-card" checked /><span>Mã thẻ từ</span></label>
            ${isAdmin ? '<label class="multi-emp-item"><input type="checkbox" id="opt-sync-pw" checked /><span>Mật khẩu MCC</span></label>' : ''}
            <label class="multi-emp-item"><input type="checkbox" id="opt-sync-fp" checked /><span>Dữ liệu vân tay</span></label>
          </div>
        </div>
        <div class="form-group">
          <label>2. Chọn máy chấm công đích:</label>
          <div class="multi-emp-list">${listHtml}</div>
        </div>
        <div class="modal-footer"><button type="submit" class="btn btn-primary">Đẩy lên máy ngay</button></div>
      </form>
    `, async () => {
      const device_ids = Array.from(document.querySelectorAll('.push-dev-chk:checked')).map(c => Number(c.value));
      const privEl = document.getElementById('opt-sync-priv');
      const pwEl = document.getElementById('opt-sync-pw');
      const options = {
        sync_name: document.getElementById('opt-sync-name').checked,
        sync_privilege: isAdmin && privEl ? privEl.checked : false,
        sync_card: document.getElementById('opt-sync-card').checked,
        sync_password: isAdmin && pwEl ? pwEl.checked : false,
        sync_fingerprints: document.getElementById('opt-sync-fp').checked
      };
      try {
        const res = await API.post('/api/devices/push-employees', { emp_codes: empCodes, device_ids, options });
        closeModal(); showToast(res.message);
      } catch (e) { showToast(e.message, true); }
    });
  };

  // Xóa nhiều nhân viên đã chọn trên máy MCC (dùng cho cả danh sách hiện tại & danh sách đã xóa)
  async function openDeleteOnDevicesModal() {
    const empCodes = Array.from(document.querySelectorAll('.emp-row-chk:checked')).map(c => c.value);
    if (!empCodes.length) return showToast('Vui lòng tick chọn ít nhất 1 nhân viên để xóa trên máy MCC', true);
    if (!cachedDevices.length) await loadDevices();
    const listHtml = cachedDevices.map(d => `
      <label class="multi-emp-item">
        <input type="checkbox" class="del-dev-chk" value="${d.id}" ${d.is_active ? 'checked' : ''} />
        <span><strong>${d.name}</strong> (${d.host})</span>
      </label>
    `).join('');
    openModal(`Xóa ${empCodes.length} nhân viên trên máy MCC`, `
      <form>
        <p style="font-size:13px; color:#991b1b; margin-bottom:10px;">
          Cảnh báo: Thao tác này sẽ xóa user &amp; vân tay của các mã NV <strong>${empCodes.join(', ')}</strong> trực tiếp trên bộ nhớ máy chấm công được chọn!
        </p>
        <div class="form-group">
          <label>Chọn máy chấm công cần xóa:</label>
          <div class="multi-emp-list">${listHtml}</div>
        </div>
        <div class="modal-footer"><button type="submit" class="btn btn-danger">Xác nhận xóa trên máy</button></div>
      </form>
    `, async () => {
      const device_ids = Array.from(document.querySelectorAll('.del-dev-chk:checked')).map(c => Number(c.value));
      try {
        const res = await API.post('/api/devices/delete-user', { emp_codes: empCodes, device_ids });
        closeModal(); showToast(res.message);
      } catch (e) { showToast(e.message, true); }
    });
  }
  const btnBulkDeleteEmps = document.getElementById('btn-bulk-delete-emps');
  if (btnBulkDeleteEmps) {
    btnBulkDeleteEmps.onclick = async () => {
      const empCodes = Array.from(document.querySelectorAll('.emp-row-chk:checked')).map(c => c.value);
      if (!empCodes.length) return showToast('Vui lòng tick chọn ít nhất 1 nhân viên để xóa', true);
      const targets = cachedEmployees.filter(e => empCodes.includes(e.emp_code));
      if (!targets.length) return;
      if (!confirm(`Chuyển ${targets.length} nhân viên đã chọn vào Danh sách đã xóa?`)) return;
      try {
        await Promise.all(targets.map(e => API.del(`/api/employees/${e.id}`)));
        document.getElementById('chk-all-emps').checked = false;
        showToast(`Đã chuyển ${targets.length} nhân viên vào Danh sách đã xóa`);
        await loadDepartmentsCache();
        loadEmployees();
      } catch (e) { showToast(e.message, true); }
    };
  }
  document.getElementById('btn-delete-trash-on-dev').onclick = openDeleteOnDevicesModal;

  // 6. ATTENDANCE LOGS (Paginated)
  let logPage = 1;
  async function loadLogs(page = logPage) {
    logPage = page;
    try {
      const f = document.getElementById('log-from').value;
      const t = document.getElementById('log-to').value;
      const emp = document.getElementById('log-emp').value;
      const data = await API.get(`/api/attendance/logs?from_date=${f}&to_date=${t}&emp_code=${encodeURIComponent(emp)}&page=${page}`);
      document.getElementById('logs-tbody').innerHTML = data.items.map(l => `
        <tr>
          <td><strong>${l.emp_code}</strong></td>
          <td>${l.full_name}</td>
          <td>${l.department || '-'}</td>
          <td>${l.punch_time}</td>
          <td>${l.device_name} ${l.is_manual ? '<span class="badge badge-info">Thủ công</span>' : ''}</td>
          <td>${l.note || '-'}</td>
          <td class="${isAdmin ? '' : 'hidden'}">
            <button class="btn btn-danger btn-sm" onclick="window._delLog(${l.id})">Xóa</button>
          </td>
        </tr>
      `).join('');
      renderPagination('logs-pagination', data, loadLogs);
    } catch (e) { showToast(e.message, true); }
  }
  document.getElementById('btn-filter-logs').onclick = () => loadLogs(1);
  window._delLog = async (id) => {
    if (!confirm('Xóa bản ghi chấm công này?')) return;
    try { await API.del(`/api/attendance/logs/${id}`); loadLogs(); showToast('Đã xóa bản ghi'); }
    catch (e) { showToast(e.message, true); }
  };

  const btnAttFetchLogs = document.getElementById('btn-att-fetch-logs');
  if (btnAttFetchLogs) {
    btnAttFetchLogs.onclick = async () => {
      if (!cachedDevices.length) {
        try { cachedDevices = await API.get('/api/devices'); } catch {}
      }
      const activeDevs = cachedDevices.filter(d => d.is_active);
      if (!activeDevs.length) {
        return showToast('Chưa có máy chấm công nào đang Bật', true);
      }
      openModal('Tải dữ liệu chấm công từ máy', `
        <form>
          <p style="font-size:13px; color:var(--muted); margin-bottom:10px;">Chọn máy chấm công cần tải dữ liệu chấm công:</p>
          <div style="display:flex; flex-direction:column; gap:6px; max-height:220px; overflow:auto; border:1px solid var(--border); padding:8px; border-radius:6px;">
            ${activeDevs.map(d => `<label style="display:flex; gap:8px; align-items:center; font-size:13px;"><input type="checkbox" class="chk-att-fetch-dev" value="${d.id}" checked /> ${d.name} (${d.host}:${d.port})</label>`).join('')}
          </div>
          <div class="modal-footer"><button type="submit" class="btn btn-success">Bắt đầu tải chấm công</button></div>
        </form>
      `, async () => {
        const device_ids = Array.from(document.querySelectorAll('.chk-att-fetch-dev:checked')).map(c => Number(c.value));
        if (!device_ids.length) return showToast('Vui lòng chọn ít nhất 1 máy', true);
        try {
          const results = await API.post('/api/devices/fetch-all-logs', { device_ids });
          closeModal();
          showToast(formatFetchLogsSummary(results));
          loadLogs(1);
          refreshSummaryData();
        } catch (e) { showToast(e.message, true); }
      });
    };
  }

  document.getElementById('btn-add-log').onclick = () => {
    openModal('Thêm chấm công thủ công', `
      <form>
        <div class="form-group"><label>Mã nhân viên</label><input id="m-log-emp" class="w-full" required /></div>
        <div class="form-group"><label>Thời gian (YYYY-MM-DD HH:MM:SS)</label><input id="m-log-time" class="w-full" value="${today} 08:00:00" required /></div>
        <div class="form-group"><label>Ghi chú</label><input id="m-log-note" class="w-full" placeholder="Quên chấm công..." /></div>
        <div class="modal-footer"><button type="submit" class="btn btn-primary">Lưu</button></div>
      </form>
    `, async () => {
      try {
        await API.post('/api/attendance/logs', {
          emp_code: document.getElementById('m-log-emp').value,
          punch_time: document.getElementById('m-log-time').value,
          note: document.getElementById('m-log-note').value
        });
        closeModal(); showToast('Đã thêm dữ liệu công'); loadLogs(1); refreshSummaryData();
      } catch (e) { showToast(e.message, true); }
    });
  };

  // 7. REPORTS
  document.querySelectorAll('[data-report-tab]').forEach(btn => {
    btn.addEventListener('click', () => {
      const t = btn.dataset.reportTab;
      document.querySelectorAll('[data-report-tab]').forEach(b => b.classList.remove('active'));
      btn.classList.add('active');
      document.querySelectorAll('.report-panel').forEach(p => p.classList.add('hidden'));
      document.getElementById(`report-tab-${t}`).classList.remove('hidden');
    });
  });

  function renderInOutTable(tableId, data, warnMissing = false) {
    const maxIn = data.max_in || 3;
    const maxOut = data.max_out || 3;
    let ths = '<th>Ngày</th><th>Thứ</th><th>Mã NV</th><th>Họ tên</th><th>Phòng ban</th>';
    for (let i = 1; i <= maxIn; i++) ths += `<th>Vào ${i}</th>`;
    for (let i = 1; i <= maxOut; i++) ths += `<th>Ra ${i}</th>`;
    const trs = data.rows.map(r => {
      const isSunday = r.weekday === 'Chủ nhật';
      const isMissing = !isSunday && warnMissing && ((r.in_times.length > 0 && r.out_times.length === 0) || (r.in_times.length === 0 && r.out_times.length > 0));
      const rowCls = isSunday ? 'row-sunday' : (isMissing ? 'row-warning' : '');
      let tds = `<td>${r.date}</td><td>${r.weekday}</td><td><strong>${r.emp_code}</strong></td><td>${r.full_name}</td><td>${r.department || '-'}</td>`;
      for (let i = 0; i < maxIn; i++) tds += `<td>${r.in_times[i] || ''}</td>`;
      for (let i = 0; i < maxOut; i++) tds += `<td>${r.out_times[i] || ''}</td>`;
      return `<tr class="${rowCls}">${tds}</tr>`;
    }).join('');
    document.getElementById(tableId).innerHTML = `<thead><tr>${ths}</tr></thead><tbody>${trs}</tbody>`;
  }

  const MULTI_EMP_BATCH = 60;
  let reportEmpList = [];
  let selectedEmpCodes = new Set();
  let multiEmpLimit = MULTI_EMP_BATCH;
  let multiEmpFilterTimer = null;

  function getFilteredReportEmps() {
    const dept = (document.getElementById('rep-emp-dept')?.value || '').trim();
    const keyword = (document.getElementById('rep-emp-filter').value || '').trim().toLowerCase();
    const onlySelected = Boolean(document.getElementById('rep-emp-only-selected')?.checked);
    return reportEmpList.filter(e =>
      (!dept || (e.department || '') === dept) &&
      (!onlySelected || selectedEmpCodes.has(e.emp_code)) &&
      (!keyword || e.emp_code.toLowerCase().includes(keyword) || e.full_name.toLowerCase().includes(keyword) || (e.department || '').toLowerCase().includes(keyword))
    );
  }

  function renderMultiEmpList(resetLimit = true) {
    if (resetLimit) multiEmpLimit = MULTI_EMP_BATCH;
    const container = document.getElementById('rep-emp-list');
    const filtered = getFilteredReportEmps();
    const visible = filtered.slice(0, multiEmpLimit);
    const remaining = filtered.length - visible.length;

    if (!filtered.length) {
      container.innerHTML = '<div style="grid-column:1/-1; padding:12px; text-align:center; color:var(--muted); font-size:13px;">Không có nhân viên phù hợp.</div>';
    } else {
      container.innerHTML = visible.map(e => `
        <label class="multi-emp-item" title="${e.emp_code} - ${e.full_name}${e.department ? ' (' + e.department + ')' : ''}">
          <input type="checkbox" class="rep-emp-chk" value="${e.emp_code}" ${selectedEmpCodes.has(e.emp_code) ? 'checked' : ''} />
          <span><strong>${e.emp_code}</strong> - ${e.full_name}${e.department ? ' (' + e.department + ')' : ''}</span>
        </label>
      `).join('') + (remaining > 0 ? `<div class="multi-emp-load-more"><button type="button" class="btn btn-secondary btn-sm" id="btn-emp-load-more">Hiển thị thêm (+${Math.min(MULTI_EMP_BATCH, remaining)} / còn ${remaining})</button></div>` : '');
    }

    container.querySelectorAll('.rep-emp-chk').forEach(chk => {
      chk.addEventListener('change', () => {
        if (chk.checked) selectedEmpCodes.add(chk.value);
        else selectedEmpCodes.delete(chk.value);
        updateSelectedEmpCount(filtered.length, visible.length);
      });
    });

    document.getElementById('btn-emp-load-more')?.addEventListener('click', () => {
      multiEmpLimit += MULTI_EMP_BATCH;
      renderMultiEmpList(false);
    });

    updateSelectedEmpCount(filtered.length, visible.length);
  }

  function getSelectedEmpCodes() {
    return Array.from(selectedEmpCodes);
  }

  function updateSelectedEmpCount(totalFiltered, visibleCount) {
    const countEl = document.getElementById('rep-emp-count');
    if (!countEl) return;
    if (typeof totalFiltered === 'number' && typeof visibleCount === 'number' && totalFiltered > visibleCount) {
      countEl.textContent = `Hiện ${visibleCount}/${totalFiltered} NV | Đã chọn: ${selectedEmpCodes.size}`;
    } else {
      countEl.textContent = `Đã chọn: ${selectedEmpCodes.size} nhân viên`;
    }
  }

  document.getElementById('rep-emp-dept')?.addEventListener('change', () => renderMultiEmpList(true));
  document.getElementById('rep-emp-only-selected')?.addEventListener('change', () => renderMultiEmpList(true));
  document.getElementById('rep-emp-filter').addEventListener('input', () => {
    clearTimeout(multiEmpFilterTimer);
    multiEmpFilterTimer = setTimeout(() => renderMultiEmpList(true), 120);
  });
  document.getElementById('rep-emp-list')?.addEventListener('scroll', (ev) => {
    const el = ev.currentTarget;
    if (el.scrollTop + el.clientHeight >= el.scrollHeight - 40) {
      const total = getFilteredReportEmps().length;
      if (multiEmpLimit < total) {
        multiEmpLimit += MULTI_EMP_BATCH;
        renderMultiEmpList(false);
      }
    }
  });
  document.getElementById('btn-emp-select-all').onclick = () => {
    getFilteredReportEmps().forEach(e => selectedEmpCodes.add(e.emp_code));
    renderMultiEmpList(false);
  };
  document.getElementById('btn-emp-clear-all').onclick = () => {
    selectedEmpCodes.clear();
    renderMultiEmpList(false);
  };

  async function loadEmployeesForSelect() {
    try {
      reportEmpList = await API.get('/api/employees');
      renderMultiEmpList();
    } catch {}
  }

  async function loadDailyReport() {
    try {
      const from = document.getElementById('rep-daily-from').value || today;
      const to = document.getElementById('rep-daily-to').value || from;
      const dept = document.getElementById('rep-daily-dept').value;
      const data = await API.get(`/api/reports/daily?from_date=${from}&to_date=${to}&department=${encodeURIComponent(dept)}`);
      renderInOutTable('rep-daily-table', data, true);
    } catch (e) { showToast(e.message, true); }
  }

  document.getElementById('btn-view-daily').onclick = loadDailyReport;
  document.getElementById('btn-export-daily').onclick = () => {
    const from = document.getElementById('rep-daily-from').value || today;
    const to = document.getElementById('rep-daily-to').value || from;
    const dept = document.getElementById('rep-daily-dept').value;
    API.downloadExcel(`/api/reports/export/daily?from_date=${from}&to_date=${to}&department=${encodeURIComponent(dept)}`);
  };

  document.getElementById('btn-view-monthly').onclick = async () => {
    try {
      const m = document.getElementById('rep-monthly-month').value;
      const dept = document.getElementById('rep-monthly-dept').value;
      const data = await API.get(`/api/reports/monthly?month=${m}&department=${encodeURIComponent(dept)}`);
      renderInOutTable('rep-monthly-table', { max_in: data.max_in, max_out: data.max_out, rows: data.details }, true);
    } catch (e) { showToast(e.message, true); }
  };
  document.getElementById('btn-export-monthly').onclick = () => {
    const m = document.getElementById('rep-monthly-month').value;
    const dept = document.getElementById('rep-monthly-dept').value;
    API.downloadExcel(`/api/reports/export/monthly?month=${m}&department=${encodeURIComponent(dept)}`);
  };

  document.getElementById('btn-view-emp').onclick = async () => {
    try {
      const codes = getSelectedEmpCodes();
      if (!codes.length) return showToast('Vui lòng chọn ít nhất 1 nhân viên', true);
      const m = document.getElementById('rep-emp-month').value;
      const data = await API.get(`/api/reports/employee?emp_codes=${encodeURIComponent(codes.join(','))}&month=${m}`);
      const container = document.getElementById('rep-emp-results');
      const maxIn = data.max_in || 3;
      const maxOut = data.max_out || 3;
      let ths = '<th>Ngày</th><th>Thứ</th><th>Mã NV</th><th>Họ tên</th><th>Phòng ban</th>';
      for (let i = 1; i <= maxIn; i++) ths += `<th>Vào ${i}</th>`;
      for (let i = 1; i <= maxOut; i++) ths += `<th>Ra ${i}</th>`;

      container.innerHTML = data.employees.map(emp => {
        const trs = emp.rows.map(r => {
          const isSunday = r.weekday === 'Chủ nhật';
          let tds = `<td>${r.date}</td><td>${r.weekday}</td><td><strong>${r.emp_code}</strong></td><td>${r.full_name}</td><td>${r.department || '-'}</td>`;
          for (let i = 0; i < maxIn; i++) tds += `<td>${r.in_times[i] || ''}</td>`;
          for (let i = 0; i < maxOut; i++) tds += `<td>${r.out_times[i] || ''}</td>`;
          return `<tr class="${isSunday ? 'row-sunday' : ''}">${tds}</tr>`;
        }).join('');
        return `
          <div class="emp-report-block">
            <div class="emp-report-header">Nhân viên: ${emp.full_name} (${emp.emp_code})${emp.department ? ' - ' + emp.department : ''}</div>
            <div class="table-wrap"><table><thead><tr>${ths}</tr></thead><tbody>${trs}</tbody></table></div>
          </div>
        `;
      }).join('');
    } catch (e) { showToast(e.message, true); }
  };
  document.getElementById('btn-export-emp').onclick = () => {
    const codes = getSelectedEmpCodes();
    if (!codes.length) return showToast('Vui lòng chọn ít nhất 1 nhân viên để xuất Excel', true);
    const m = document.getElementById('rep-emp-month').value;
    API.downloadExcel(`/api/reports/export/employee?emp_codes=${encodeURIComponent(codes.join(','))}&month=${m}`);
  };

  // 8. AUDIT LOG & SETTINGS, USERS
  function renderAuditActionBadge(action) {
    const a = (action || '').toLowerCase();
    if (a.includes('xóa') || a.includes('lỗi') || a.includes('thất bại')) {
      return `<span class="badge badge-err">${action}</span>`;
    }
    if (a.includes('sửa') || a.includes('cập nhật') || a.includes('cài đặt') || a.includes('đổi mật khẩu')) {
      return `<span class="badge badge-warn">${action}</span>`;
    }
    if (a.includes('thêm') || a.includes('khôi phục') || a.includes('backup') || a.includes('tạo')) {
      return `<span class="badge badge-ok">${action}</span>`;
    }
    return `<span class="badge badge-info">${action}</span>`;
  }

  let auditPage = 1;
  async function loadAuditLogs(page = auditPage) {
    if (!isAdmin) return;
    auditPage = page;
    try {
      const data = await API.get(`/api/audit-logs?page=${page}`);
      document.getElementById('audit-tbody').innerHTML = data.items.map(a => `
        <tr>
          <td>${a.created_at}</td>
          <td><strong>${a.username}</strong></td>
          <td>${renderAuditActionBadge(a.action)}</td>
          <td>${a.target || '-'}</td>
          <td>${a.detail || '-'}</td>
        </tr>
      `).join('');
      renderPagination('audit-pagination', data, loadAuditLogs);
    } catch {}
  }

  document.getElementById('btn-refresh-audit').onclick = () => loadAuditLogs(1);
  document.getElementById('btn-download-db').onclick = () => API.downloadExcel('/api/system/backup-db');

  async function loadSettingsPage() {
    if (!isAdmin) return;
    try {
      const s = await API.get('/api/settings');
      document.getElementById('set-split-time').value = s.split_time || '12:00';
      document.getElementById('set-company').value = s.company_name || '';
      document.getElementById('set-idle-timeout').value = s.device_idle_timeout_minutes || '5';
      document.getElementById('set-history-limit').value = s.history_page_limit || '15';
      document.getElementById('set-autosync-enabled').value = s.auto_sync_enabled || 'false';
      document.getElementById('set-autosync-mode').value = s.auto_sync_mode || 'interval';
      document.getElementById('set-autosync-interval').value = s.auto_sync_interval_minutes || '30';
      document.getElementById('set-autosync-fixed').value = s.auto_sync_fixed_times || '08:30,12:30,17:45';
      document.getElementById('set-autobackup-enabled').value = s.auto_backup_device_enabled || 'false';
      document.getElementById('set-autobackup-time').value = s.auto_backup_device_time || '23:00';
      document.getElementById('set-autobackup-keep').value = s.auto_backup_keep_count || '10';

      const users = await API.get('/api/users');
      document.getElementById('users-tbody').innerHTML = users.map(u => `
        <tr>
          <td><strong>${u.username}</strong></td>
          <td>${u.full_name}</td>
          <td><span class="badge ${u.role==='admin'?'badge-info':'badge-ok'}">${u.role}</span></td>
          <td>${u.is_active ? '<span class="badge badge-ok">Hoạt động</span>' : '<span class="badge badge-err">Khóa</span>'}</td>
          <td>
            <button class="btn btn-secondary btn-sm" onclick="window._changeUserPwModal(${u.id}, '${u.username}')">Đổi MK</button>
            ${u.username !== 'admin' ? `<button class="btn btn-danger btn-sm" onclick="window._delUser(${u.id})">Xóa</button>` : ''}
          </td>
        </tr>
      `).join('');
    } catch (e) { showToast(e.message, true); }
  }

  window._changeUserPwModal = (userId, username) => {
    openModal(`Đổi mật khẩu tài khoản: ${username}`, `
      <form>
        <div class="form-group"><label>Mật khẩu mới</label><input type="password" id="m-u-newpw" class="w-full" required /></div>
        <div class="form-group"><label>Nhập lại mật khẩu mới</label><input type="password" id="m-u-newpw2" class="w-full" required /></div>
        <div class="modal-footer"><button type="submit" class="btn btn-primary">Lưu mật khẩu</button></div>
      </form>
    `, async () => {
      const p1 = document.getElementById('m-u-newpw').value;
      const p2 = document.getElementById('m-u-newpw2').value;
      if (p1 !== p2) return showToast('Mật khẩu nhập lại không khớp', true);
      try {
        await API.put(`/api/users/${userId}`, { password: p1 });
        closeModal(); showToast(`Đã đổi mật khẩu cho tài khoản ${username}`);
      } catch (e) { showToast(e.message, true); }
    });
  };

  document.getElementById('settings-form').addEventListener('submit', async (e) => {
    e.preventDefault();
    try {
      await API.put('/api/settings', {
        split_time: document.getElementById('set-split-time').value,
        company_name: document.getElementById('set-company').value,
        device_idle_timeout_minutes: document.getElementById('set-idle-timeout').value,
        history_page_limit: document.getElementById('set-history-limit').value,
        auto_sync_enabled: document.getElementById('set-autosync-enabled').value,
        auto_sync_mode: document.getElementById('set-autosync-mode').value,
        auto_sync_interval_minutes: document.getElementById('set-autosync-interval').value,
        auto_sync_fixed_times: document.getElementById('set-autosync-fixed').value,
        auto_backup_device_enabled: document.getElementById('set-autobackup-enabled').value,
        auto_backup_device_time: document.getElementById('set-autobackup-time').value,
        auto_backup_keep_count: document.getElementById('set-autobackup-keep').value
      });
      showToast('Đã lưu cài đặt hệ thống');
    } catch (e) { showToast(e.message, true); }
  });

  document.getElementById('btn-add-user').onclick = () => {
    openModal('Thêm tài khoản mới', `
      <form>
        <div class="form-group"><label>Tên đăng nhập</label><input id="m-u-name" class="w-full" placeholder="VD: ketoan01 (không dấu, không khoảng trắng)" required /></div>
        <div class="form-group"><label>Họ tên</label><input id="m-u-full" class="w-full" placeholder="Họ tên người dùng" /></div>
        <div class="form-group"><label>Mật khẩu (tối thiểu 4 ký tự)</label><input type="password" id="m-u-pass" class="w-full" minlength="4" placeholder="Nhập mật khẩu >= 4 ký tự" required /></div>
        <div class="form-group">
          <label>Quyền</label>
          <select id="m-u-role" class="w-full">
            <option value="user">Nhân viên / Kế toán (user)</option>
            <option value="admin">Quản trị (admin)</option>
          </select>
        </div>
        <div class="modal-footer"><button type="submit" class="btn btn-primary">Tạo tài khoản</button></div>
      </form>
    `, async () => {
      const username = document.getElementById('m-u-name').value.trim();
      const password = document.getElementById('m-u-pass').value;
      if (!username || /\s/.test(username)) {
        return showToast('Tên đăng nhập không được trống hoặc chứa khoảng trắng', true);
      }
      if (password.length < 4) {
        return showToast('Mật khẩu phải có tối thiểu 4 ký tự', true);
      }
      try {
        await API.post('/api/users', {
          username,
          full_name: document.getElementById('m-u-full').value.trim(),
          password,
          role: document.getElementById('m-u-role').value
        });
        closeModal(); showToast('Đã tạo tài khoản thành công'); loadSettingsPage();
      } catch (e) { showToast(e.message, true); }
    });
  };

  window._delUser = async (id) => {
    if (!confirm('Xóa tài khoản này?')) return;
    try { await API.del(`/api/users/${id}`); loadSettingsPage(); showToast('Đã xóa tài khoản'); }
    catch (e) { showToast(e.message, true); }
  };

  loadDashboard();
  // Tự động làm mới Sidebar bên phải mỗi 30 giây
  setInterval(refreshSummaryData, 30000);
})();
