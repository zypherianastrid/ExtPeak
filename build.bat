@echo off
setlocal EnableExtensions
cd /d "%~dp0"
setlocal EnableDelayedExpansion

set "RC=0"
if not exist "dist" mkdir "dist"
set "LOG=dist\build.log"
>"!LOG!" echo === ExtPeak Build Log ===

echo ============================================
echo   ExtPeak - Build Windows x64 + Installer
echo ============================================

where cargo >nul 2>&1
if errorlevel 1 (
    if exist "%USERPROFILE%\.cargo\bin\cargo.exe" (
        set "PATH=%USERPROFILE%\.cargo\bin;%PATH%"
    )
)
where cargo >nul 2>&1
if errorlevel 1 (
    echo [ERROR] cargo tidak ditemukan. Pasang Rust dari https://rustup.rs lalu jalankan lagi.
    >>"!LOG!" echo [ERROR] cargo tidak ditemukan.
    set "RC=1"
    goto :finish
)

where rustup >nul 2>&1
if not errorlevel 1 (
    rustup target add x86_64-pc-windows-msvc >>"!LOG!" 2>&1
)

echo [1/4] cargo build --release --target x86_64-pc-windows-msvc
echo       (Sedang mengompilasi Rust release, mohon tunggu...)
cargo build --release --target x86_64-pc-windows-msvc
if errorlevel 1 (
    echo.
    echo [ERROR] Build Rust gagal. Periksa pesan error compiler di atas.
    echo [INFO] Pastikan Visual Studio Build Tools C++ dan Rust MSVC terpasang.
    >>"!LOG!" echo [ERROR] cargo build gagal.
    set "RC=1"
    goto :finish
)

set "PORTABLE_EXE=target\x86_64-pc-windows-msvc\release\extpeak.exe"
if not exist "!PORTABLE_EXE!" (
    echo [ERROR] Hasil build tidak ditemukan: !PORTABLE_EXE!
    >>"!LOG!" echo [ERROR] Hasil build tidak ditemukan: !PORTABLE_EXE!
    set "RC=1"
    goto :finish
)

echo [2/4] Menyalin paket portable ke dist\ExtPeak-Portable-x64\
if not exist "dist\ExtPeak-Portable-x64" mkdir "dist\ExtPeak-Portable-x64"
copy /y "!PORTABLE_EXE!" "dist\ExtPeak-Portable-x64\extpeak.exe" >nul
if errorlevel 1 (
    echo [ERROR] Gagal menyalin exe portable.
    set "RC=1"
    goto :finish
)
copy /y "README.md" "dist\ExtPeak-Portable-x64\README.md" >nul
if errorlevel 1 (
    echo [ERROR] Gagal menyalin README ke paket portable.
    set "RC=1"
    goto :finish
)

echo [3/4] Mencari Inno Setup 6 (ISCC)
call :find_iscc
if not defined ISCC (
    echo [PERINGATAN] Inno Setup 6 belum terpasang. Mencoba memasang lewat winget...
    where winget >nul 2>&1
    if errorlevel 1 (
        echo [ERROR] winget tidak ditemukan dan Inno Setup 6 belum terpasang.
        echo [ERROR] Pasang Inno Setup 6 dari https://jrsoftware.org/isinfo.php lalu jalankan lagi.
        echo [INFO] Exe portable sudah ada di dist\ExtPeak-Portable-x64\extpeak.exe tetapi installer BELUM dibuat.
        set "RC=1"
        goto :finish
    )
    winget install --id JRSoftware.InnoSetup -e --accept-source-agreements --accept-package-agreements
    call :find_iscc
    if not defined ISCC (
        echo [INFO] Mencoba pemasangan Inno Setup 6 mode user...
        winget install --id JRSoftware.InnoSetup -e --scope user --accept-source-agreements --accept-package-agreements
        call :find_iscc
    )
)
if not defined ISCC (
    echo [ERROR] Inno Setup 6 tidak ditemukan sesudah percobaan winget.
    echo [ERROR] Pasang Inno Setup 6 dari https://jrsoftware.org/isinfo.php lalu jalankan lagi.
    echo [INFO] Exe portable sudah ada di dist\ExtPeak-Portable-x64\extpeak.exe tetapi installer BELUM dibuat.
    set "RC=1"
    goto :finish
)

echo [4/4] Membuat installer dengan !ISCC!
"!ISCC!" installer\extpeak.iss
if errorlevel 1 (
    echo [ERROR] Pembuatan installer gagal. Periksa pesan ISCC di atas.
    >>"!LOG!" echo [ERROR] Pembuatan installer gagal.
    set "RC=1"
    goto :finish
)

set "INSTALLER=dist\ExtPeak-Setup-0.1.0-x64.exe"
if not exist "!INSTALLER!" (
    echo [ERROR] ISCC selesai tetapi installer tidak ditemukan: !INSTALLER!
    set "RC=1"
    goto :finish
)

echo.
echo Selesai. Installer: !INSTALLER!
echo Portable: dist\ExtPeak-Portable-x64\extpeak.exe
echo SHA256 installer:
certutil -hashfile "!INSTALLER!" SHA256
if errorlevel 1 echo [WARN] certutil gagal menghitung SHA256 installer.

:finish
if not defined EXTPEAK_NO_PAUSE (
    set "_CMDLINE=!cmdcmdline!"
    if /i "!_CMDLINE!" neq "!_CMDLINE:/c=!" (
        echo.
        pause
    )
)
exit /b !RC!

:find_iscc
set "ISCC="
for /f "delims=" %%I in ('where ISCC 2^>nul') do if not defined ISCC set "ISCC=%%I"
if not defined ISCC if exist "%ProgramFiles(x86)%\Inno Setup 6\ISCC.exe" set "ISCC=%ProgramFiles(x86)%\Inno Setup 6\ISCC.exe"
if not defined ISCC if exist "%ProgramFiles%\Inno Setup 6\ISCC.exe" set "ISCC=%ProgramFiles%\Inno Setup 6\ISCC.exe"
if not defined ISCC if exist "%LocalAppData%\Programs\Inno Setup 6\ISCC.exe" set "ISCC=%LocalAppData%\Programs\Inno Setup 6\ISCC.exe"
if not defined ISCC if exist "%USERPROFILE%\scoop\apps\innosetup\current\ISCC.exe" set "ISCC=%USERPROFILE%\scoop\apps\innosetup\current\ISCC.exe"
if not defined ISCC call :find_iscc_reg "HKLM\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\Inno Setup 6_is1"
if not defined ISCC call :find_iscc_reg "HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\Inno Setup 6_is1"
if not defined ISCC call :find_iscc_reg "HKCU\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\Inno Setup 6_is1"
goto :eof

:find_iscc_reg
for /f "tokens=2,*" %%A in ('reg query "%~1" /v InstallLocation 2^>nul ^| find /i "InstallLocation"') do (
    if exist "%%~B\ISCC.exe" set "ISCC=%%~B\ISCC.exe"
    if not defined ISCC if exist "%%~BISCC.exe" set "ISCC=%%~BISCC.exe"
)
goto :eof
