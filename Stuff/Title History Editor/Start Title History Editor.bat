@echo off
rem Lux Renata Title History Editor: starts the local server and opens it in your browser.
rem Needs Python 3 (python.org or the Microsoft Store). The first start installs numpy and Pillow if they are missing.
cd /d "%~dp0"
set PY=python
where py >nul 2>nul && set PY=py -3
%PY% -c "import numpy, PIL" 2>nul || %PY% -m pip install --user numpy pillow
start "" cmd /c "timeout /t 20 /nobreak >nul & start http://localhost:8772"
%PY% server.py 8772
pause
