@echo off
setlocal EnableExtensions
title Rutiva - Instalador
cd /d "%~dp0"

REM ------------------------------------------------------------------
REM  Abre el asistente de instalacion clasico de Windows (Rutiva-Setup.exe):
REM  Siguiente > Siguiente > Instalar > Terminar (con la casilla
REM  "Crear acceso directo en el escritorio").
REM
REM  Para el modo desarrollador (compilar desde este codigo fuente):
REM     "INSTALAR Rutiva.bat" /dev
REM ------------------------------------------------------------------

if /i "%~1"=="/dev" goto dev

set "SETUP=%~dp0Rutiva-Setup.exe"
if exist "%SETUP%" goto lanzar

set "SETUP=%TEMP%\Rutiva-Setup.exe"
echo.
echo   Descargando el instalador de Rutiva...
powershell -NoProfile -ExecutionPolicy Bypass -Command "try { [Net.ServicePointManager]::SecurityProtocol = 'Tls12'; Invoke-WebRequest -UseBasicParsing -Uri 'https://github.com/Manolodios/Rutiva/releases/latest/download/Rutiva-Setup.exe' -OutFile (Join-Path $env:TEMP 'Rutiva-Setup.exe'); exit 0 } catch { exit 1 }"
if errorlevel 1 (
  echo.
  echo   No se pudo descargar el instalador ^(sin internet?^).
  echo   Se usara el instalador desde el codigo fuente.
  echo.
  goto dev
)

:lanzar
start "" "%SETUP%"
exit /b

:dev
echo.
echo   ==========================================================
echo      Rutiva  -  Instalar / reparar desde el codigo fuente
echo   ==========================================================
echo.
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0tools\instalar_escritorio.ps1"
echo.
pause
exit /b
