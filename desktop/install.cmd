@echo off
setlocal
powershell.exe -NoLogo -NoProfile -ExecutionPolicy Bypass -File "%~dp0install.ps1" %*
set "CODE=%ERRORLEVEL%"
if not "%CODE%"=="0" (
  echo.
  echo Install failed (exit code %CODE%).
  pause
  exit /b %CODE%
)
echo %cmdcmdline% | findstr /i /c:"/c" >nul
if not errorlevel 1 (
  echo.
  pause
)
exit /b 0
