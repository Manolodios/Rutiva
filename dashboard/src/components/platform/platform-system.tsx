import { useState, type FormEvent } from "react";
import {
	ClockIcon,
	DatabaseIcon,
	DownloadIcon,
	FileTextIcon,
	HardDriveIcon,
	KeyRoundIcon,
	LockOpenIcon,
	ServerIcon,
	ShieldCheckIcon,
	Trash2Icon,
} from "lucide-react";
import { toast } from "sonner";
import { DataCard } from "@/components/page-header";
import { KpiCard } from "@/components/platform/platform-shared";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import {
	Select,
	SelectContent,
	SelectItem,
	SelectTrigger,
	SelectValue,
} from "@/components/ui/select";
import { formatDateTime, formatInteger } from "@/lib/format";
import { errorMessage } from "@/lib/mutate";
import {
	exportCompaniesCsv,
	formatBytes,
	platformApi,
	type CompanyOut,
	type PlatformOverviewOut,
	type PurgeTokensOut,
} from "@/lib/platform";

export function PlatformSystem({
	overview,
	companies,
	onReload,
}: {
	overview: PlatformOverviewOut;
	companies: CompanyOut[];
	onReload: () => void;
}) {
	const [scope, setScope] = useState("pin-login");
	const [unlockKey, setUnlockKey] = useState("");
	const [unlocking, setUnlocking] = useState(false);
	const [purging, setPurging] = useState(false);

	const { system, totals } = overview;

	async function handleUnlock(e: FormEvent) {
		e.preventDefault();
		const target = unlockKey.trim();
		if (!target) {
			toast.error("Ingrese la cédula o dirección IP a desbloquear");
			return;
		}
		setUnlocking(true);
		try {
			await platformApi("/api/v1/platform/maintenance/unlock-rate-limit", {
				method: "POST",
				body: { scope, key: target },
			});
			toast.success(`Bloqueo limpiado para ${target}`);
			setUnlockKey("");
		} catch (err) {
			toast.error(errorMessage(err));
		} finally {
			setUnlocking(false);
		}
	}

	async function handlePurgeTokens() {
		setPurging(true);
		try {
			const res = await platformApi<PurgeTokensOut>(
				"/api/v1/platform/maintenance/purge-revoked-tokens",
				{ method: "POST" },
			);
			toast.success(
				`Purga completada: ${formatInteger(res.purged)} token(s) expirado(s) eliminados (${formatInteger(res.remaining)} vigentes)`,
			);
			onReload();
		} catch (err) {
			toast.error(errorMessage(err));
		} finally {
			setPurging(false);
		}
	}

	function downloadDiagnosticJson() {
		const snapshot = {
			exported_at: new Date().toISOString(),
			overview,
			companies,
		};
		const blob = new Blob([JSON.stringify(snapshot, null, 2)], {
			type: "application/json;charset=utf-8;",
		});
		const url = URL.createObjectURL(blob);
		const a = document.createElement("a");
		a.href = url;
		a.download = `rutiva-platform-snapshot-${new Date().toISOString().slice(0, 10)}.json`;
		document.body.appendChild(a);
		a.click();
		document.body.removeChild(a);
		URL.revokeObjectURL(url);
		toast.success("Instantánea JSON descargada");
	}

	return (
		<div className="space-y-4">
			<div className="grid gap-3 sm:grid-cols-2 lg:grid-cols-4">
				<KpiCard
					hint={system.database_ok ? "Conexión saludable" : "Degradada"}
					icon={<DatabaseIcon />}
					label="Base de datos"
					tone={system.database_ok ? "ok" : "bad"}
					value={system.database_engine.toUpperCase()}
				/>
				<KpiCard
					hint="rate-limiting y tokens"
					icon={<ServerIcon />}
					label="Motor de caché"
					value={system.cache_backend === "redis" ? "Redis" : "Memoria"}
				/>
				<KpiCard
					hint={`${formatInteger(totals.pod_files_count)} firmas y fotos`}
					icon={<HardDriveIcon />}
					label="Almacenamiento POD"
					value={formatBytes(totals.pod_storage_bytes)}
				/>
				<KpiCard
					hint="en lista de revocación JWT"
					icon={<KeyRoundIcon />}
					label="Tokens revocados"
					value={formatInteger(system.revoked_tokens_count)}
				/>
			</div>

			<div className="grid gap-4 lg:grid-cols-2">
				{/* Operational Diagnostics */}
				<DataCard title="Configuración y estado del servidor">
					<div className="divide-y text-sm">
						<div className="flex items-center justify-between px-4 py-2.5">
							<span className="text-muted-foreground">Versión de Rutiva API</span>
							<span className="font-mono font-medium">v{system.version}</span>
						</div>
						<div className="flex items-center justify-between px-4 py-2.5">
							<span className="text-muted-foreground">Entorno</span>
							<Badge variant={system.environment === "production" ? "default" : "secondary"}>
								{system.environment}
							</Badge>
						</div>
						<div className="flex items-center justify-between px-4 py-2.5">
							<span className="text-muted-foreground">Zona horaria de reportes</span>
							<span className="font-mono text-xs">{system.report_timezone}</span>
						</div>
						<div className="flex items-center justify-between px-4 py-2.5">
							<span className="text-muted-foreground">TTL de dispositivos activos</span>
							<span className="font-mono text-xs">{system.device_ttl_days} días</span>
						</div>
						<div className="flex items-center justify-between px-4 py-2.5">
							<span className="text-muted-foreground">Límite de carga (POD / CSV)</span>
							<span className="font-mono text-xs">{system.max_upload_mb} MB</span>
						</div>
						<div className="flex items-center justify-between px-4 py-2.5">
							<span className="text-muted-foreground">Modo demo / solo lectura</span>
							<div className="flex gap-1.5">
								<Badge variant="outline">
									Seed demo: {system.seed_demo_data ? "Sí" : "No"}
								</Badge>
								<Badge variant="outline">
									Solo lectura: {system.demo_read_only ? "Sí" : "No"}
								</Badge>
							</div>
						</div>
						<div className="flex items-center justify-between px-4 py-2.5">
							<span className="flex items-center gap-1.5 text-muted-foreground">
								<ClockIcon className="size-3.5" />
								Hora del servidor (UTC)
							</span>
							<span className="font-mono text-xs">
								{formatDateTime(system.server_time_utc)}
							</span>
						</div>
					</div>
				</DataCard>

				{/* Support & Maintenance Tools */}
				<div className="space-y-4">
					<DataCard title="Desbloqueo rápido de accesos (Rate Limit)">
						<form className="space-y-3 p-4" onSubmit={(e) => void handleUnlock(e)}>
							<p className="text-muted-foreground text-xs">
								Si un conductor o administrador bloqueó su cuenta tras 5 intentos fallidos de PIN,
								o una oficina alcanzó el límite de intentos por IP, límpielo al instante aquí.
							</p>
							<div className="grid gap-3 sm:grid-cols-2">
								<div className="grid gap-1.5">
									<Label htmlFor="ul-scope">Tipo de bloqueo</Label>
									<Select onValueChange={setScope} value={scope}>
										<SelectTrigger className="w-full" id="ul-scope">
											<SelectValue />
										</SelectTrigger>
										<SelectContent>
											<SelectItem value="pin-login">PIN de usuario (cédula)</SelectItem>
											<SelectItem value="login-ip">IP de inicio de sesión</SelectItem>
											<SelectItem value="platform-key">IP de clave plataforma</SelectItem>
										</SelectContent>
									</Select>
								</div>
								<div className="grid gap-1.5">
									<Label htmlFor="ul-key">
										{scope === "pin-login" ? "Cédula" : "Dirección IP"}
									</Label>
									<Input
										id="ul-key"
										onChange={(e) => setUnlockKey(e.target.value)}
										placeholder={scope === "pin-login" ? "Ej. 12345678" : "Ej. 190.72.14.8"}
										value={unlockKey}
									/>
								</div>
							</div>
							<Button disabled={unlocking} size="sm" type="submit">
								<LockOpenIcon />
								{unlocking ? "Desbloqueando…" : "Limpiar bloqueo"}
							</Button>
						</form>
					</DataCard>

					<DataCard title="Mantenimiento y respaldos de plataforma">
						<div className="space-y-3 p-4">
							<div className="flex flex-wrap items-center justify-between gap-2 rounded-lg border p-3">
								<div>
									<div className="font-medium text-sm">Purgar tokens JWT revocados</div>
									<div className="text-muted-foreground text-xs">
										Elimina entradas vencidas de <code className="font-mono">revoked_tokens</code>.
									</div>
								</div>
								<Button
									disabled={purging}
									onClick={() => void handlePurgeTokens()}
									size="sm"
									variant="outline"
								>
									<Trash2Icon />
									{purging ? "Purgando…" : "Purgar expirados"}
								</Button>
							</div>

							<div className="flex flex-wrap items-center justify-between gap-2 rounded-lg border p-3">
								<div>
									<div className="font-medium text-sm">Exportar inventario y telemetría</div>
									<div className="text-muted-foreground text-xs">
										Descargue el padrón de cuentas en CSV o la instantánea técnica en JSON.
									</div>
								</div>
								<div className="flex flex-wrap gap-1.5">
									<Button
										onClick={() => exportCompaniesCsv(companies)}
										size="sm"
										variant="outline"
									>
										<DownloadIcon />
										CSV cuentas
									</Button>
									<Button
										onClick={downloadDiagnosticJson}
										size="sm"
										variant="outline"
									>
										<FileTextIcon />
										Snapshot JSON
									</Button>
								</div>
							</div>

							<div className="flex items-center gap-2 text-muted-foreground text-xs">
								<ShieldCheckIcon className="size-4 text-emerald-600" />
								Endpoint público de salud:{" "}
								<a
									className="font-mono text-primary underline underline-offset-4"
									href="/health"
									rel="noreferrer"
									target="_blank"
								>
									/health
								</a>
							</div>
						</div>
					</DataCard>
				</div>
			</div>
		</div>
	);
}
