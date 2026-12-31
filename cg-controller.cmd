@echo off
call "%~dp0management\windows-entry.cmd" cg-controller %*
exit /b %errorlevel%
