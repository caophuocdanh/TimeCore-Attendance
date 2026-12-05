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
pause
    exit /b 1
)

echo.
echo [1/2] Dang build ban release (cargo build --release)...
cargo build --release
if errorlevel 1 (
    echo [LOI] Build that bai!
pause
    exit /b 1
)

if not exist "target\release\timecore-attendance.exe" (
    echo [LOI] Khong tim thay file target\release\timecore-attendance.exe
pause
    exit /b 1
)

echo.
echo [2/2] Dang dong goi vao thu muc dist\ ...
tasklist /fi "imagename eq timecore-attendance.exe" | find /i "timecore-attendance.exe" >nul
if not errorlevel 1 (
    echo [INFO] Phat hien timecore-attendance.exe dang chay, dang tat tien trinh...
    taskkill /f /im timecore-attendance.exe >nul 2>&1
    ping -n 2 127.0.0.1 >nul
)

if not exist "dist" mkdir "dist"
if exist "dist\static" rmdir /s /q "dist\static"
mkdir "dist\static"

copy /y "target\release\timecore-attendance.exe" "dist\timecore-attendance.exe" >nul
if errorlevel 1 (
    echo [LOI] Khong the ghi de dist\timecore-attendance.exe. Hay thoat ung dung dang chay trong dist\ roi thu lai!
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
pause
exit /b 0
