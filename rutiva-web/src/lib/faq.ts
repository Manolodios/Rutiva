export type FaqItem = {
  q: string;
  a: string;
};

export const faqs: FaqItem[] = [
  {
    q: "¿Funciona sin señal?",
    a: "Sí. La app del conductor guarda cada escaneo en el teléfono aunque no haya internet y lo sube sola cuando vuelve la señal. El panel muestra lo que ya llegó y lo que sigue pendiente de sincronizar.",
  },
  {
    q: "¿Necesito internet en la oficina?",
    a: "El panel web sí necesita conexión para ver rutas, mapa y reportes. En la calle, los conductores pueden escanear y registrar entregas sin señal.",
  },
  {
    q: "¿Qué registra cada entrega?",
    a: "Producto, cantidad, hora, ubicación y firma. Además, la app marca alertas por GPS simulado, escaneos duplicados, reloj alterado o productos fuera del manifiesto.",
  },
  {
    q: "¿Qué pasa si un cliente rechaza la mercancía?",
    a: "El conductor registra el rechazo con su motivo. El panel lo cuenta aparte de las entregas cumplidas y deja ver las devoluciones pendientes del día.",
  },
  {
    q: "¿Cuánto cuesta y cómo se paga?",
    a: "Desde $15 por camión al mes, con un mínimo de $30/mes. Desde 10 camiones, $12 por camión. Tienes 30 días de prueba gratis sin permanencia y aceptamos Pago Móvil, transferencia o Binance directamente desde la planilla de registro.",
  },
  {
    q: "¿Puedo exportar mis reportes?",
    a: "Sí. Desde Reportes descargas el historial por rango de fechas y por ruta en Excel (.xlsx) o en PDF. El Excel incluye entregas detalladas, cumplimiento por ruta e información general.",
  },
  {
    q: "¿En qué teléfonos funciona?",
    a: "La app del conductor corre en Android 7 o superior. Hay una versión de 64 bits y otra de 32 bits para equipos más antiguos. El panel web se usa desde cualquier navegador actual.",
  },
  {
    q: "¿Cómo empiezo?",
    a: "Llena la planilla de registro en línea para pedir tus 30 días gratis. En cuanto validamos tus datos activamos tu empresa con tu clave de licencia, y puedes cargar tus productos, camiones y rutas el mismo día.",
  },
];
