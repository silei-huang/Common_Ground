@echo off
call "%~dp0management\windows-entry.cmd" play %*
exit /b %errorlevel%
