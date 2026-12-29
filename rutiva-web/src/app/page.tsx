import { SiteHeader } from "@/components/site-header";
import { Hero } from "@/components/hero";
import { Showcase } from "@/components/showcase";
import { HowItWorks } from "@/components/how-it-works";
import { Features } from "@/components/features";
import { Pricing } from "@/components/pricing";
import { DemoSection } from "@/components/demo-section";
import { FAQ } from "@/components/faq";
import { CtaBand } from "@/components/cta-band";
import { Footer } from "@/components/footer";
import MagnetLines from "@/components/magnet-lines";
import { faqs } from "@/lib/faq";
import { APK_URLS, DESKTOP_URL, PRICING, SITE_URL } from "@/lib/site";

const softwareJsonLd = {
  "@context": "https://schema.org",
  "@type": "SoftwareApplication",
  name: "Rutiva",
  applicationCategory: "BusinessApplication",
  operatingSystem: "Web, Windows 10+, Android 7+",
  url: SITE_URL,
  description:
    "Control de rutas y entregas para distribuidoras en Venezuela. Escaneo QR sin señal, mapa en vivo, prueba de cada entrega y reportes en Excel o PDF.",
  inLanguage: "es-VE",
  offers: {
    "@type": "Offer",
    price: `${PRICING.perTruck}.00`,
    priceCurrency: "USD",
    description:
      "Por camión al mes. Mínimo $30/mes. Desde 10 camiones, $12 por camión. 30 días de prueba, sin permanencia.",
    url: `${SITE_URL}/#precios`,
  },
  featureList: [
    "Escaneo QR sin señal con sincronización automática",
    "Mapa en vivo de la flota",
    "Prueba de entrega con producto, cantidad, hora, ubicación y firma",
    "Alertas por GPS simulado, escaneos duplicados, reloj alterado y productos fuera del manifiesto",
    "Reportes en Excel y PDF por rango de fechas y ruta",
    "App Windows para oficina y App Android para conductores",
  ],
  downloadUrl: [DESKTOP_URL, APK_URLS.modern, APK_URLS.legacy],
  publisher: {
    "@type": "Organization",
    name: "Rutiva",
    url: SITE_URL,
  },
  areaServed: {
    "@type": "Country",
    name: "Venezuela",
  },
};

const faqJsonLd = {
  "@context": "https://schema.org",
  "@type": "FAQPage",
  mainEntity: faqs.map((item) => ({
    "@type": "Question",
    name: item.q,
    acceptedAnswer: {
      "@type": "Answer",
      text: item.a,
    },
  })),
};

function JsonLd({ data }: { data: unknown }) {
  return (
    <script
      type="application/ld+json"
      dangerouslySetInnerHTML={{
        __html: JSON.stringify(data).replace(/</g, "\\u003c"),
      }}
    />
  );
}

export default function Home() {
  return (
    <>
      <JsonLd data={softwareJsonLd} />
      <JsonLd data={faqJsonLd} />
      <SiteHeader />
      <main className="relative flex-1">
        {/* Fixed red arrows behind all foreground content and above chapter
            backgrounds, so they follow the pointer across the whole page. */}
        <div
          aria-hidden="true"
          className="pointer-events-none fixed inset-0 z-10 overflow-hidden"
        >
          <MagnetLines
            lineColor="#dc1928"
            spacing={56}
            lineWidth={2.2}
            lineHeight={18}
            radius={240}
            fade={0.35}
            stretch={0.25}
            bounce={0.55}
            style={{ height: "100vh", width: "100vw" }}
          />
        </div>
        <Hero />
        <Showcase />
        <HowItWorks />
        <Features />
        <Pricing />
        <DemoSection />
        <FAQ />
        <CtaBand />
      </main>
      <Footer />
    </>
  );
}
