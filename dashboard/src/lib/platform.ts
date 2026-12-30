/**
 * Platform (SaaS operator) API client.
 * Talks to /api/v1/platform/* using the X-Platform-Key header, which is
 * separate from the company JWT session used by the rest of the panel.
 *
 * The platform key stays in JS memory only (never localStorage or
 * sessionStorage) so closing or reloading clears it and Web Storage
 * never retains the master operator credential.
 */

import type { Role, UserBrief } from "./api.ts";

const LEGACY_STORAGE_KEY = "rutascan.platform.v1";

let platformKeyMemory: string | null = null;

function purgeLegacyStoredKey(): void {
	try {
		if (typeof localStorage !== "undefined") {
			localStorage.removeItem(LEGACY_STORAGE_KEY);
		}
	} catch {
		/* storage unavailable */
	}
}

purgeLegacyStoredKey();

export type CompanyOut = {
	id: string;
	name: string;
	tax_id: string;
	license_key: string;
	subscription_status: string;
	expiration_date: string;
	max_trucks: number;
	is_active: boolean;
	created_at: string;
	active_devices: number;
	users_count: number;
	trucks_count: number;
	routes_count?: number;
	routes_today?: number;
	scans_7d?: number;
	security_events_7d?: number;
	last_activity_at?: string | null;
};

export type CompanyCreatedOut = {
	company_id: string;
	name: string;
	license_key: string;
	expiration_date: string;
	max_trucks: number;
	admin_user_id: string;
};

export type RegistrationRequestOut = {
	id: string;
	company_name: string;
	tax_id: string;
	contact_name: string;
	contact_email: string;
	contact_phone: string;
	admin_cedula: string;
	max_trucks: number;
	plan_type: "TRIAL" | "PAID" | string;
	payment_method: string | null;
	payment_reference: string | null;
	payment_amount_usd: number;
	notes: string | null;
	accepted_terms_at: string;
	accepted_ip: string | null;
	status: "PENDING" | "APPROVED" | "REJECTED" | string;
	review_notes: string | null;
	reviewed_at: string | null;
	created_company_id: string | null;
	created_at: string;
};

export type CompanyCreateRequest = {
	name: string;
	tax_id: string;
	max_trucks: number;
	expiration_date: string;
	admin_cedula: string;
	admin_full_name: string;
	admin_pin: string;
};

export type CompanyLicenseUpdate = {
	subscription_status?: string;
	expiration_date?: string;
	max_trucks?: number;
	is_active?: boolean;
};

export type CompanyProfileUpdate = CompanyLicenseUpdate & {
	name?: string;
	tax_id?: string;
};

export type BulkRenewResult = {
	updated: number;
	companies: CompanyOut[];
};

export type PlatformTotals = {
	companies: number;
	users: number;
	active_users: number;
	trucks: number;
	active_trucks: number;
	max_trucks_capacity: number;
	products: number;
	routes_total: number;
	routes_today: number;
	routes_in_progress: number;
	scans_total: number;
	scans_today: number;
	scans_7d: number;
	deliveries_7d: number;
	rejections_7d: number;
	security_events_7d: number;
	devices_total: number;
	devices_active: number;
	devices_blocked: number;
	pod_files_count: number;
	pod_storage_bytes: number;
	sync_batches_7d: number;
};

export type PlatformDailyPoint = {
	date: string;
	deliveries: number;
	rejections: number;
	loads: number;
	security_events: number;
};

export type PlatformCompanyRank = {
	id: string;
	name: string;
	tax_id: string;
	trucks_count: number;
	max_trucks: number;
	active_devices: number;
	routes_today: number;
	scans_7d: number;
	security_events_7d: number;
	last_activity_at: string | null;
};

export type PlatformSecurityCount = {
	event_type: string;
	count: number;
};

export type PlatformSystemInfo = {
	version: string;
	environment: string;
	database_engine: string;
	database_ok: boolean;
	cache_backend: string;
	report_timezone: string;
	device_ttl_days: number;
	max_upload_mb: number;
	seed_demo_data: boolean;
	demo_read_only: boolean;
	revoked_tokens_count: number;
	server_time_utc: string;
};

export type PlatformOverviewOut = {
	totals: PlatformTotals;
	daily_activity: PlatformDailyPoint[];
	top_companies: PlatformCompanyRank[];
	security_breakdown: PlatformSecurityCount[];
	system: PlatformSystemInfo;
};

export type CompanyDetailStats = {
	products_count: number;
	routes_total: number;
	routes_today: number;
	routes_in_progress: number;
	scans_total: number;
	scans_7d: number;
	deliveries_7d: number;
	rejections_7d: number;
	security_events_30d: number;
	pod_files_count: number;
	pod_storage_bytes: number;
};

