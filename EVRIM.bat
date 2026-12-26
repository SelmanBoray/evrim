@echo off
chcp 65001 >nul
cd /d "%~dp0"
set "EXE=target\release\evrim.exe"
if exist "%EXE%" goto ac

where cargo >nul 2>nul
if errorlevel 1 set "PATH=%USERPROFILE%\.cargo\bin;%PATH%"
where cargo >nul 2>nul
if errorlevel 1 goto rustyok

echo EVRİM derleniyor; ilk derleme uzun sürer.
cargo build --release
if errorlevel 1 goto hata

:ac
start "" "%EXE%" %*
exit /b 0

:rustyok
echo Rust kurulu değil.
echo https://rustup.rs adresinden kurun, sonra bu dosyayı yeniden açın.
pause
exit /b 1

:hata
echo.
echo Derleme tamamlanamadı. Hata yukarıda yazıyor.
echo "link.exe not found" yazıyorsa Visual Studio Build Tools içinden
echo "Desktop development with C++" bölümünü kurun:
echo https://visualstudio.microsoft.com/visual-cpp-build-tools/
pause
exit /b 1
