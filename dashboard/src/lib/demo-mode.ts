/**
 * Standalone, 100% client-side demonstration mode for Rutiva.
 *
 * Activated via `/app/?demo=1` (persisted only in tab-scoped sessionStorage).
 * Never makes any network requests to the backend or database, never touches
 * real customer sessions in localStorage, and blocks all write/export actions
 * so the demo can never be used as an official operational account.
 */

import {
	ApiError,
	type DashboardSummary,
	type LicenseInfo,
	type LiveMap,
	type ProductOut,
	type RouteFullOut,
	type RouteOut,
	type SecurityEventOut,
	type Session,
	type TruckOut,
	type UserBrief,
	type UserOut,
} from "@/lib/api";

const DEMO_FLAG_KEY = "rutiva.demo.mode.v1";

export const DEMO_WHATSAPP_URL =
	"https://wa.me/584121640277?text=Hola%2C%20prob%C3%A9%20la%20demo%20de%20Rutiva%20y%20quiero%20activar%20los%2030%20d%C3%ADas%20de%20prueba%20para%20mi%20distribuidora";

/** Returns true when this browser tab is running in standalone demo mode. */
export function isDemoMode(): boolean {
	if (typeof window === "undefined") return false;
	try {
		const params = new URLSearchParams(window.location.search);
		if (params.get("demo") === "1" || params.get("demo") === "true") {
			sessionStorage.setItem(DEMO_FLAG_KEY, "1");
			return true;
		}
		return sessionStorage.getItem(DEMO_FLAG_KEY) === "1";
	} catch {
		return false;
	}
}

/** Exits standalone demo mode and navigates to the target hash (default login). */
export function exitDemoMode(targetHash = "#/"): void {
	if (typeof window === "undefined") return;
	try {
		sessionStorage.removeItem(DEMO_FLAG_KEY);
		const url = new URL(window.location.href);
		if (url.searchParams.has("demo")) {
			url.searchParams.delete("demo");
			window.history.replaceState({}, "", url.pathname + url.search + targetHash);
			window.dispatchEvent(new HashChangeEvent("hashchange"));
		} else {
			window.location.hash = targetHash;
		}
	} catch {
		/* ignore */
	}
	window.dispatchEvent(new CustomEvent("rutascan:session-lost"));
}

function isoDate(offsetDays = 0): string {
	const d = new Date();
	d.setDate(d.getDate() + offsetDays);
	const y = d.getFullYear();
	const m = String(d.getMonth() + 1).padStart(2, "0");
	const day = String(d.getDate()).padStart(2, "0");
	return `${y}-${m}-${day}`;
}

function isoMinutesAgo(minutes: number): string {
	return new Date(Date.now() - minutes * 60_000).toISOString();
}

export function getDemoSession(): Session {
	return {
		access_token: "demo-local-only-token",
		refresh_token: "",
		token_type: "bearer",
		user: {
			id: "demo-u-admin",
			user_cedula: "00000000",
			full_name: "Carlos Mendoza (Demo)",
			role: "ADMIN",
			is_active: true,
		},
		company: {
			id: "demo-company-001",
			name: "Distribuidora Costa Oriental, C.A. (DEMO)",
			tax_id: "J-00000000-0",
			license_key: "DEMO-SOLO-LECTURA",
		},
		license: {
			subscription_status: "TRIAL",
			days_remaining: 30,
			max_trucks: 6,
			active_devices: 3,
			expiration_date: isoDate(30),
		},
	};
}

