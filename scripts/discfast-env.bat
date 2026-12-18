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
rem whisper.cpp (DiscFast+'s transcription): the cmake crate gives Visual
rem Studio's build its Release flags without /O2, which leaves it unoptimized
rem and some twenty times slower. Given here, whisper-rs-sys passes them on.
set "CMAKE_C_FLAGS_RELEASE=-nologo -MT -Brepro -W0 /O2 /Ob2 /DNDEBUG"
set "CMAKE_CXX_FLAGS_RELEASE=/utf-8 -nologo -MT -Brepro -W0 /O2 /Ob2 /DNDEBUG"
set DISCFAST_ENV=1
