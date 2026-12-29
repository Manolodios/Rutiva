/**
 * Bridge between the Rutiva web dashboard and the Tauri v2 desktop updater.
 * When opened in a normal web browser (e.g. Render), `isDesktopApp()` returns
 * false and all updater UI stays hidden.
 */

export type DesktopUpdateInfo = {
	current_version: string;
	latest_version: string;
	update_available: boolean;
	release_name: string;
	release_notes: string;
	download_url: string | null;
	release_url: string;
	asset_size: number | null;
};

export type DesktopUpdateProgress =
	| { phase: "idle" }
	| {
			phase: "downloading";
			downloaded: number;
			total: number | null;
			percent: number;
	  }
	| { phase: "installing" }
	| { phase: "failed"; message: string };

type TauriInvoke = <T = unknown>(
	cmd: string,
	args?: Record<string, unknown>,
) => Promise<T>;

declare global {
	interface Window {
		__TAURI__?: {
			core?: {
				invoke?: TauriInvoke;
			};
		};
		__rutivaUpdateProgress?: (progress: DesktopUpdateProgress) => void;
	}
}

function getInvoke(): TauriInvoke | null {
	if (typeof window === "undefined") return null;
	const fn = window.__TAURI__?.core?.invoke;
	return typeof fn === "function" ? fn : null;
}

export function isDesktopApp(): boolean {
	return getInvoke() !== null;
}

export async function getDesktopVersion(): Promise<string | null> {
	const invoke = getInvoke();
	if (!invoke) return null;
	try {
		return await invoke<string>("get_desktop_version");
	} catch {
		return null;
	}
}

export async function checkForDesktopUpdate(): Promise<DesktopUpdateInfo> {
	const invoke = getInvoke();
	if (!invoke) {
		throw new Error("El actualizador solo está disponible en la app de escritorio.");
	}
	return invoke<DesktopUpdateInfo>("check_for_update");
}

export async function installDesktopUpdate(
	downloadUrl: string,
	targetVersion: string,
): Promise<void> {
	const invoke = getInvoke();
	if (!invoke) {
		throw new Error("El actualizador solo está disponible en la app de escritorio.");
	}
	await invoke<void>("install_update", {
		downloadUrl,
		targetVersion,
	});
}

export function subscribeDesktopUpdateProgress(
	listener: (progress: DesktopUpdateProgress) => void,
): () => void {
	if (typeof window === "undefined") return () => {};
	const previous = window.__rutivaUpdateProgress;
	window.__rutivaUpdateProgress = (progress) => {
		listener(progress);
		previous?.(progress);
	};
	return () => {
		window.__rutivaUpdateProgress = previous;
	};
}

export function formatMegabytes(bytes: number | null | undefined): string {
	if (!bytes || bytes <= 0) return "";
	return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}
