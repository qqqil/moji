@echo off
setlocal
powershell.exe -NoLogo -NoProfile -ExecutionPolicy Bypass -File "%~dp0install.ps1" %*
set "CODE=%ERRORLEVEL%"
if not "%CODE%"=="0" (
  echo Install failed with exit code %CODE%.
  pause
  exit /b %CODE%
)
if not defined MOJI_NO_PAUSE pause
exit /b 0
