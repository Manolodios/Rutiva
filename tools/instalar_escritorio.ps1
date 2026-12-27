<#
  Rutiva - instalador / reparador de la app de escritorio en Windows.

  Deja la app en %LOCALAPPDATA%\Programs\RutaScan, crea los accesos directos
  (Escritorio y menu Inicio) con el icono del camion y registra la entrada de
  desinstalacion en Configuracion > Aplicaciones.

  Uso:
    powershell -NoProfile -ExecutionPolicy Bypass -File tools\instalar_escritorio.ps1
    ... -Recompilar   (vuelve a compilar el backend y la app de escritorio en Rust/Tauri v2)

  Es idempotente: se puede ejecutar las veces que haga falta para reparar.
#>
param(
  [string]$Project = (Split-Path -Parent $PSScriptRoot),
  [string]$InstallDir = "$env:LOCALAPPDATA\Programs\RutaScan",
  [switch]$Recompilar
)

$ErrorActionPreference = 'Stop'

function Ok($m) { Write-Host "  [ok] $m" -ForegroundColor Green }
function Info($m) { Write-Host "  $m" -ForegroundColor Gray }
function Step($m) { Write-Host ""; Write-Host "  > $m" -ForegroundColor Cyan }

Write-Host ""
Write-Host "  ============================================================" -ForegroundColor Cyan
Write-Host "     Rutiva  -  instalador de la app de escritorio" -ForegroundColor Cyan
Write-Host "  ============================================================" -ForegroundColor Cyan

$exe = Join-Path $InstallDir 'rutiva-desktop.exe'
$backendExe = Join-Path $InstallDir 'rutiva-backend.exe'
$icon = Join-Path $Project 'desktop\build\icon.ico'
$builtDesktop = Join-Path $Project 'desktop\src-tauri\target\release\rutiva-desktop.exe'
$builtBackend = Join-Path $Project 'backend\target\release\rutiva-backend.exe'

# --- 1. app empaquetada (Rust / Tauri v2) ---------------------------------
Step "Aplicacion instalada"
if ($Recompilar -or -not (Test-Path $exe) -or -not (Test-Path $backendExe)) {
  Info "Compilando el backend y la app de escritorio en Rust..."
  Push-Location (Join-Path $Project 'backend')
  try { & cargo build --release } finally { Pop-Location }
  Push-Location (Join-Path $Project 'desktop\src-tauri')
  try { & cargo build --release } finally { Pop-Location }

  if (-not (Test-Path $builtDesktop)) {
    throw "No se pudo compilar la app de escritorio: falta $builtDesktop"
  }
  if (-not (Test-Path $builtBackend)) {
    throw "No se pudo compilar el backend Rust: falta $builtBackend"
  }
  Get-Process rutiva-desktop,rutiva-backend -ErrorAction SilentlyContinue | Stop-Process -Force
  Start-Sleep -Seconds 1
  New-Item -ItemType Directory -Force -Path $InstallDir | Out-Null
  Copy-Item $builtDesktop $exe -Force
  Copy-Item $builtBackend $backendExe -Force
  Ok "binarios Rust copiados a $InstallDir"
} else {
  Ok "aplicacion ya instalada en $InstallDir"
}

# --- 2. icono ------------------------------------------------------------
Step "Icono"
if (Test-Path $icon) {
  Copy-Item $icon (Join-Path $InstallDir 'RutaScan.ico') -Force
  Ok "icono del camion copiado junto a la aplicacion"
} else {
  Info "AVISO: no se encontro $icon"
}

# --- 3. configuracion (la app tiene que encontrar el proyecto) -----------
Step "Ubicacion del proyecto"
$cfgDir = Join-Path $env:LOCALAPPDATA 'RutaScan'
New-Item -ItemType Directory -Force -Path $cfgDir | Out-Null
Set-Content -Path (Join-Path $cfgDir 'project.txt') -Value $Project -Encoding UTF8
Ok "guardada la carpeta del proyecto en $cfgDir\project.txt"

# --- 4. accesos directos -------------------------------------------------
Step "Accesos directos"
$shell = New-Object -ComObject WScript.Shell
# Quita los accesos directos con el nombre anterior, si existen.
foreach ($old in @(
    (Join-Path ([Environment]::GetFolderPath('Desktop')) 'RutaScan.lnk'),
    (Join-Path ([Environment]::GetFolderPath('Programs')) 'RutaScan.lnk')
  )) {
  if (Test-Path $old) { Remove-Item $old -Force -ErrorAction SilentlyContinue }
}
$shortcuts = @(
  (Join-Path ([Environment]::GetFolderPath('Desktop')) 'Rutiva.lnk'),
  (Join-Path ([Environment]::GetFolderPath('Programs')) 'Rutiva.lnk')
)
foreach ($lnk in $shortcuts) {
  $s = $shell.CreateShortcut($lnk)
  $s.TargetPath = $exe
  $s.WorkingDirectory = $InstallDir
  $s.IconLocation = "$InstallDir\RutaScan.ico,0"
  $s.Description = 'Rutiva - panel de rastreo de carga'
  $s.Save()
  Ok $lnk
}

# --- 5. desinstalacion desde Windows -------------------------------------
Step "Desinstalacion (Configuracion > Aplicaciones)"
$uninstaller = Join-Path $Project 'tools\desinstalar_escritorio.ps1'
# Quita la entrada con el nombre anterior, si existe.
$oldKey = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\RutaScan'
if (Test-Path $oldKey) { Remove-Item $oldKey -Recurse -Force -ErrorAction SilentlyContinue }
$key = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Rutiva'
New-Item -Path $key -Force | Out-Null
$sizeKb = [int](((Get-ChildItem $InstallDir -Recurse -File -ErrorAction SilentlyContinue |
  Measure-Object Length -Sum).Sum) / 1KB)
Set-ItemProperty -Path $key -Name 'DisplayName'     -Value 'Rutiva'
Set-ItemProperty -Path $key -Name 'DisplayVersion'  -Value '1.0.2'
Set-ItemProperty -Path $key -Name 'Publisher'       -Value 'Rutiva'
Set-ItemProperty -Path $key -Name 'DisplayIcon'     -Value "$InstallDir\rutiva-desktop.exe,0"
Set-ItemProperty -Path $key -Name 'InstallLocation' -Value $InstallDir
Set-ItemProperty -Path $key -Name 'UninstallString' -Value "powershell.exe -NoProfile -ExecutionPolicy Bypass -File `"$uninstaller`""
Set-ItemProperty -Path $key -Name 'EstimatedSize'   -Value $sizeKb -Type DWord
Set-ItemProperty -Path $key -Name 'InstallDate'     -Value (Get-Date -Format 'yyyyMMdd')
Set-ItemProperty -Path $key -Name 'URLInfoAbout'    -Value 'https://rutascan.onrender.com'
Set-ItemProperty -Path $key -Name 'NoModify'        -Value 1 -Type DWord
Set-ItemProperty -Path $key -Name 'NoRepair'        -Value 1 -Type DWord
Ok "aparece en Configuracion > Aplicaciones (con tamano y desinstalador)"

Write-Host ""
Write-Host "  LISTO: en el Escritorio esta el acceso directo 'Rutiva' (icono de camion)." -ForegroundColor Green
Write-Host ""
