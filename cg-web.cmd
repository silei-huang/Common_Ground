@echo off
call "%~dp0management\windows-entry.cmd" cg-web %*
exit /b %errorlevel%
