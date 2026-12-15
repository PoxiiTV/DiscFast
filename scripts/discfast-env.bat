@echo off
rem Toolchain for a native Windows build: MSVC + Windows SDK, LLVM/Clang and NASM.
if defined DISCFAST_ENV exit /b 0
set "VSWHERE=%ProgramFiles(x86)%\Microsoft Visual Studio\Installer\vswhere.exe"
for /f "usebackq delims=" %%i in (`call "%VSWHERE%" -latest -products * -property installationPath`) do set "VSDIR=%%i"
if not defined VSDIR (echo [DiscFast] Falta Visual Studio Build Tools con C++. & exit /b 1)
call "%VSDIR%\VC\Auxiliary\Build\vcvars64.bat" >nul 2>&1 || exit /b 1
set "PATH=%ProgramFiles%\LLVM\bin;%LOCALAPPDATA%\bin\NASM;%ProgramFiles%\NASM;%PATH%"
set "LIBCLANG_PATH=%ProgramFiles%\LLVM\bin"
where nasm >nul 2>nul || (echo [DiscFast] Falta NASM: winget install NASM.NASM & exit /b 1)
where clang-cl >nul 2>nul || (echo [DiscFast] Falta LLVM: winget install LLVM.LLVM & exit /b 1)
set DISCFAST_ENV=1
