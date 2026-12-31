@echo off
setlocal DisableDelayedExpansion
set "CG_ENTRY=%~dp0windows_entry.py"
set "CG_ROOT=%~dp0.."
if defined CG_PORTABLE_PYTHON if exist "%CG_PORTABLE_PYTHON%" goto portable
if exist "%CG_ROOT%\runtime\python\python.exe" goto bundled
if exist "%CG_ROOT%\controller\.venv\Scripts\python.exe" goto venv
py -3 -c "import sys; sys.exit(0)" >nul 2>&1
if not errorlevel 1 goto launcher
python -c "import sys; sys.exit(0)" >nul 2>&1
if not errorlevel 1 goto system
>&2 echo Python runtime not found. Install Python for source deployment or use the complete portable package.
exit /b 1
:portable
"%CG_PORTABLE_PYTHON%" "%CG_ENTRY%" %*
exit /b %errorlevel%
:bundled
"%CG_ROOT%\runtime\python\python.exe" "%CG_ENTRY%" %*
exit /b %errorlevel%
:venv
"%CG_ROOT%\controller\.venv\Scripts\python.exe" "%CG_ENTRY%" %*
exit /b %errorlevel%
:launcher
py -3 "%CG_ENTRY%" %*
exit /b %errorlevel%
:system
python "%CG_ENTRY%" %*
exit /b %errorlevel%
