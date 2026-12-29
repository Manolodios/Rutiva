# Rutiva · App de escritorio (Tauri v2 / Rust)

Aplicación nativa de escritorio (**Tauri v2 + Rust**) que conecta directamente
con el servidor de Rutiva en la nube para que la oficina y los conductores en
Android compartan siempre los mismos datos, licencias y mapa en vivo, sin
empaquetar un servidor local en el equipo del cliente.

## Qué hace

1. Verifica la conexión contra `<RUTIVA_SERVER_URL>/health` (por defecto
   `https://rutascan.onrender.com`).
2. Muestra la pantalla de carga oscura (`ui/index.html`) y navega automáticamente
   a `<RUTIVA_SERVER_URL>/app/` en cuanto el servidor responde. Si no hay
   conexión, muestra un botón para reintentar.
3. Evita instancias duplicadas (`tauri-plugin-single-instance`), incluye
   actualizador integrado contra GitHub Releases y abre enlaces externos en el
   navegador del sistema (`tauri-plugin-opener`).

## Variables opcionales

| Variable | Uso |
| --- | --- |
| `RUTIVA_SERVER_URL` | Sobrescribe la URL del servidor (en tiempo de compilación o ejecución). Ej.: `https://app.rutiva.com` o `http://127.0.0.1:8000` en desarrollo local. |

## Compilar

```bash
cd desktop/src-tauri
cargo test
cargo build --release
```

O con la CLI de Tauri para generar el instalador NSIS en Windows:

```bash
cd desktop
npm install
npm run build
```
