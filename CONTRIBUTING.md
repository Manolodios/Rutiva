# Cómo contribuir a Rutiva

¡Gracias por el interés! Rutiva es un SaaS de rastreo de carga con enfoque
*offline-first* para empresas de distribución. Estas son las reglas de la casa.

## Antes de abrir un issue

- Busca en los issues existentes: puede estar ya reportado.
- Para **fallos de seguridad** no abras un issue público: mira [`SECURITY.md`](SECURITY.md).
- Indica qué parte (backend, panel, app móvil, app de escritorio), la versión y los
  pasos para reproducir el problema. Si puedes, adjunta el registro de errores.

## Preparar el entorno

Requisitos: **Rust (stable)**, **Node.js 22+**, y opcionalmente **Flutter 3.24+**
(solo para la app móvil) y **Docker** (PostgreSQL + Redis).

```bash
# 1) Backend (Rust / Axum)
cd backend
cargo run                          # http://127.0.0.1:8000

# 2) Panel web (React / Vite)
cd dashboard
npm install
npm run dev                        # http://localhost:5173

# 3) App de escritorio (Tauri v2: abre el panel con el backend embebido)
cd desktop
npm install
npx tauri dev
```

Sin configurar nada, el backend usa **SQLite** y siembra una empresa de
demostración (`Distribuidora Costa Oriental, C.A.`); las credenciales salen en la
consola al arrancar y también en el botón *"Ver credenciales de demostración"*
del login. Copia [`.env.example`](.env.example) a `.env` para usar PostgreSQL o
Redis.

## Pruebas

```bash
cd backend && cargo clippy --all-targets -- -D warnings && cargo test --all-targets
cd dashboard && npm run lint && npm test && npm run build
cd desktop/src-tauri && cargo test
```

Toda contribución debe: **pasar las pruebas**, **no romper el aislamiento
multi-tenant** (filtra siempre por `company_id`) y **no añadir secretos** al
repositorio.

## Estilo

- Rust: `cargo fmt` y `cargo clippy --all-targets -- -D warnings`.
- TypeScript/React: sigue lo que ya hay en `dashboard/src` (funciones, no clases) y pasa `npm run lint`.
- Dart: `mobile/` usa el estilo estándar de `dart format`.
- Mensajes de commit en imperativo y cortos (`Añade reporte de rechazos`).

## Ramas y *pull requests*

1. Crea una rama desde `main`: `git checkout -b mi-cambio`.
2. Haz commits pequeños y con sentido.
3. Abre el *pull request* contando **qué** cambia y **por qué**, y cómo lo probaste.
4. Si toca la base de datos, explica la migración; si toca seguridad
   (licencias, PIN, GPS, anti-piratería), dilo explícitamente.

## Licencia de tus aportes

Al enviar un *pull request* aceptas que tu código se publique bajo la
**AGPL-3.0** ([`LICENSE`](LICENSE)), la misma licencia del proyecto.
