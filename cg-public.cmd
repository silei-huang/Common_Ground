@echo off
call "%~dp0management\windows-entry.cmd" cg-public %*
exit /b %errorlevel%