function buildDemoData() {
	const today = isoDate(0);

	const users: UserOut[] = [
		{
			id: "demo-u-admin",
			user_cedula: "13598742",
			full_name: "Carlos Mendoza",
			role: "ADMIN",
			is_active: true,
			last_login_at: isoMinutesAgo(12),
			created_at: isoDate(-45) + "T12:00:00Z",
		},
		{
			id: "demo-u-wh",
			user_cedula: "15874230",
			full_name: "María Delgado",
			role: "WAREHOUSE",
			is_active: true,
			last_login_at: isoMinutesAgo(95),
			created_at: isoDate(-40) + "T12:00:00Z",
		},
		{
			id: "demo-u-d1",
			user_cedula: "20148379",
			full_name: "José Gregorio Rivas",
			role: "DRIVER",
			is_active: true,
			last_login_at: isoMinutesAgo(8),
			created_at: isoDate(-38) + "T12:00:00Z",
		},
		{
			id: "demo-u-d2",
			user_cedula: "18376452",
			full_name: "Luis Alberto Prieto",
			role: "DRIVER",
			is_active: true,
			last_login_at: isoMinutesAgo(24),
			created_at: isoDate(-35) + "T12:00:00Z",
		},
		{
			id: "demo-u-d3",
			user_cedula: "14209876",
			full_name: "Ángel Urdaneta",
			role: "DRIVER",
			is_active: true,
			last_login_at: isoMinutesAgo(140),
			created_at: isoDate(-30) + "T12:00:00Z",
		},
	];

	const brief = (u: UserOut): UserBrief => ({
		id: u.id,
		user_cedula: u.user_cedula,
		full_name: u.full_name,
		role: u.role,
	});

	const d1 = brief(users[2]);
	const d2 = brief(users[3]);
	const d3 = brief(users[4]);

	const trucks: TruckOut[] = [
		{
			id: "demo-t-1",
			license_plate: "P84LS6V",
			model: "Ford Cargo 815 · Cava",
			is_active: true,
			assigned_driver: d1,
			has_route_today: true,
			route_status_today: "IN_PROGRESS",
		},
		{
			id: "demo-t-2",
			license_plate: "B23MC7V",
			model: "Mitsubishi Canter 659",
			is_active: true,
			assigned_driver: d2,
			has_route_today: true,
			route_status_today: "COMPLETED",
		},
		{
			id: "demo-t-3",
			license_plate: "G56RD9V",
			model: "Chevrolet NPR Turbo",
			is_active: true,
			assigned_driver: d3,
			has_route_today: true,
			route_status_today: "PENDING",
		},
		{
			id: "demo-t-4",
			license_plate: "A91KT2V",
			model: "JAC 1040 · Respaldo",
			is_active: true,
			assigned_driver: null,
			has_route_today: false,
			route_status_today: null,
		},
	];

	const products: ProductOut[] = [
		{
			id: "demo-p-1",
			barcode_qr: "7591001001012",
			description: "Harina de Maíz Precocida 1kg (Bulto x 20)",
			unit: "bulto",
			weight: 20.0,
			is_active: true,
			created_at: isoDate(-40) + "T10:00:00Z",
		},
		{
			id: "demo-p-2",
			barcode_qr: "7591001002040",
			description: "Aceite Vegetal 1L (Caja x 12)",
			unit: "caja",
			weight: 11.4,
			is_active: true,
			created_at: isoDate(-40) + "T10:05:00Z",
		},
		{
			id: "demo-p-3",
			barcode_qr: "7591001003085",
			description: "Arroz Blanco Tipo I 1kg (Bulto x 24)",
			unit: "bulto",
			weight: 24.0,
			is_active: true,
			created_at: isoDate(-39) + "T10:10:00Z",
		},
		{
			id: "demo-p-4",
			barcode_qr: "7591001004129",
			description: "Pasta Larga Enriquecida 1kg (Bulto x 12)",
			unit: "bulto",
			weight: 12.0,
			is_active: true,
			created_at: isoDate(-39) + "T10:15:00Z",
		},
		{
			id: "demo-p-5",
			barcode_qr: "7591001005201",
			description: "Azúcar Refinada 1kg (Bulto x 20)",
			unit: "bulto",
			weight: 20.0,
			is_active: true,
			created_at: isoDate(-38) + "T10:20:00Z",
		},
		{
			id: "demo-p-6",
			barcode_qr: "7591001006338",
			description: "Café Molido Clásico 500g (Caja x 20)",
			unit: "caja",
			weight: 10.0,
			is_active: true,
			created_at: isoDate(-35) + "T10:25:00Z",
		},
	];

	const routesFull: RouteFullOut[] = [
		{
			id: "demo-r-1",
			route_date: today,
			status: "IN_PROGRESS",
			notes: "Ruta Costa Oriental Norte · Cabimas Centro y Las Cabillas",
			started_at: isoMinutesAgo(185),
			completed_at: null,
			created_at: isoDate(0) + "T07:00:00Z",
			truck: trucks[0],
			driver: d1,
			counts: {
				lines: 3,
				assigned_units: 12,
				delivered_units: 7,
				rejected_lines: 1,
				in_truck_lines: 1,
				completion_pct: 58.3,
			},
			details: [
				{
					id: "demo-rd-1",
					product: products[0],
					status: "DELIVERED",
					assigned_quantity: 5,
					delivered_quantity: 5,
					return_required: false,
					rejection_reason: null,
					last_scan_at: isoMinutesAgo(42),
					pod_signature_url: null,
					pod_photo_url: null,
				},
				{
					id: "demo-rd-2",
					product: products[1],
					status: "IN_TRUCK",
					assigned_quantity: 5,
					delivered_quantity: 2,
					return_required: false,
					rejection_reason: null,
					last_scan_at: isoMinutesAgo(11),
					pod_signature_url: null,
					pod_photo_url: null,
				},
				{
					id: "demo-rd-3",
					product: products[2],
					status: "REJECTED",
					assigned_quantity: 2,
					delivered_quantity: 0,
					return_required: true,
					rejection_reason: "STORE_CLOSED",
					last_scan_at: isoMinutesAgo(27),
					pod_signature_url: null,
					pod_photo_url: null,
				},
			],
		},
		{
			id: "demo-r-2",
			route_date: today,
			status: "COMPLETED",
			notes: "Ruta Ciudad Ojeda · Casco Central",
			started_at: isoMinutesAgo(260),
			completed_at: isoMinutesAgo(35),
			created_at: isoDate(0) + "T06:45:00Z",
			truck: trucks[1],
			driver: d2,
			counts: {
				lines: 2,
				assigned_units: 10,
				delivered_units: 10,
				rejected_lines: 0,
				in_truck_lines: 0,
				completion_pct: 100.0,
			},
			details: [
				{
					id: "demo-rd-4",
					product: products[3],
					status: "DELIVERED",
					assigned_quantity: 6,
					delivered_quantity: 6,
					return_required: false,
					rejection_reason: null,
					last_scan_at: isoMinutesAgo(55),
					pod_signature_url: null,
					pod_photo_url: null,
				},
				{
					id: "demo-rd-5",
					product: products[4],
					status: "DELIVERED",
					assigned_quantity: 4,
					delivered_quantity: 4,
					return_required: false,
					rejection_reason: null,
					last_scan_at: isoMinutesAgo(35),
					pod_signature_url: null,
					pod_photo_url: null,
				},
			],
		},
		{
			id: "demo-r-3",
			route_date: today,
			status: "PENDING",
			notes: "Salida vespertina · Sector La Rosa y Ambrosio",
			started_at: null,
			completed_at: null,
			created_at: isoDate(0) + "T08:15:00Z",
			truck: trucks[2],
			driver: d3,
			counts: {
				lines: 2,
				assigned_units: 8,
				delivered_units: 0,
				rejected_lines: 0,
				in_truck_lines: 2,
				completion_pct: 0.0,
			},
			details: [
				{
					id: "demo-rd-6",
					product: products[5],
					status: "IN_TRUCK",
					assigned_quantity: 4,
					delivered_quantity: 0,
					return_required: false,
					rejection_reason: null,
					last_scan_at: null,
					pod_signature_url: null,
					pod_photo_url: null,
				},
				{
					id: "demo-rd-7",
					product: products[0],
					status: "IN_TRUCK",
					assigned_quantity: 4,
					delivered_quantity: 0,
					return_required: false,
					rejection_reason: null,
					last_scan_at: null,
					pod_signature_url: null,
					pod_photo_url: null,
				},
			],
		},
	];

	const routes: RouteOut[] = routesFull.map(({ details: _details, ...rest }) => rest);

	const liveMap: LiveMap = {
		date: today,
		trucks: [
			{
				route_id: "demo-r-1",
				route_status: "IN_PROGRESS",
				truck: { id: trucks[0].id, license_plate: trucks[0].license_plate, model: trucks[0].model },
				driver: { id: d1.id, full_name: d1.full_name },
				counts: { in_truck: 1, delivered: 1, rejected: 1 },
				assigned_units: 12,
				delivered_units: 7,
				completion_pct: 58.3,
				last_position: {
					latitude: 10.4024,
					longitude: -71.4482,
					at: isoMinutesAgo(6),
					action: "DELIVER",
					minutes_ago: 6,
					mock_gps: false,
				},
			},
			{
				route_id: "demo-r-2",
				route_status: "COMPLETED",
				truck: { id: trucks[1].id, license_plate: trucks[1].license_plate, model: trucks[1].model },
				driver: { id: d2.id, full_name: d2.full_name },
				counts: { in_truck: 0, delivered: 2, rejected: 0 },
				assigned_units: 10,
				delivered_units: 10,
				completion_pct: 100.0,
				last_position: {
					latitude: 10.2012,
					longitude: -71.3088,
					at: isoMinutesAgo(35),
					action: "DELIVER",
					minutes_ago: 35,
					mock_gps: true,
				},
			},
			{
				route_id: "demo-r-3",
				route_status: "PENDING",
				truck: { id: trucks[2].id, license_plate: trucks[2].license_plate, model: trucks[2].model },
				driver: { id: d3.id, full_name: d3.full_name },
				counts: { in_truck: 2, delivered: 0, rejected: 0 },
				assigned_units: 8,
				delivered_units: 0,
				completion_pct: 0.0,
				last_position: {
					latitude: 10.3881,
					longitude: -71.4375,
					at: isoMinutesAgo(90),
					action: "LOAD",
					minutes_ago: 90,
					mock_gps: false,
				},
			},
		],
	};

	const securityEvents: SecurityEventOut[] = [
		{
			id: "demo-sec-1",
			event_type: "MOCK_LOCATION",
			created_at: isoMinutesAgo(35),
			device_uuid: "and-9f2c8b1e4a01",
			latitude: 10.2012,
			longitude: -71.3088,
			detail: {
				reason: "Android reportó ubicación simulada (Mock GPS)",
				barcode: "7591001005201",
			},
			user: d2,
		},
		{
			id: "demo-sec-2",
			event_type: "IMPOSSIBLE_SPEED",
			created_at: isoMinutesAgo(78),
			device_uuid: "and-3b14d7c29f88",
			latitude: 10.4024,
			longitude: -71.4482,
			detail: {
				implied_speed_kmh: 248.4,
				distance_km: 12.4,
				elapsed_seconds: 180,
			},
			user: d1,
		},
		{
			id: "demo-sec-3",
			event_type: "OUT_OF_MANIFEST",
			created_at: isoMinutesAgo(115),
			device_uuid: "and-3b14d7c29f88",
			latitude: 10.3915,
			longitude: -71.4411,
			detail: {
				barcode: "7591001999999",
				message: "Producto no pertenece al manifiesto de la ruta",
			},
			user: d1,
		},
	];

	const summary: DashboardSummary = {
		date: today,
		routes: { total: 3, pending: 1, in_progress: 1, completed: 1 },
		trucks: { total: 4, active_on_route: 2 },
		drivers: { total: 3, active_today: 2 },
		deliveries: {
			assigned: 30,
			delivered: 17,
			rejected: 2,
			in_truck: 11,
			returns_pending: 1,
			completion_pct: 56.7,
		},
		alerts: {
			security_events_24h: 3,
			by_type: { MOCK_LOCATION: 1, IMPOSSIBLE_SPEED: 1, OUT_OF_MANIFEST: 1 },
		},
		setup: {
			trucks: 4,
			products: 6,
			team: 5,
			routes: 3,
			complete: true,
		},
		weekly: [
			{ date: isoDate(-6), DELIVER: 24, REJECT: 1, LOAD: 25 },
			{ date: isoDate(-5), DELIVER: 28, REJECT: 2, LOAD: 30 },
			{ date: isoDate(-4), DELIVER: 22, REJECT: 0, LOAD: 22 },
			{ date: isoDate(-3), DELIVER: 31, REJECT: 1, LOAD: 32 },
			{ date: isoDate(-2), DELIVER: 26, REJECT: 2, LOAD: 28 },
			{ date: isoDate(-1), DELIVER: 29, REJECT: 1, LOAD: 30 },
			{ date: today, DELIVER: 17, REJECT: 2, LOAD: 30 },
		],
		hourly: [
			{ hour: 8, DELIVER: 3, REJECT: 0 },
			{ hour: 9, DELIVER: 5, REJECT: 1 },
			{ hour: 10, DELIVER: 4, REJECT: 0 },
			{ hour: 11, DELIVER: 3, REJECT: 1 },
			{ hour: 12, DELIVER: 2, REJECT: 0 },
		],
		recent_activity: [
			{
				id: "demo-act-1",
				action: "DELIVER",
				product: products[1].description,
				barcode: products[1].barcode_qr,
				driver: d1.full_name,
				at: isoMinutesAgo(6),
				scan_at: isoMinutesAgo(6),
				offline: false,
				flags: {},
				latitude: 10.4024,
				longitude: -71.4482,
				rejection_reason: null,
			},
			{
				id: "demo-act-2",
				action: "REJECT",
				product: products[2].description,
				barcode: products[2].barcode_qr,
				driver: d1.full_name,
				at: isoMinutesAgo(27),
				scan_at: isoMinutesAgo(29),
				offline: true,
				flags: { synced_offline: true },
				latitude: 10.3981,
				longitude: -71.4450,
				rejection_reason: "STORE_CLOSED",
			},
			{
				id: "demo-act-3",
				action: "DELIVER",
				product: products[4].description,
				barcode: products[4].barcode_qr,
				driver: d2.full_name,
				at: isoMinutesAgo(35),
				scan_at: isoMinutesAgo(35),
				offline: false,
				flags: { mock_location: true },
				latitude: 10.2012,
				longitude: -71.3088,
				rejection_reason: null,
			},
			{
				id: "demo-act-4",
				action: "LOAD",
				product: products[0].description,
				barcode: products[0].barcode_qr,
				driver: users[1].full_name,
				at: isoMinutesAgo(180),
				scan_at: isoMinutesAgo(180),
				offline: false,
				flags: {},
				latitude: 10.3881,
				longitude: -71.4375,
				rejection_reason: null,
			},
		],
	};

	const license: LicenseInfo = {
		license_key: "DEMO-SOLO-LECTURA",
		company_name: "Distribuidora Costa Oriental, C.A. (DEMO)",
		tax_id: "J-00000000-0",
		subscription_status: "TRIAL",
		expiration_date: isoDate(30),
		days_remaining: 30,
		expiring_soon: false,
		expired: false,
		max_trucks: 6,
		active_devices: 3,
		device_ttl_days: 14,
		devices: [
			{
				id: "demo-dev-1",
				device_uuid: "and-3b14d7c29f88",
				platform: "android",
				app_version: "1.1.2",
				is_active: true,
				first_seen_at: isoDate(-20) + "T08:00:00Z",
				last_seen_at: isoMinutesAgo(6),
				user: d1,
			},
			{
				id: "demo-dev-2",
				device_uuid: "and-9f2c8b1e4a01",
				platform: "android",
				app_version: "1.1.2",
				is_active: true,
				first_seen_at: isoDate(-18) + "T08:10:00Z",
				last_seen_at: isoMinutesAgo(35),
				user: d2,
			},
			{
				id: "demo-dev-3",
				device_uuid: "and-7c41e0a52b19",
				platform: "android",
				app_version: "1.1.2",
				is_active: true,
				first_seen_at: isoDate(-14) + "T08:30:00Z",
				last_seen_at: isoMinutesAgo(90),
				user: d3,
			},
		],
	};

	return {
		users,
		drivers: [d1, d2, d3],
		trucks,
		products,
		routes,
		routesFull,
		liveMap,
		securityEvents,
		summary,
		license,
	};
}

