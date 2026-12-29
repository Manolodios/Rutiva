"use client";

import { ArrowUpRight, Check, FlaskConical, Lock, Monitor, Smartphone } from "lucide-react";
import { APK_URLS, APP_URL, DEMO_CREDENTIALS, DEMO_URL, DESKTOP_URL, WA_URL } from "@/lib/site";

export function DemoSection() {
  return (
    <section id="demo" aria-labelledby="demo-title" className="bg-sea py-20 text-ink md:py-28">
      <div className="shell relative z-20 grid gap-10 lg:grid-cols-12 lg:items-start lg:gap-12">
        <div className="lg:col-span-6">
          <p className="text-sm font-semibold uppercase tracking-[0.18em] text-ember">
            05 · Demo
          </p>
          <h2
            id="demo-title"
            className="mt-4 max-w-[12ch] text-[clamp(2.75rem,5.8vw,5.25rem)] font-semibold leading-[0.94] tracking-[-0.03em] text-ink"
          >
            La demo está abierta.
          </h2>
          <p className="mt-6 max-w-[44ch] text-lg leading-relaxed text-ink/85 md:text-xl">
            Recorre el panel completo sin crear cuenta ni escribir claves. Corre directamente en tu navegador con datos ficticios de una distribuidora en Cabimas, totalmente aislada del sistema real.
          </p>

          <ul className="mt-8 space-y-3 text-ink">
            <li className="flex items-start gap-3">
              <Check className="mt-1 h-5 w-5 shrink-0" aria-hidden="true" />
              <span>Entra con un solo clic y explora Panel, Mapa en vivo, Rutas, Camiones y Seguridad.</span>
            </li>
            <li className="flex items-start gap-3">
              <Check className="mt-1 h-5 w-5 shrink-0" aria-hidden="true" />
              <span>No está conectada a ningún servidor real ni guarda cambios: imposible usarla como cuenta oficial.</span>
            </li>
            <li className="flex items-start gap-3">
              <Check className="mt-1 h-5 w-5 shrink-0" aria-hidden="true" />
              <span>Cuando quieras probar con tus camiones reales, te activamos tu empresa con 30 días gratis.</span>
            </li>
          </ul>

          <div className="mt-8 flex flex-wrap items-center gap-3">
            <a
              href={DEMO_URL}
              target="_blank"
              rel="noopener noreferrer"
              className="inline-flex h-14 items-center justify-center gap-2 rounded-full bg-brand px-7 text-base font-semibold text-white transition-colors hover:bg-[#b3141f] focus-visible:outline-ink"
            >
              Abrir demo interactiva
              <ArrowUpRight className="h-5 w-5" aria-hidden="true" />
            </a>
            <a
              href={DESKTOP_URL}
              download
              className="inline-flex h-14 items-center justify-center gap-2 rounded-full border-2 border-ink/30 px-6 text-base font-semibold text-ink transition-colors hover:border-brand hover:bg-brand hover:text-white focus-visible:outline-ink"
            >
              <Monitor className="h-5 w-5" aria-hidden="true" />
              Windows (.exe)
            </a>
            <a
              href={APK_URLS.modern}
              download
              className="inline-flex h-14 items-center justify-center gap-2 rounded-full border-2 border-ink/30 px-6 text-base font-semibold text-ink transition-colors hover:border-brand hover:bg-brand hover:text-white focus-visible:outline-ink"
            >
              <Smartphone className="h-5 w-5" aria-hidden="true" />
              APK Android
            </a>
          </div>
        </div>

        <div className="lg:col-span-6">
          <div className="rounded-[24px] bg-paper p-6 text-ink md:p-8">
            <div className="flex items-start justify-between gap-4">
              <div>
                <p className="text-xs font-semibold uppercase tracking-[0.14em] text-muted">
                  Entorno simulado
                </p>
                <p className="mt-1 text-xl font-semibold leading-snug">
                  {DEMO_CREDENTIALS.company}
                </p>
                <p className="text-[15px] text-muted">
                  Empresa ficticia · {DEMO_CREDENTIALS.city}
                </p>
              </div>
              <span className="hidden shrink-0 items-center gap-1.5 rounded-full bg-brand px-3 py-1.5 text-xs font-semibold text-white sm:inline-flex">
                <FlaskConical className="h-3.5 w-3.5" aria-hidden="true" />
                Solo demo
              </span>
            </div>

            <div className="mt-6 space-y-3">
              <div className="rounded-2xl border border-ink/10 bg-bone px-4 py-3.5">
                <p className="text-xs font-semibold uppercase tracking-[0.12em] text-muted">
                  Acceso inmediato
                </p>
                <p className="mt-1 text-[15px] leading-relaxed text-ink">
                  No necesitas usuario ni PIN. Pulsa <strong>«Abrir demo interactiva»</strong> y navega por todas las pantallas al instante.
                </p>
              </div>

              <div className="rounded-2xl border border-ink/10 bg-bone px-4 py-3.5">
                <p className="text-xs font-semibold uppercase tracking-[0.12em] text-muted">
                  Desconectada del servidor real
                </p>
                <p className="mt-1 text-[15px] leading-relaxed text-ink">
                  Todos los camiones, rutas, alertas y dispositivos son simulados en tu navegador. Las ediciones y exportaciones reales requieren una licencia activa.
                </p>
              </div>
            </div>

            <div className="mt-6 flex flex-wrap items-center justify-between gap-3 border-t border-ink/10 pt-5">
              <div>
                <p className="flex items-center gap-1.5 text-xs font-semibold uppercase tracking-[0.14em] text-muted">
                  <Lock className="h-3.5 w-3.5" aria-hidden="true" />
                  ¿Ya eres cliente?
                </p>
                <p className="mt-1 text-sm text-muted">
                  Entra al sistema oficial con tu cédula y PIN.
                </p>
              </div>
              <div className="flex flex-wrap gap-2">
                <a
                  href={APP_URL}
                  className="inline-flex h-11 items-center justify-center gap-1.5 rounded-full border-2 border-ink/25 px-4 text-sm font-semibold text-ink transition-colors hover:border-brand hover:bg-brand hover:text-white"
                >
                  Entrar al panel
                  <ArrowUpRight className="h-4 w-4" aria-hidden="true" />
                </a>
                <a
                  href={WA_URL}
                  target="_blank"
                  rel="noopener noreferrer"
                  className="inline-flex h-11 items-center justify-center rounded-full bg-ink px-4 text-sm font-semibold text-paper transition-colors hover:bg-brand hover:text-white"
                >
                  Pedir 30 días gratis
                </a>
              </div>
            </div>
          </div>
        </div>
      </div>
    </section>
  );
}
