@echo off
setlocal EnableExtensions
title Rutiva - NO CIERRES ESTA VENTANA
cd /d "%~dp0"
set "ROOT=%~dp0"
set "BIN=%ROOT%backend\target\release\rutiva-backend.exe"
if not exist "%BIN%" set "BIN=%ROOT%backend\target\debug\rutiva-backend.exe"

echo.
echo   ==========================================================
echo      Rutiva  -  Sistema de rastreo de carga (Rust)
echo   ==========================================================
echo.

REM Si el panel todavia no esta construido, construirlo una vez
if not exist "%ROOT%web\index.html" (
  echo   Construyendo el panel por primera vez...
  echo   ^(puede tardar un par de minutos^)
  echo.
  pushd "%ROOT%dashboard"
  call npm.cmd run build:web
  popd
  echo.
)

REM Si el backend Rust todavia no esta compilado, compilarlo una vez
if not exist "%BIN%" (
  echo   Compilando el servidor Rust por primera vez...
  echo.
  pushd "%ROOT%backend"
  cargo build --release
  popd
  set "BIN=%ROOT%backend\target\release\rutiva-backend.exe"
  echo.
)

REM Si ya esta corriendo, solo abre el navegador
powershell -NoProfile -Command "try{ (Invoke-RestMethod -Uri 'http://127.0.0.1:8000/health' -TimeoutSec 2) | Out-Null; exit 0 }catch{ exit 1 }"
if "%errorlevel%"=="0" goto ya_corre

echo   Iniciando el servidor Rust...
echo   El navegador se va a abrir solo cuando este listo.
echo.

REM Abre el navegador en cuanto el servidor responda
start "" /min powershell -NoProfile -Command "for($i=0;$i -lt 300;$i++){ try{ $r = Invoke-RestMethod -Uri 'http://127.0.0.1:8000/health' -TimeoutSec 1; if($r.status -eq 'ok'){ Start-Process 'http://127.0.0.1:8000/app/'; break } } catch {}; Start-Sleep -Milliseconds 200 }"

cd /d "%ROOT%backend"
set "DATABASE_URL=sqlite://./rutascan_demo.db"
if not defined REDIS_URL set "REDIS_URL=disabled"
set "SEED_DEMO_DATA=true"
set "DEMO_AUTO_REFRESH=true"
set "WEB_DIR=%ROOT%web"
set "LANDING_DIR=%ROOT%landing"
set "UPLOAD_DIR=%ROOT%uploads"
if not defined RUTASCAN_BIND set "RUTASCAN_BIND=127.0.0.1"
set "HOST=%RUTASCAN_BIND%"
set "PORT=8000"

echo   ----------------------------------------------------------
echo    PARA CERRAR Rutiva: cierra esta ventana negra.
echo   ----------------------------------------------------------
echo.

"%BIN%"

echo.
echo   El servidor se ha detenido.
pause
exit /b

:ya_corre
echo   Rutiva ya estaba abierto. Abriendo el navegador...
start "" "http://127.0.0.1:8000/app/"
timeout /t 3 >nul
exit /b
