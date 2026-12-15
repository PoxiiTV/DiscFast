@echo off
rem DiscFast en modo desarrollo (perfil "fast": compila rapido, incremental).
cd /d "%~dp0"
call scripts\discfast-env.bat || (pause & exit /b 1)
cargo run --locked --profile fast --bin discfast %*
if errorlevel 1 pause
