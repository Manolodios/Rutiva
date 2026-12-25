import Link from "next/link";
import { ArrowRight, MessageCircle } from "lucide-react";
import { WA_URL } from "@/lib/site";

export function Hero() {
  return (
    <section id="inicio" className="relative overflow-hidden bg-wine text-ink">
      <div aria-hidden="true" className="pointer-events-none absolute inset-0">
        <div className="absolute -left-40 top-1/4 h-[36rem] w-[36rem] rounded-full bg-brand/25 blur-[140px]" />
        <div className="absolute -right-32 bottom-0 h-[30rem] w-[30rem] rounded-full bg-maroon/70 blur-[120px]" />
      </div>
      <div className="shell relative z-20 flex min-h-[calc(100svh-64px)] flex-col justify-between gap-14 py-14 md:min-h-[calc(100svh-72px)] md:gap-16 md:py-20">
        <div className="max-w-[1180px]">
          <p className="flex items-start gap-3 text-sm font-semibold uppercase tracking-[0.18em] text-ink md:text-[15px]">
            <span aria-hidden="true" className="mt-[7px] inline-block h-2.5 w-2.5 shrink-0 rounded-full bg-brand" />
            <span>Control de rutas y entregas · Venezuela</span>
          </p>

          <h1 className="mt-6 text-[clamp(4.25rem,14vw,12.5rem)] font-semibold leading-[0.86] tracking-[-0.045em] text-ink">
            La ruta{" "}
            <br />
            sigue.
          </h1>

          <div className="mt-8 grid gap-8 lg:mt-10 lg:grid-cols-12 lg:items-end">
            <div className="lg:col-span-7">
              <p className="max-w-[44ch] text-[clamp(1.125rem,1.7vw,1.375rem)] leading-snug text-ink/85">
                Rutiva registra cada carga y cada entrega de tu distribuidora, aunque el teléfono pierda la señal. Escaneo QR, mapa en vivo y reportes en Excel.
              </p>

              <div className="mt-8 flex flex-col gap-3 sm:flex-row sm:flex-wrap">
                <Link
                  href="#demo"
                  className="inline-flex h-14 items-center justify-center gap-2 rounded-full bg-brand px-7 text-base font-semibold text-white transition-colors hover:bg-[#b3141f] focus-visible:outline-ink"
                >
                  Probar la demo
                  <ArrowRight className="h-5 w-5" aria-hidden="true" />
                </Link>
                <a
                  href={WA_URL}
                  target="_blank"
                  rel="noopener noreferrer"
                  className="inline-flex h-14 items-center justify-center gap-2 rounded-full border-2 border-ink/30 px-7 text-base font-semibold text-ink transition-colors hover:border-brand hover:bg-brand hover:text-white focus-visible:outline-ink"
                >
                  <MessageCircle className="h-5 w-5" aria-hidden="true" />
                  Pedir demo por WhatsApp
                </a>
              </div>
            </div>

            <ul className="flex flex-wrap gap-x-6 gap-y-3 text-[15px] font-medium text-muted lg:col-span-5 lg:justify-end lg:pb-1">
              <li>30 días de prueba</li>
              <li>Sin permanencia</li>
              <li>Pago por WhatsApp</li>
            </ul>
          </div>
        </div>
      </div>
    </section>
  );
}
