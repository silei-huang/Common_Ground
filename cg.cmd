@echo off
call "%~dp0management\windows-entry.cmd" cg %*
exit /b %errorlevel%
