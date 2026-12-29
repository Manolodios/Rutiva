import {
	createContext,
	useCallback,
	useContext,
	useEffect,
	useMemo,
	useState,
	type ReactNode,
} from "react";
import {
	ArrowDownToLineIcon,
	CheckCircle2Icon,
	ExternalLinkIcon,
	RefreshCwIcon,
	SparklesIcon,
} from "lucide-react";
import { toast } from "sonner";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import {
	Dialog,
	DialogContent,
	DialogDescription,
	DialogFooter,
	DialogHeader,
	DialogTitle,
} from "@/components/ui/dialog";
import { Progress } from "@/components/ui/progress";
import {
	checkForDesktopUpdate,
	formatMegabytes,
	getDesktopVersion,
	installDesktopUpdate,
	isDesktopApp,
	subscribeDesktopUpdateProgress,
	type DesktopUpdateInfo,
	type DesktopUpdateProgress,
} from "@/lib/desktop-updater";

type DesktopUpdaterContextValue = {
	supported: boolean;
	currentVersion: string | null;
	info: DesktopUpdateInfo | null;
	checking: boolean;
	progress: DesktopUpdateProgress;
	openDialog: () => void;
	checkNow: (silent?: boolean) => Promise<void>;
	startInstall: () => Promise<void>;
};

const DesktopUpdaterContext = createContext<DesktopUpdaterContextValue | null>(null);

export function DesktopUpdaterProvider({ children }: { children: ReactNode }) {
	const supported = useMemo(() => isDesktopApp(), []);
	const [currentVersion, setCurrentVersion] = useState<string | null>(null);
	const [info, setInfo] = useState<DesktopUpdateInfo | null>(null);
	const [checking, setChecking] = useState(false);
	const [dialogOpen, setDialogOpen] = useState(false);
	const [progress, setProgress] = useState<DesktopUpdateProgress>({ phase: "idle" });

	useEffect(() => {
		if (!supported) return;
		void getDesktopVersion().then(setCurrentVersion);
		return subscribeDesktopUpdateProgress(setProgress);
	}, [supported]);

	const checkNow = useCallback(
		async (silent = false) => {
			if (!supported || checking) return;
			setChecking(true);
			try {
				const result = await checkForDesktopUpdate();
				setInfo(result);
				setCurrentVersion(result.current_version);
				if (result.update_available) {
					if (!silent) {
						setDialogOpen(true);
					} else {
						toast.info(`Nueva versión disponible: Rutiva v${result.latest_version}`, {
							description: "Haz clic en “Actualizar” en la barra superior para instalarla sin perder tus datos.",
							duration: 8000,
						});
					}
				} else if (!silent) {
					toast.success(`Rutiva está al día (v${result.current_version})`);
				}
			} catch (err) {
				if (!silent) {
					const msg =
						err instanceof Error ? err.message : String(err ?? "Error al buscar actualizaciones");
					toast.error(msg);
				}
			} finally {
				setChecking(false);
			}
		},
		[supported, checking],
	);

	// Silent background check 3 seconds after launch
	useEffect(() => {
		if (!supported) return;
		const timer = setTimeout(() => {
			void checkNow(true);
		}, 3000);
		return () => clearTimeout(timer);
	}, [supported, checkNow]);

	const startInstall = useCallback(async () => {
		if (!info?.download_url) return;
		if (progress.phase === "downloading" || progress.phase === "installing") return;
		setProgress({ phase: "downloading", downloaded: 0, total: info.asset_size, percent: 0 });
		try {
			await installDesktopUpdate(info.download_url, info.latest_version);
		} catch (err) {
			const msg =
				err instanceof Error ? err.message : String(err ?? "No se pudo instalar la actualización");
			setProgress({ phase: "failed", message: msg });
			toast.error(msg);
		}
	}, [info, progress.phase]);

	const value = useMemo<DesktopUpdaterContextValue>(
		() => ({
			supported,
			currentVersion,
			info,
			checking,
			progress,
			openDialog: () => setDialogOpen(true),
			checkNow,
			startInstall,
		}),
		[supported, currentVersion, info, checking, progress, checkNow, startInstall],
	);

	const busy = progress.phase === "downloading" || progress.phase === "installing";

	return (
		<DesktopUpdaterContext.Provider value={value}>
			{children}
			{supported ? (
				<Dialog
					onOpenChange={(next) => {
						if (!busy) setDialogOpen(next);
					}}
					open={dialogOpen}
				>
					<DialogContent className="sm:max-w-lg">
						<DialogHeader>
							<DialogTitle className="flex items-center gap-2">
								<SparklesIcon className="size-4 text-primary" />
								{info?.update_available
									? `Actualización disponible · v${info.latest_version}`
									: "Actualizaciones de Rutiva"}
							</DialogTitle>
							<DialogDescription>
								{info?.update_available
									? `Tienes instalada la versión v${info.current_version}. Actualiza directo desde aquí sin reinstalar desde cero.`
									: `Versión instalada: v${currentVersion ?? info?.current_version ?? "—"}`}
							</DialogDescription>
						</DialogHeader>

						{info?.update_available ? (
							<div className="space-y-3">
								<div className="flex flex-wrap items-center justify-between gap-2 rounded-lg border bg-muted/30 px-3 py-2 text-xs">
									<div className="flex items-center gap-2">
										<Badge variant="outline">v{info.current_version}</Badge>
										<span className="text-muted-foreground">→</span>
										<Badge>v{info.latest_version}</Badge>
									</div>
									{info.asset_size ? (
										<span className="font-mono text-muted-foreground">
											Descarga: {formatMegabytes(info.asset_size)}
										</span>
									) : null}
								</div>

								{info.release_notes.trim() ? (
									<div className="max-h-44 overflow-y-auto rounded-lg border bg-muted/20 p-3 text-xs whitespace-pre-wrap text-muted-foreground">
										{info.release_notes.trim()}
									</div>
								) : null}

								<div className="flex items-start gap-2 rounded-lg border border-emerald-300/60 bg-emerald-50/70 px-3 py-2 text-emerald-900 text-xs dark:border-emerald-800/60 dark:bg-emerald-950/30 dark:text-emerald-200">
									<CheckCircle2Icon className="mt-0.5 size-4 shrink-0" />
									<span>
										Tus datos, licencias, camiones y rutas locales se conservan intactos.
										Al terminar la descarga, Rutiva se actualizará y reiniciará automáticamente.
									</span>
								</div>

								{progress.phase === "downloading" ? (
									<div className="space-y-1.5">
										<div className="flex items-center justify-between text-xs">
											<span className="font-medium">Descargando actualización…</span>
											<span className="font-mono text-muted-foreground">
												{progress.percent}%
												{progress.total
													? ` · ${formatMegabytes(progress.downloaded)} / ${formatMegabytes(progress.total)}`
													: ""}
											</span>
										</div>
										<Progress className="h-2" value={progress.percent} />
									</div>
								) : null}

								{progress.phase === "installing" ? (
									<div className="space-y-1.5">
										<div className="flex items-center gap-2 font-medium text-xs">
											<RefreshCwIcon className="size-3.5 animate-spin text-primary" />
											Aplicando actualización y reiniciando Rutiva…
										</div>
										<Progress className="h-2" value={100} />
									</div>
								) : null}

								{progress.phase === "failed" ? (
									<div className="rounded-lg border border-destructive/30 bg-destructive/10 px-3 py-2 text-destructive text-xs">
										{progress.message}
									</div>
								) : null}
							</div>
						) : (
							<div className="py-4 text-center text-muted-foreground text-sm">
								Ya tienes la versión más reciente instalada.
							</div>
						)}

						<DialogFooter className="flex-wrap gap-2">
							{info?.release_url ? (
								<a
									className="me-auto inline-flex items-center gap-1 text-muted-foreground text-xs underline-offset-4 hover:text-foreground hover:underline"
									href={info.release_url}
									rel="noreferrer"
									target="_blank"
								>
									<ExternalLinkIcon className="size-3.5" />
									Ver en GitHub
								</a>
							) : null}
							<Button
								disabled={busy}
								onClick={() => setDialogOpen(false)}
								variant="outline"
							>
								{info?.update_available ? "Más tarde" : "Cerrar"}
							</Button>
							{info?.update_available && info.download_url ? (
								<Button disabled={busy} onClick={() => void startInstall()}>
									<ArrowDownToLineIcon />
									{progress.phase === "downloading"
										? `Descargando (${progress.percent}%)…`
										: progress.phase === "installing"
											? "Instalando…"
											: `Actualizar a v${info.latest_version}`}
								</Button>
							) : (
								<Button disabled={checking} onClick={() => void checkNow(false)}>
									<RefreshCwIcon className={checking ? "animate-spin" : ""} />
									{checking ? "Buscando…" : "Buscar ahora"}
								</Button>
							)}
						</DialogFooter>
					</DialogContent>
				</Dialog>
			) : null}
		</DesktopUpdaterContext.Provider>
	);
}

