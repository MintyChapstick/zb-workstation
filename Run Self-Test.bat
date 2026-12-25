@echo off
cd /d "%~dp0"
if exist dist\zbnode.exe (dist\zbnode.exe selftest) else (zbnode.exe selftest)
pause
