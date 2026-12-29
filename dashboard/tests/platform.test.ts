// Node 22.18+ ejecuta TypeScript con type stripping nativo.
import { beforeEach, describe, it } from "node:test";
import assert from "node:assert/strict";

function createMemoryStorage() {
	const store = new Map<string, string>();
	return {
		getItem(key: string) {
			return store.has(key) ? (store.get(key) ?? null) : null;
		},
		setItem(key: string, value: string) {
			store.set(key, String(value));
		},
		removeItem(key: string) {
			store.delete(key);
		},
		clear() {
			store.clear();
		},
		get size() {
			return store.size;
		},
	};
}

const mockLocalStorage = createMemoryStorage();
const mockSessionStorage = createMemoryStorage();

Object.defineProperty(globalThis, "localStorage", {
	value: mockLocalStorage,
	configurable: true,
});
Object.defineProperty(globalThis, "sessionStorage", {
	value: mockSessionStorage,
	configurable: true,
});

const { clearPlatformKey, getPlatformKey, platformApi, setPlatformKey } =
	await import("../src/lib/platform.ts");

describe("platform key storage", () => {
	beforeEach(() => {
		clearPlatformKey();
		mockLocalStorage.clear();
		mockSessionStorage.clear();
	});

	it("keeps platform key in memory without persisting to Web Storage", () => {
		setPlatformKey("  RS-PLAT-secret-123  ");

		assert.equal(getPlatformKey(), "RS-PLAT-secret-123");
		assert.equal(mockLocalStorage.size, 0);
		assert.equal(mockSessionStorage.size, 0);
	});

	it("ignores and purges any legacy key left in localStorage", () => {
		mockLocalStorage.setItem(
			"rutascan.platform.v1",
			JSON.stringify({ platform_key: "RS-PLAT-old-key" }),
		);

		assert.equal(getPlatformKey(), null);
		assert.equal(mockLocalStorage.getItem("rutascan.platform.v1"), null);
	});

	it("clears memory and sends X-Platform-Key only while unlocked", async () => {
		let sentHeader = "";
		const originalFetch = globalThis.fetch;
		globalThis.fetch = (async (_url: string | URL | Request, init?: RequestInit) => {
			const headers = (init?.headers ?? {}) as Record<string, string>;
			sentHeader = headers["X-Platform-Key"] ?? "";
			return new Response("[]", { status: 200 });
		}) as typeof fetch;

		try {
			setPlatformKey("RS-PLAT-mem-only");
			await platformApi("/api/v1/platform/companies");
			assert.equal(sentHeader, "RS-PLAT-mem-only");

			clearPlatformKey();
			assert.equal(getPlatformKey(), null);
			await platformApi("/api/v1/platform/companies");
			assert.equal(sentHeader, "");
		} finally {
			globalThis.fetch = originalFetch;
		}
	});
});

const { addDays, addMonths, companyHealth, csvCell, formatBytes } =
	await import("../src/lib/platform.ts");

describe("platform helpers", () => {
	it("formats byte sizes cleanly", () => {
		assert.equal(formatBytes(0), "0 B");
		assert.equal(formatBytes(512), "512 B");
		assert.equal(formatBytes(2048), "2.0 KB");
		assert.equal(formatBytes(5 * 1024 * 1024), "5.00 MB");
	});

	it("escapes CSV cells with embedded quotes", () => {
		assert.equal(csvCell('Empresa "Alpha", C.A.'), '"Empresa ""Alpha"", C.A."');
		assert.equal(csvCell(null), '""');
	});

	it("computes company health states accurately", () => {
		const base = {
			id: "1",
			name: "Demo",
			tax_id: "J-1",
			license_key: "RUTA-1",
			subscription_status: "ACTIVE",
			expiration_date: addDays(90),
			max_trucks: 10,
			is_active: true,
			created_at: "2026-01-01T00:00:00Z",
			active_devices: 2,
			users_count: 5,
			trucks_count: 3,
		};
		assert.equal(companyHealth(base), "OPERATIVA");
		assert.equal(companyHealth({ ...base, expiration_date: addDays(5) }), "POR_VENCER");
		assert.equal(companyHealth({ ...base, expiration_date: "2020-01-01" }), "VENCIDA");
		assert.equal(
			companyHealth({ ...base, subscription_status: "SUSPENDED" }),
			"SUSPENDIDA",
		);
		assert.equal(companyHealth({ ...base, is_active: false }), "INACTIVA");
	});

	it("extends renewal dates forward from today when expired", () => {
		const extended = addMonths(12, "2020-01-01");
		const expected = addMonths(12);
		assert.equal(extended, expected);
	});
});