export type PlatformTruckItem = {
	id: string;
	license_plate: string;
	model: string | null;
	is_active: boolean;
	assigned_driver_name: string | null;
};

export type PlatformRouteItem = {
	id: string;
	route_date: string;
	status: string;
	truck_plate: string | null;
	driver_name: string | null;
	assigned_units: number;
	delivered_units: number;
};

export type PlatformCompanyUser = {
	id: string;
	user_cedula: string;
	full_name: string;
	role: Role;
	is_active: boolean;
	last_login_at: string | null;
	created_at: string;
};

export type PlatformCompanyDevice = {
	id: string;
	device_uuid: string;
	platform: string | null;
	app_version: string | null;
	is_active: boolean;
	first_seen_at: string | null;
	last_seen_at: string | null;
	user: UserBrief | null;
};

export type PlatformCompanySecurityEvent = {
	id: string;
	event_type: string;
	created_at: string;
	device_uuid: string | null;
	latitude: number | null;
	longitude: number | null;
	detail: Record<string, unknown> | null;
	user: UserBrief | null;
};

export type PlatformCompanyDetailOut = {
	company: CompanyOut;
	stats: CompanyDetailStats;
	users: PlatformCompanyUser[];
	trucks: PlatformTruckItem[];
	devices: PlatformCompanyDevice[];
	recent_routes: PlatformRouteItem[];
	recent_security_events: PlatformCompanySecurityEvent[];
};

export type PlatformUserItem = {
	id: string;
	company_id: string;
	company_name: string;
	user_cedula: string;
	full_name: string;
	role: Role;
	is_active: boolean;
	last_login_at: string | null;
	created_at: string;
};

export type PlatformDeviceItem = {
	id: string;
	company_id: string;
	company_name: string;
	device_uuid: string;
	platform: string | null;
	app_version: string | null;
	is_active: boolean;
	is_within_ttl: boolean;
	first_seen_at: string | null;
	last_seen_at: string | null;
	user: UserBrief | null;
};

export type PlatformSecurityEventItem = {
	id: string;
	company_id: string;
	company_name: string;
	event_type: string;
	created_at: string;
	device_uuid: string | null;
	latitude: number | null;
	longitude: number | null;
	detail: Record<string, unknown> | null;
	user: UserBrief | null;
};

export type PurgeTokensOut = {
	purged: number;
	remaining: number;
};

export class PlatformError extends Error {
	status: number;
	code: string | null;

	constructor(status: number, message: string, code: string | null = null) {
		super(message);
		this.name = "PlatformError";
		this.status = status;
		this.code = code ?? null;
	}
}

/* --------------------------------- key ---------------------------------- */

export function getPlatformKey(): string | null {
	purgeLegacyStoredKey();
	return platformKeyMemory;
}

export function setPlatformKey(key: string): void {
	purgeLegacyStoredKey();
	const cleaned = key.trim();
	platformKeyMemory = cleaned || null;
}

export function clearPlatformKey(): void {
	platformKeyMemory = null;
	purgeLegacyStoredKey();
}

/* --------------------------------- api ---------------------------------- */

type PlatformOptions = {
	method?: string;
	body?: unknown;
};

export async function platformApi<T = unknown>(
	path: string,
	{ method = "GET", body = null }: PlatformOptions = {},
): Promise<T> {
	const headers: Record<string, string> = {
		"X-Platform-Key": getPlatformKey() ?? "",
	};
	if (body !== null && body !== undefined) headers["Content-Type"] = "application/json";

	const res = await fetch(path, {
		method,
		headers,
		body: body === null || body === undefined ? null : JSON.stringify(body),
	});

	if (!res.ok) {
		let message = `Error ${res.status}`;
		let code: string | null = null;
		try {
			const data = (await res.json()) as {
				detail?: unknown;
				code?: string;
			};
			if (typeof data.detail === "string") message = data.detail;
			else if (data.detail && typeof data.detail === "object") {
				const inner = data.detail as { detail?: string; code?: string };
				if (inner.detail) message = inner.detail;
				if (inner.code) code = inner.code;
			}
			if (data.code) code = data.code;
		} catch {
			/* not json */
		}
		throw new PlatformError(res.status, message, code);
	}

	if (res.status === 204) return null as T;
	const text = await res.text();
	return (text ? JSON.parse(text) : null) as T;
}

export const INVALID_KEY = "INVALID_PLATFORM_KEY";

/* -------------------------------- helpers ------------------------------- */

/** Whole days from today until the given yyyy-mm-dd (negative = already past). */
export function daysUntil(isoDate: string): number {
	const target = new Date(`${isoDate}T00:00:00`);
	if (Number.isNaN(target.getTime())) return 0;
	const now = new Date();
	const today = new Date(now.getFullYear(), now.getMonth(), now.getDate());
	return Math.round((target.getTime() - today.getTime()) / 86_400_000);
}

