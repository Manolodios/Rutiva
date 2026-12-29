# Rutiva

<div align="center">

**Control de carga y entregas para distribuidoras que siguen operando, incluso sin señal.**

[![CI](https://github.com/Manolodios/Rutiva/actions/workflows/ci.yml/badge.svg)](https://github.com/Manolodios/Rutiva/actions/workflows/ci.yml)
[![Windows](https://img.shields.io/badge/Windows-Rutiva--Setup.exe-0078D4?logo=windows&logoColor=white)](https://github.com/Manolodios/Rutiva/releases/latest/download/Rutiva-Setup.exe)
[![Licencia](https://img.shields.io/badge/licencia-AGPL--3.0-blue.svg)](LICENSE)
[![Demo](https://img.shields.io/badge/demo-en%20línea-brightgreen.svg)](https://rutascan.onrender.com/app/)
[![Android](https://img.shields.io/badge/android-7%2B-3DDC84.svg?logo=android&logoColor=white)](mobile/README.md)

**[Descargar para Windows (.exe)](https://github.com/Manolodios/Rutiva/releases/latest/download/Rutiva-Setup.exe)** ·
**[Abrir demo](https://rutascan.onrender.com/app/)** ·
**[Sitio comercial](https://rutascan.onrender.com)** ·
**[Guía de demostración](docs/GUION-DEMO.md)** ·
**[Descargar APK](https://github.com/Manolodios/Rutiva/releases/latest/download/Rutiva-Celular.apk)**

<img src="docs/capturas/01-panel.png" alt="Panel operativo de Rutiva" width="920">

</div>

---

## ¿Qué hace Rutiva?

Rutiva conecta la oficina con el transporte y la entrega:

- Planifica rutas y genera manifiestos.
- Escanea carga y entregas con QR.
- Registra firma y fotografía como prueba de entrega.
- Localiza la flota en un mapa en tiempo real.
- Opera sin internet y sincroniza al recuperar la señal.
- Detecta GPS falso, escaneos duplicados y movimientos fuera del manifiesto.
- Exporta resultados en Excel y PDF.

<div align="center">
  <img src="docs/capturas/02-mapa-en-vivo.png" alt="Mapa en vivo" width="448">
  <img src="docs/capturas/05-reportes.png" alt="Reportes" width="448">
</div>

## Capturas del producto

| Inicio de sesión | Panel de operación |
| :---: | :---: |
| <img src="docs/capturas/00-inicio-de-sesion.png" alt="Inicio de sesión" width="448"> | <img src="docs/capturas/01-panel.png" alt="Panel de operación" width="448"> |

| Mapa en vivo | Rutas |
| :---: | :---: |
| <img src="docs/capturas/02-mapa-en-vivo.png" alt="Mapa en vivo" width="448"> | <img src="docs/capturas/03-rutas.png" alt="Gestión de rutas" width="448"> |

| Flota | Reportes |
| :---: | :---: |
| <img src="docs/capturas/04-camiones.png" alt="Control de camiones" width="448"> | <img src="docs/capturas/05-reportes.png" alt="Reportes" width="448"> |

| Seguridad antifraude | Licencias y dispositivos |
| :---: | :---: |
| <img src="docs/capturas/06-seguridad.png" alt="Seguridad" width="448"> | <img src="docs/capturas/07-licencia.png" alt="Licencias" width="448"> |

## Demo en línea

La demostración está publicada las 24 horas y no depende de un equipo local.

| Recurso | Acceso |
| :--- | :--- |
| Instalador para Windows (`.exe`) | https://github.com/Manolodios/Rutiva/releases/latest/download/Rutiva-Setup.exe |
| Sitio comercial | https://rutascan.onrender.com |
| Panel web | https://rutascan.onrender.com/app/ |
| APK universal para Android | https://github.com/Manolodios/Rutiva/releases/latest/download/Rutiva-Celular.apk |
| APK para Android de 32 bits | https://github.com/Manolodios/Rutiva/releases/latest/download/Rutiva-Celular-32bits.apk |

> Render puede suspender el servicio gratuito durante periodos sin actividad.
> Si no responde, espera 30–60 segundos para que vuelva a iniciar.

### Credenciales de demostración

| Rol | Cédula | PIN |
| :--- | :--- | :--- |
| Administrador | `13598742` | `1234` |
| Bodega | `15874230` | `2345` |
| Conductor | `20148379` | `3456` |
| Conductor | `18376452` | `4567` |
| Conductor | `14209876` | `5678` |

Licencia demo: `RUTA-4F7Q-2MX9-BN38`.

La demo pública es de solo lectura. Sus datos se refrescan automáticamente y no
afectan las cuentas reales.

## Arquitectura

```text
                         ┌─────────────────────┐
                         │  React / Dashboard  │
                         └──────────┬──────────┘
                                    │ HTTPS / JSON
┌──────────────┐            ┌────────▼────────┐
│ Flutter móvil│◄──────────►│ Rust / Axum API │
└──────────────┘   offline  └────────┬────────┘
                                    │
                         ┌──────────▼──────────┐
                         │ PostgreSQL / SQLite │
                         └─────────────────────┘
```

Consulta [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) para el modelo de datos,
la seguridad y el flujo interno.

## Capacidades principales

- **Licencias:** vigencia por empresa, límite de camiones y UUID por dispositivo.
- **Offline:** cola SQLite, `scan_uuid` para idempotencia y grace token firmado.
- **Evidencia:** firma y fotografía adjuntas a cada entrega.
- **Anti-fraude:** ubicación simulada, reloj alterado, velocidad imposible y
  escaneos fuera del manifiesto.
- **Multiempresa:** todas las consultas separadas por `company_id`.
- **Reportes:** exportación Excel y PDF por fechas y ruta.

## Estructura del repositorio

```text
backend/       API en Rust, licencias, servicios, base de datos y tests
dashboard/     Panel web React
mobile/        Aplicación Flutter para Android
desktop/       Aplicación Tauri para Windows
landing/       Sitio comercial estático
docs/          Arquitectura, API, despliegue y capturas
tools/         Instalación, publicación y generación de documentos
web/           Build del panel servido por el backend
```

## Desarrollo y pruebas

```bash
# Backend
cd backend
cargo clippy --all-targets -- -D warnings
cargo test --all-targets

# Panel
cd dashboard
npm run lint
npm run build

# Escritorio
cd desktop/src-tauri
cargo clippy --all-targets -- -D warnings
cargo test
```

## Documentación

- [API y códigos de error](docs/API.md)
- [Arquitectura](docs/ARCHITECTURE.md)
- [Despliegue en la nube](docs/DESPLIEGUE-NUBE.md)
- [Guía de usuario](docs/GUIA-USUARIO-Rutiva.md)
- [Firma del APK](docs/FIRMA-APK.md)
- [Guion de demostración](docs/GUION-DEMO.md)
- [Ficha comercial](docs/FICHA-COMERCIAL-Rutiva.pdf)
- [Contribuir](CONTRIBUTING.md)
- [Seguridad](SECURITY.md)

## Licencia

Rutiva se distribuye bajo [AGPL-3.0](LICENSE).

Puedes usarla, estudiarla y modificarla. Si publicas una versión modificada como
servicio accesible por red, debes ofrecer el código fuente de los cambios.
