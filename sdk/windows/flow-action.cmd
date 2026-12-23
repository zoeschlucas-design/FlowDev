@echo off
setlocal EnableExtensions DisableDelayedExpansion

set "FLOW_ACTION=%~1"
set "FLOW_TARGET=%~2"
set "FLOW_BIN=%~dp0"

if "%FLOW_ACTION%"=="" (
    echo Usage: flow-action.cmd ^<open^|run^|check^|compile^|vm-run^|vm-check^|disassemble^> ^<file^>
    exit /b 1
)

if "%FLOW_TARGET%"=="" (
    echo Flow: no target file provided.
    exit /b 1
)

if /I "%FLOW_ACTION%"=="open" goto :do_open
if /I "%FLOW_ACTION%"=="run" goto :do_run
if /I "%FLOW_ACTION%"=="check" goto :do_check
if /I "%FLOW_ACTION%"=="compile" goto :do_compile
if /I "%FLOW_ACTION%"=="vm-run" goto :do_vm_run
if /I "%FLOW_ACTION%"=="vm-check" goto :do_vm_check
if /I "%FLOW_ACTION%"=="disassemble" goto :do_disassemble

echo Flow: unknown action "%FLOW_ACTION%".
exit /b 1

:do_open
where /Q code.cmd >nul 2>&1
if not errorlevel 1 (
    start "" code.cmd "%FLOW_TARGET%"
    exit /b 0
)
if exist "%LOCALAPPDATA%\Programs\Microsoft VS Code\Code.exe" (
    start "" "%LOCALAPPDATA%\Programs\Microsoft VS Code\Code.exe" "%FLOW_TARGET%"
    exit /b 0
)
if exist "%ProgramFiles%\Microsoft VS Code\Code.exe" (
    start "" "%ProgramFiles%\Microsoft VS Code\Code.exe" "%FLOW_TARGET%"
    exit /b 0
)
start "" "%SystemRoot%\System32\notepad.exe" "%FLOW_TARGET%"
exit /b 0

:do_run
echo ^> flow run "%FLOW_TARGET%"
echo.
"%FLOW_BIN%flow.exe" run "%FLOW_TARGET%"
set "FLOW_EXIT=%ERRORLEVEL%"
goto :finish

:do_check
echo ^> flow check "%FLOW_TARGET%"
echo.
"%FLOW_BIN%flow.exe" check "%FLOW_TARGET%"
set "FLOW_EXIT=%ERRORLEVEL%"
goto :finish

:do_compile
echo ^> flow build "%FLOW_TARGET%"
echo.
"%FLOW_BIN%flow.exe" build "%FLOW_TARGET%"
set "FLOW_EXIT=%ERRORLEVEL%"
goto :finish

:do_vm_run
echo ^> flowvm "%FLOW_TARGET%"
echo.
"%FLOW_BIN%flowvm.exe" "%FLOW_TARGET%"
set "FLOW_EXIT=%ERRORLEVEL%"
goto :finish

:do_vm_check
echo ^> flowvm check "%FLOW_TARGET%"
echo.
"%FLOW_BIN%flowvm.exe" check "%FLOW_TARGET%"
set "FLOW_EXIT=%ERRORLEVEL%"
goto :finish

:do_disassemble
echo ^> flow disassemble "%FLOW_TARGET%"
echo.
"%FLOW_BIN%flow.exe" disassemble "%FLOW_TARGET%"
set "FLOW_EXIT=%ERRORLEVEL%"
goto :finish

:finish
echo.
echo [Flow exited with code %FLOW_EXIT%]
if not defined FLOW_NO_PAUSE pause
exit /b %FLOW_EXIT%
