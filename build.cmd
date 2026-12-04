@echo off
setlocal enabledelayedexpansion
chcp 65001 >nul

cd /d "%~dp0"

echo ==================================================
echo   Build TimeCore Attendance (timecore-attendance)
echo ==================================================

where cargo >nul 2>&1
if errorlevel 1 (
    echo [LOI] Khong tim thay 'cargo'. Vui long cai dat Rust toolchain truoc.
    exit /b 1
)

echo.
echo [1/2] Dang build ban release (cargo build --release)...
cargo build --release
if errorlevel 1 (
    echo [LOI] Build that bai!
    exit /b 1
)

if not exist "target\release\timecore-attendance.exe" (
    echo [LOI] Khong tim thay file target\release\timecore-attendance.exe
    exit /b 1
)

echo.
echo [2/2] Dang dong goi vao thu muc dist\ ...
if exist "dist" (
    rmdir /s /q "dist"
)
mkdir "dist"
mkdir "dist\static"

copy /y "target\release\timecore-attendance.exe" "dist\timecore-attendance.exe" >nul
if errorlevel 1 (
    echo [LOI] Khong the copy file thuc thi vao dist\
    exit /b 1
)

xcopy /e /i /y /q "static\*" "dist\static\" >nul
if errorlevel 1 (
    echo [LOI] Khong the copy thu muc static\ vao dist\static\
    exit /b 1
)

echo.
echo ==================================================
echo   Hoan tat. Thu muc phat hanh: %~dp0dist\
echo   - dist\timecore-attendance.exe
echo   - dist\static\
echo ==================================================
exit /b 0
