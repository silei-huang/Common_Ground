@echo off
call "%~dp0management\windows-entry.cmd" cg-server %*
exit /b %errorlevel%