export type CompanyHealth =
	| "OPERATIVA"
	| "POR_VENCER"
	| "VENCIDA"
	| "SUSPENDIDA"
	| "INACTIVA";

export const HEALTH_LABEL: Record<CompanyHealth, string> = {
	OPERATIVA: "Operativa",
	POR_VENCER: "Por vencer",
	VENCIDA: "Vencida",
	SUSPENDIDA: "Suspendida",
	INACTIVA: "Inactiva",
};

/** Warn this many days before the license runs out. */
export const EXPIRING_DAYS = 15;

export function companyHealth(company: CompanyOut): CompanyHealth {
	if (!company.is_active) return "INACTIVA";
	if (company.subscription_status !== "ACTIVE") return "SUSPENDIDA";
	const days = daysUntil(company.expiration_date);
	if (days < 0) return "VENCIDA";
	if (days <= EXPIRING_DAYS) return "POR_VENCER";
	return "OPERATIVA";
}

export function isOperative(company: CompanyOut): boolean {
	return companyHealth(company) === "OPERATIVA" || companyHealth(company) === "POR_VENCER";
}

/**
 * yyyy-mm-dd N days after `from`, or after today when `from` is missing or
 * already in the past.
 */
export function addDays(days: number, from?: string): string {
	const now = new Date();
	const start = new Date(now.getFullYear(), now.getMonth(), now.getDate());

	if (from) {
		const parsed = new Date(`${from}T00:00:00`);
		if (!Number.isNaN(parsed.getTime()) && parsed.getTime() > start.getTime()) {
			start.setTime(parsed.getTime());
		}
	}

	const result = new Date(start.getFullYear(), start.getMonth(), start.getDate() + days);
	const offset = result.getTimezoneOffset();
	return new Date(result.getTime() - offset * 60000).toISOString().slice(0, 10);
}

/**
 * yyyy-mm-dd N months after `from`, or after today when `from` is missing or
 * already in the past (so "renew 12 months" always extends forward).
 */
export function addMonths(months: number, from?: string): string {
	const now = new Date();
	const start = new Date(now.getFullYear(), now.getMonth(), now.getDate());

	if (from) {
		const parsed = new Date(`${from}T00:00:00`);
		if (!Number.isNaN(parsed.getTime()) && parsed.getTime() > start.getTime()) {
			start.setTime(parsed.getTime());
		}
	}

	const result = new Date(start.getFullYear(), start.getMonth() + months, start.getDate());
	const offset = result.getTimezoneOffset();
	return new Date(result.getTime() - offset * 60000).toISOString().slice(0, 10);
}

export function formatBytes(bytes: number): string {
	if (!Number.isFinite(bytes) || bytes <= 0) return "0 B";
	if (bytes < 1024) return `${bytes} B`;
	const kb = bytes / 1024;
	if (kb < 1024) return `${kb.toFixed(1)} KB`;
	const mb = kb / 1024;
	if (mb < 1024) return `${mb.toFixed(2)} MB`;
	return `${(mb / 1024).toFixed(2)} GB`;
}

export function csvCell(value: unknown): string {
	const raw = value === null || value === undefined ? "" : String(value);
	return `"${raw.replaceAll('"', '""')}"`;
}

export function exportCompaniesCsv(list: CompanyOut[], filenamePrefix = "rutiva-empresas"): void {
	const headers = [
		"Empresa",
		"RIF",
		"Licencia",
		"Estado",
		"Vence",
		"Días restantes",
		"Camiones",
		"Max camiones",
		"Dispositivos activos",
		"Usuarios",
		"Rutas totales",
		"Rutas hoy",
		"Escaneos 7d",
		"Alertas 7d",
		"Última actividad",
		"Creada",
	];
	const rows = list.map((c) => [
		c.name,
		c.tax_id,
		c.license_key,
		HEALTH_LABEL[companyHealth(c)],
		c.expiration_date,
		daysUntil(c.expiration_date),
		c.trucks_count,
		c.max_trucks,
		c.active_devices,
		c.users_count,
		c.routes_count ?? 0,
		c.routes_today ?? 0,
		c.scans_7d ?? 0,
		c.security_events_7d ?? 0,
		c.last_activity_at ?? "",
		c.created_at,
	]);
	const csv = [headers, ...rows].map((r) => r.map(csvCell).join(",")).join("\n");
	const blob = new Blob([csv], { type: "text/csv;charset=utf-8;" });
	const url = URL.createObjectURL(blob);
	const a = document.createElement("a");
	a.href = url;
	a.download = `${filenamePrefix}-${new Date().toISOString().slice(0, 10)}.csv`;
	document.body.appendChild(a);
	a.click();
	document.body.removeChild(a);
	URL.revokeObjectURL(url);
}
