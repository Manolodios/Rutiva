import { useMemo, useState } from "react";
import {
	BanIcon,
	CheckCircle2Icon,
	ClockIcon,
	LockOpenIcon,
	SearchIcon,
	SmartphoneIcon,
	Trash2Icon,
} from "lucide-react";
import { toast } from "sonner";
import { DataCard } from "@/components/page-header";
import { CopyInline, KpiCard } from "@/components/platform/platform-shared";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import {
	Select,
	SelectContent,
	SelectItem,
	SelectTrigger,
	SelectValue,
} from "@/components/ui/select";
import { Skeleton } from "@/components/ui/skeleton";
import {
	Table,
	TableBody,
	TableCell,
	TableHead,
	TableHeader,
	TableRow,
} from "@/components/ui/table";
import { formatDateTime, formatInteger, formatRelative } from "@/lib/format";
import { errorMessage } from "@/lib/mutate";
import {
	platformApi,
	type CompanyOut,
	type PlatformDeviceItem,
} from "@/lib/platform";
import { useAsyncData } from "@/lib/use-async";

const ALL = "__all__";

export function PlatformDevices({
	companies,
	deviceTtlDays,
	onInspectCompany,
	onGlobalReload,
}: {
	companies: CompanyOut[];
	deviceTtlDays: number;
	onInspectCompany: (companyId: string) => void;
	onGlobalReload: () => void;
}) {
	const [companyFilter, setCompanyFilter] = useState(ALL);
	const [statusFilter, setStatusFilter] = useState("all");
	const [search, setSearch] = useState("");
	const [busyId, setBusyId] = useState<string | null>(null);

	const query = new URLSearchParams();
	if (companyFilter !== ALL) query.set("company_id", companyFilter);
	if (statusFilter !== "all") query.set("status", statusFilter);
	if (search.trim()) query.set("search", search.trim());

	const state = useAsyncData<PlatformDeviceItem[]>(
		() => platformApi<PlatformDeviceItem[]>(`/api/v1/platform/devices?${query.toString()}`),
		[companyFilter, statusFilter, search],
	);

	const devices = state.data ?? [];

	const counters = useMemo(() => {
		let active = 0;
		let blocked = 0;
		let stale = 0;
		for (const d of devices) {
			if (!d.is_active) blocked += 1;
			else if (d.is_within_ttl) active += 1;
			else stale += 1;
		}
		return { total: devices.length, active, blocked, stale };
	}, [devices]);

	async function runAction(
		dev: PlatformDeviceItem,
		action: "release" | "block" | "unblock",
	) {
		setBusyId(dev.id);
		try {
			if (action === "release") {
				await platformApi(
					`/api/v1/platform/companies/${dev.company_id}/devices/${dev.id}`,
					{ method: "DELETE" },
				);
				toast.success("Ranura de dispositivo liberada");
			} else if (action === "block") {
				await platformApi(
					`/api/v1/platform/companies/${dev.company_id}/devices/${dev.id}/block`,
					{ method: "POST" },
				);
				toast.success("Dispositivo bloqueado permanentemente");
			} else {
				await platformApi(
					`/api/v1/platform/companies/${dev.company_id}/devices/${dev.id}/unblock`,
					{ method: "POST" },
				);
				toast.success("Dispositivo desbloqueado");
			}
			state.reload();
			onGlobalReload();
		} catch (err) {
			toast.error(errorMessage(err));
		} finally {
			setBusyId(null);
		}
	}

	return (
		<div className="space-y-4">
			<div className="grid gap-3 sm:grid-cols-2 lg:grid-cols-4">
				<KpiCard
					hint="según filtros actuales"
					icon={<SmartphoneIcon />}
					label="Dispositivos listados"
					value={formatInteger(counters.total)}
				/>
				<KpiCard
					hint={`latido en los últimos ${deviceTtlDays} días`}
					icon={<CheckCircle2Icon />}
					label="Activos (en TTL)"
					tone="ok"
					value={formatInteger(counters.active)}
				/>
				<KpiCard
					hint="ranura liberada por inactividad"
					icon={<ClockIcon />}
					label="Inactivos (>TTL)"
					value={formatInteger(counters.stale)}
				/>
				<KpiCard
					hint="lista negra permanente"
					icon={<BanIcon />}
					label="Bloqueados"
					tone={counters.blocked > 0 ? "bad" : "plain"}
					value={formatInteger(counters.blocked)}
				/>
			</div>

			<DataCard
				actions={
					<div className="flex flex-wrap items-center gap-2">
						<div className="relative">
							<Input
								className="h-8 w-56 ps-8"
								onChange={(e) => setSearch(e.target.value)}
								placeholder="Buscar UUID, usuario o empresa"
								value={search}
							/>
							<SearchIcon className="absolute start-2.5 top-2 size-3.5 text-muted-foreground" />
						</div>
						<Select onValueChange={setCompanyFilter} value={companyFilter}>
							<SelectTrigger className="h-8 w-48">
								<SelectValue />
							</SelectTrigger>
							<SelectContent>
								<SelectItem value={ALL}>Todas las empresas</SelectItem>
								{companies.map((c) => (
									<SelectItem key={c.id} value={c.id}>
										{c.name}
									</SelectItem>
								))}
							</SelectContent>
						</Select>
						<Select onValueChange={setStatusFilter} value={statusFilter}>
							<SelectTrigger className="h-8 w-36">
								<SelectValue />
							</SelectTrigger>
							<SelectContent>
								<SelectItem value="all">Todos</SelectItem>
								<SelectItem value="active">Activos (TTL)</SelectItem>
								<SelectItem value="blocked">Bloqueados</SelectItem>
							</SelectContent>
						</Select>
					</div>
				}
				title="Flota global de dispositivos móviles"
			>
				{state.error ? (
					<div className="p-4 text-destructive text-sm">{state.error}</div>
				) : (
					<div className="overflow-x-auto">
						<Table>
							<TableHeader>
								<TableRow>
									<TableHead className="ps-4">UUID</TableHead>
									<TableHead>Empresa</TableHead>
									<TableHead>Usuario</TableHead>
									<TableHead>Plataforma / Versión</TableHead>
									<TableHead>Último latido</TableHead>
									<TableHead>Estado</TableHead>
									<TableHead className="pe-4 text-right">Acciones</TableHead>
								</TableRow>
							</TableHeader>
							<TableBody>
								{state.loading && !state.data ? (
									Array.from({ length: 5 }, (_, i) => (
										<TableRow key={i}>
											<TableCell colSpan={7}>
												<Skeleton className="h-7 w-full" />
											</TableCell>
										</TableRow>
									))
								) : devices.length === 0 ? (
									<TableRow>
										<TableCell
											className="py-10 text-center text-muted-foreground"
											colSpan={7}
										>
											Sin dispositivos móviles que coincidan con el filtro.
										</TableCell>
									</TableRow>
								) : (
									devices.map((dev) => (
										<TableRow
											className={dev.is_active ? undefined : "opacity-65"}
											key={dev.id}
										>
											<TableCell className="ps-4 whitespace-nowrap">
												<CopyInline
													label="UUID"
													value={
														dev.device_uuid.length > 20
															? `${dev.device_uuid.slice(0, 20)}…`
															: dev.device_uuid
													}
												/>
											</TableCell>
											<TableCell>
												<button
													className="text-left text-sm hover:text-primary hover:underline"
													onClick={() => onInspectCompany(dev.company_id)}
													type="button"
												>
													{dev.company_name}
												</button>
											</TableCell>
											<TableCell>
												{dev.user ? (
													<div>
														<div className="text-sm">{dev.user.full_name}</div>
														<div className="font-mono text-muted-foreground text-xs">
															{dev.user.user_cedula}
														</div>
													</div>
												) : (
													<span className="text-muted-foreground">—</span>
												)}
											</TableCell>
											<TableCell className="text-xs">
												{dev.platform ?? "—"}
												{dev.app_version ? ` · v${dev.app_version}` : ""}
											</TableCell>
											<TableCell className="whitespace-nowrap text-xs">
												<div>{formatDateTime(dev.last_seen_at)}</div>
												<div className="text-muted-foreground">
													{formatRelative(dev.last_seen_at)}
												</div>
											</TableCell>
											<TableCell>
												{!dev.is_active ? (
													<Badge variant="destructive">Bloqueado</Badge>
												) : dev.is_within_ttl ? (
													<Badge className="border-transparent bg-emerald-100 text-emerald-800 dark:bg-emerald-950/50 dark:text-emerald-300">
														Activo
													</Badge>
												) : (
													<Badge variant="outline">Inactivo</Badge>
												)}
											</TableCell>
											<TableCell className="pe-4 text-right">
												<div className="flex justify-end gap-1">
													<Button
														disabled={busyId === dev.id}
														onClick={() => void runAction(dev, "release")}
														size="sm"
														variant="ghost"
													>
														<Trash2Icon />
														Liberar
													</Button>
													{dev.is_active ? (
														<Button
															className="text-destructive"
															disabled={busyId === dev.id}
															onClick={() => void runAction(dev, "block")}
															size="sm"
															variant="ghost"
														>
															<BanIcon />
															Bloquear
														</Button>
													) : (
														<Button
															disabled={busyId === dev.id}
															onClick={() => void runAction(dev, "unblock")}
															size="sm"
															variant="ghost"
														>
															<LockOpenIcon />
															Desbloquear
														</Button>
													)}
												</div>
											</TableCell>
										</TableRow>
									))
								)}
							</TableBody>
						</Table>
					</div>
				)}
			</DataCard>
		</div>
	);
}
