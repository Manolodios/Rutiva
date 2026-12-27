# Rutiva · App de escritorio (Tauri v2 / Rust)

Aplicación nativa de escritorio (migrada de Electron a **Tauri v2 + Rust**) que
abre el panel de Rutiva en una ventana propia, arranca automáticamente el
backend en Rust (`rutiva-backend`) y lo detiene limpiamente al cerrar.

## Qué hace

1. Comprueba si el backend ya responde en `http://127.0.0.1:8000/health`.
   Si no responde, lanza el binario compilado `rutiva-backend` (`rutiva-backend.exe`
   en Windows) apuntando a la base SQLite local y a `<proyecto>/web`.
2. Muestra la pantalla de carga oscura (`ui/index.html`) y navega automáticamente
   a `http://127.0.0.1:8000/app/` en cuanto `/health` responde `200 OK`.
3. Evita instancias duplicadas (`tauri-plugin-single-instance`) y abre enlaces
   externos (OpenStreetMap, documentación, WhatsApp) en el navegador del sistema
   (`tauri-plugin-opener`).

## Rutas y variables

| Qué | Ruta / Variable |
| --- | --- |
| Proyecto | Detectado automáticamente (`RUTASCAN_PROJECT`, `%LOCALAPPDATA%\RutaScan\project.txt`, o carpetas superiores) |
| Binario backend | `RUTIVA_BACKEND_BIN`, junto al ejecutable, o `backend/target/release/rutiva-backend(.exe)` |
| Panel servido | `<proyecto>/web` (`WEB_DIR`) — generado desde `dashboard/`: `npm run build:web` |
| Interfaz de red | `127.0.0.1` por defecto (`RUTASCAN_BIND=0.0.0.0` para el celular en WiFi) |

## Compilar

```bash
# 1) Compilar el backend en Rust
cd backend
cargo build --release

# 2) Compilar la app de escritorio (Tauri v2)
cd ../desktop/src-tauri
cargo build --release
```

O con la CLI de Tauri para generar instaladores (NSIS / MSI / AppImage / deb):

```bash
cd desktop
npm install
npm run build
```

## Instalar en Windows

Ejecute `INSTALAR Rutiva.bat` o:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File tools\instalar_escritorio.ps1 -Recompilar
```