/** Handles all API calls purely in memory when running in standalone demo mode. */
export async function handleDemoApi(path: string, method = "GET"): Promise<unknown> {
	const verb = method.toUpperCase();
	if (verb !== "GET") {
		throw new ApiError(
			403,
			"Modo demostración: esta vista no está conectada al servidor y no guarda cambios. Pulsa «Activar cuenta real» arriba para pedir tus 30 días gratis.",
			"DEMO_MODE",
		);
	}

	const url = new URL(path, "http://demo.local");
	const pathname = url.pathname.replace(/\/+$/, "");
	const data = buildDemoData();

	if (pathname === "/api/v1/admin/dashboard/summary") return data.summary;
	if (pathname === "/api/v1/admin/dashboard/live-map") return data.liveMap;
	if (pathname === "/api/v1/admin/license") return data.license;
	if (pathname === "/api/v1/admin/trucks") return data.trucks;
	if (pathname === "/api/v1/admin/users") return data.users;
	if (pathname === "/api/v1/admin/users/drivers") return data.drivers;

	if (pathname === "/api/v1/admin/products") {
		const q = (url.searchParams.get("q") ?? "").trim().toLowerCase();
		if (!q) return data.products;
		return data.products.filter(
			(p) =>
				p.description.toLowerCase().includes(q) || p.barcode_qr.toLowerCase().includes(q),
		);
	}

	if (pathname === "/api/v1/admin/security-events") {
		const typeFilter = url.searchParams.get("event_type");
		const limit = Number(url.searchParams.get("limit") ?? "100");
		const filtered = typeFilter
			? data.securityEvents.filter((e) => e.event_type === typeFilter)
			: data.securityEvents;
		return filtered.slice(0, Number.isFinite(limit) && limit > 0 ? limit : 100);
	}

	if (pathname === "/api/v1/admin/routes") return data.routes;

	if (pathname.startsWith("/api/v1/admin/routes/")) {
		const routeId = pathname.slice("/api/v1/admin/routes/".length);
		const found = data.routesFull.find((r) => r.id === routeId) ?? data.routesFull[0];
		return found;
	}

	return null;
}

export function throwDemoDownloadError(): never {
	throw new ApiError(
		403,
		"Modo demostración: las descargas están desactivadas. Pulsa «Activar cuenta real» arriba para solicitar tus 30 días gratis y exportar Excel, PDF y etiquetas QR.",
		"DEMO_MODE",
	);
}