export function useDesktopUpdater(): DesktopUpdaterContextValue {
	const ctx = useContext(DesktopUpdaterContext);
	if (!ctx) {
		return {
			supported: false,
			currentVersion: null,
			info: null,
			checking: false,
			progress: { phase: "idle" },
			openDialog: () => {},
			checkNow: async () => {},
			startInstall: async () => {},
		};
	}
	return ctx;
}

/** Compact update button shown in the top bar ONLY when a newer desktop release exists. */
export function DesktopUpdateHeaderButton() {
	const { supported, info, progress, openDialog } = useDesktopUpdater();
	if (!supported || !info?.update_available) return null;

	const downloading = progress.phase === "downloading";
	const installing = progress.phase === "installing";

	return (
		<Button
			className="h-8 gap-1.5 text-xs"
			onClick={openDialog}
			size="sm"
			variant="default"
		>
			{downloading || installing ? (
				<RefreshCwIcon className="size-3.5 animate-spin" />
			) : (
				<ArrowDownToLineIcon className="size-3.5" />
			)}
			{downloading
				? `Actualizando ${progress.percent}%`
				: installing
					? "Instalando…"
					: `Actualizar v${info.latest_version}`}
		</Button>
	);
}

/** Version + manual update check trigger shown in the desktop sidebar footer. */
export function DesktopUpdateSidebarFooter() {
	const { supported, currentVersion, info, checking, checkNow, openDialog } =
		useDesktopUpdater();
	if (!supported) return null;

	if (info?.update_available) {
		return (
			<button
				className="mt-1.5 flex w-full items-center justify-between rounded-md border border-primary/30 bg-primary/10 px-2 py-1 text-left font-medium text-[11px] text-primary transition-colors hover:bg-primary/15"
				onClick={openDialog}
				type="button"
			>
				<span className="flex items-center gap-1.5">
					<ArrowDownToLineIcon className="size-3" />
					Actualizar a v{info.latest_version}
				</span>
			</button>
		);
	}

	return (
		<button
			className="mt-1 flex items-center gap-1.5 text-[10px] text-muted-foreground transition-colors hover:text-foreground disabled:opacity-50"
			disabled={checking}
			onClick={() => void checkNow(false)}
			type="button"
		>
			<RefreshCwIcon className={`size-2.5 ${checking ? "animate-spin" : ""}`} />
			{checking
				? "Buscando actualizaciones…"
				: `v${currentVersion ?? "1.1.0"} · Buscar actualizaciones`}
		</button>
	);
}
