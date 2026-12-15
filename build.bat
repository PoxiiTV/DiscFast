@echo off
rem DiscFast release: un .exe portable + instalador, en dist\.
rem El portable es solo discfast.exe: sin el helper de plugins, los plugins no corren
rem en el portable (vienen apagados por defecto). El instalador si los trae.
setlocal
cd /d "%~dp0"
call scripts\discfast-env.bat || goto :fail

for /f "tokens=2 delims== " %%v in ('findstr /b /c:"version = " Cargo.toml') do if not defined VERSION set "VERSION=%%~v"
echo [DiscFast] Version %VERSION%

rem Una release: canal Stable, para que el actualizador compare versiones.
set YAPFAST_RELEASE=1
cargo build --locked --release || goto :fail

set "OUT=target\discfast-package"
if exist dist rmdir /s /q dist
if exist "%OUT%" rmdir /s /q "%OUT%"
mkdir dist "%OUT%" || goto :fail
copy /y target\release\discfast.exe "%OUT%\" >nul || goto :fail
copy /y target\release\yapfast-plugins.exe "%OUT%\" >nul || goto :fail
copy /y LICENSE "%OUT%\LICENSE.txt" >nul || goto :fail

copy /y target\release\discfast.exe "dist\DiscFast-%VERSION%-windows-x64-portable.exe" >nul || goto :fail

set "ISCC=%ProgramFiles(x86)%\Inno Setup 6\ISCC.exe"
if not exist "%ISCC%" (echo [DiscFast] Sin Inno Setup 6: solo portable. & goto :done)
"%ISCC%" /Q /DAppVersion=%VERSION% /DVersionNumber=%VERSION%.0 /DSourceDir="%CD%\%OUT%" /O"%CD%\dist" packaging\windows\discfast.iss || goto :fail

:done
echo.
echo [DiscFast] Listo:
dir /b dist
for %%f in (dist\*.exe) do echo [DiscFast] %%~nxf: %%~zf bytes
exit /b 0

:fail
echo [DiscFast] ERROR en el build.
pause
exit /b 1
