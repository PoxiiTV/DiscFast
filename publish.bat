@echo off
rem Sube DiscFast a GitHub (PoxiiTV/DiscFast, rama main) con un historial limpio:
rem cada subida es un commit "foto" del codigo de la rama local discfast, con tu
rem autor de git y el mensaje que le des. El historial completo (con el de
rem Yapfast, que hace falta para los merges) se queda solo en este PC.
rem Uso: publish.bat "feat: lo que cambia"   (sin mensaje usa el del ultimo commit)
setlocal
cd /d "%~dp0"
set "MSG=%~1"
git diff --quiet HEAD || (echo [DiscFast] Hay cambios sin commitear. & goto :fail)
git fetch -q origin main 2>nul
for /f %%t in ('git rev-parse discfast:') do set "TREE=%%t"
set "PARENT="
for /f %%p in ('git rev-parse -q --verify origin/main 2^>nul') do set "PARENT=%%p"
if defined PARENT (
  for /f %%t in ('git rev-parse %PARENT%:') do if "%%t"=="%TREE%" (echo [DiscFast] GitHub ya tiene este codigo. & exit /b 0)
)
if not defined MSG for /f "delims=" %%m in ('git log -1 --format^=%%s discfast') do set "MSG=%%m"
if defined PARENT (
  for /f %%c in ('git commit-tree %TREE% -p %PARENT% -m "%MSG%"') do set "COMMIT=%%c"
) else (
  for /f %%c in ('git commit-tree %TREE% -m "%MSG%"') do set "COMMIT=%%c"
)
if not defined COMMIT goto :fail
git push origin %COMMIT%:refs/heads/main || goto :fail
echo [DiscFast] Subido: %MSG%
exit /b 0

:fail
echo [DiscFast] ERROR al subir.
pause
exit /b 1
