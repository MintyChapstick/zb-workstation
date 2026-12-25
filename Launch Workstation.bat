@echo off
rem ZB Workstation launcher - double-click me.
cd /d "%~dp0"
where java >nul 2>nul
if errorlevel 1 (
  echo Java not found. Install JDK 17+ from https://adoptium.net and try again.
  pause
  exit /b 1
)
if exist dist\Workstation.jar (
  start "" javaw -jar dist\Workstation.jar dist\zbnode.exe
) else if exist Workstation.jar (
  start "" javaw -jar Workstation.jar zbnode.exe
) else (
  echo Workstation.jar not found next to this launcher or in dist\.
  pause
)
