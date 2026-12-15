@echo off
rem Publica DiscFast en GitHub (PoxiiTV/DiscFast): build, SHA256SUMS.txt firmado y release.
rem Las copias instaladas solo aceptan releases firmadas con %USERPROFILE%\.discfast\minisign.key.
rem Antes: sube la version en Cargo.toml y escribe su seccion "## vX.Y.Z" en CHANGELOG.md.
setlocal
cd /d "%~dp0"
set "REPO=PoxiiTV/DiscFast"
set "KEY=%USERPROFILE%\.discfast\minisign.key"
set "MINISIGN=%LOCALAPPDATA%\Microsoft\WinGet\Packages\jedisct1.minisign_Microsoft.Winget.Source_8wekyb3d8bbwe\minisign-win64\x86_64\minisign.exe"
if not exist "%MINISIGN%" set "MINISIGN=minisign"
if not exist "%KEY%" (echo [DiscFast] Falta la clave de firma: %KEY% & goto :fail)

for /f "tokens=2 delims== " %%v in ('findstr /b /c:"version = " Cargo.toml') do if not defined VERSION set "VERSION=%%~v"
set "TAG=v%VERSION%"
gh release view %TAG% --repo %REPO% >nul 2>nul && (echo [DiscFast] %TAG% ya esta publicada: sube la version en Cargo.toml. & goto :fail)

rem Las notas: la seccion "## vX.Y.Z" de CHANGELOG.md, hasta la siguiente.
powershell -NoProfile -Command "$t = Get-Content CHANGELOG.md -Raw -Encoding UTF8; $m = [regex]::Match($t, '(?ms)^## %TAG%\b.*?(?=^## v|\z)'); if (-not $m.Success) { exit 1 }; [IO.File]::WriteAllText('target\release-notes.md', $m.Value.Trim())" || (echo [DiscFast] CHANGELOG.md no tiene la seccion "## %TAG%". & goto :fail)

call "%~dp0build.bat" || goto :fail

cd dist
powershell -NoProfile -Command "$l = Get-ChildItem *.exe | ForEach-Object { '{0}  {1}' -f (Get-FileHash $_.FullName -Algorithm SHA256).Hash.ToLower(), $_.Name }; [IO.File]::WriteAllText('SHA256SUMS.txt', ($l -join \"`n\") + \"`n\")" || goto :fail
rem El comentario firmado nombra la release (src/update/signature.rs): no se puede reutilizar en otra.
"%MINISIGN%" -S -s "%KEY%" -t "yapfast %TAG% SHA256SUMS.txt" -m SHA256SUMS.txt || goto :fail
"%MINISIGN%" -V -p ..\packaging\keys\stable.pub -m SHA256SUMS.txt || goto :fail

gh release create %TAG% *.exe SHA256SUMS.txt SHA256SUMS.txt.minisig --repo %REPO% --target main --title "DiscFast %TAG%" --notes-file ..\target\release-notes.md || goto :fail
echo [DiscFast] Publicada %TAG%: https://github.com/%REPO%/releases/tag/%TAG%
exit /b 0

:fail
echo [DiscFast] ERROR al publicar.
pause
exit /b 1
