export const SITE_URL = "https://rutascan.onrender.com";
export const APP_URL = "/app/";
export const DEMO_URL = "/app/?demo=1";
export const REGISTER_URL = "/app/#/registro";

export const WA_URL =
  "https://wa.me/584121640277?text=Hola%2C%20quiero%20informaci%C3%B3n%20sobre%20Rutiva%20para%20mi%20flota";
export const WA_PHONE_DISPLAY = "+58 412 164 0277";
export const WA_PHONE_TEL = "+584121640277";

export const DEMO_CREDENTIALS = {
  company: "Distribuidora Costa Oriental, C.A.",
  city: "Cabimas, Zulia",
  adminCedula: "13598742",
  adminPin: "1234",
  driverCedula: "20148379",
  driverPin: "3456",
};

export const DESKTOP_URL =
  "https://github.com/Manolodios/Rutiva/releases/latest/download/Rutiva-Setup.exe";

export const APK_URLS = {
  modern:
    "https://github.com/Manolodios/Rutiva/releases/latest/download/Rutiva-Celular.apk",
  legacy:
    "https://github.com/Manolodios/Rutiva/releases/latest/download/Rutiva-Celular-32bits.apk",
};

export const PRICING = {
  perTruck: 15,
  minimum: 30,
  volumeFrom: 10,
  volumePrice: 12,
};

export function monthlyPrice(trucks: number): number {
  const n = Math.max(1, Math.floor(trucks));
  if (n >= PRICING.volumeFrom) return n * PRICING.volumePrice;
  return Math.max(PRICING.minimum, n * PRICING.perTruck);
}
