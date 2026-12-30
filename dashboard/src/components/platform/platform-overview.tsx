import { useMemo } from "react";
import {
	ActivityIcon,
	ArrowRightIcon,
	BuildingIcon,
	DatabaseIcon,
	HardDriveIcon,
	PackageCheckIcon,
	RouteIcon,
	ServerIcon,
	ShieldAlertIcon,
	SmartphoneIcon,
	TriangleAlertIcon,
	TruckIcon,
} from "lucide-react";
import { Bar, BarChart, CartesianGrid, XAxis, YAxis } from "recharts";
import { DataCard } from "@/components/page-header";
import { DaysCell, HealthBadge, KpiCard } from "@/components/platform/platform-shared";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import {
	type ChartConfig,
	ChartContainer,
	ChartTooltip,
	ChartTooltipContent,
} from "@/components/ui/chart";
import { Progress } from "@/components/ui/progress";
import {
	SECURITY_EVENT_LABEL,
	formatDayMonth,
	formatInteger,
	formatRelative,
} from "@/lib/format";
import {
	companyHealth,
	daysUntil,
	EXPIRING_DAYS,
	formatBytes,
	type CompanyHealth,
	type CompanyOut,
	type PlatformOverviewOut,
} from "@/lib/platform";

const activityChartConfig = {
	deliveries: { label: "Entregas", color: "#10b981" },
	rejections: { label: "Rechazos", color: "#f43f5e" },
	loads: { label: "Cargas", color: "#94a3b8" },
} satisfies ChartConfig;

export type PlatformSection =
	| "overview"
	| "registrations"
	| "companies"
	| "users"
	| "devices"
	| "security"
	| "system";

export function PlatformOverview({
	overview,
	companies,
	onNavigate,
	onFilterCompanies,
	onInspectCompany,
}: {
	overview: PlatformOverviewOut;
	companies: CompanyOut[];
	onNavigate: (section: PlatformSection) => void;
	onFilterCompanies: (health: "ALL" | CompanyHealth) => void;
	onInspectCompany: (companyId: string) => void;
}) {
	const healthStats = useMemo(() => {
		const counts: Record<CompanyHealth, number> = {
			OPERATIVA: 0,
			POR_VENCER: 0,
			VENCIDA: 0,
			SUSPENDIDA: 0,
			INACTIVA: 0,
		};
		for (const c of companies) {
			counts[companyHealth(c)] += 1;
		}
		return counts;
	}, [companies]);

	const attentionList = useMemo(() => {
		return companies
			.filter((c) => {
				const h = companyHealth(c);
				const fleetPct = (c.trucks_count / Math.max(1, c.max_trucks)) * 100;
				const devPct = (c.active_devices / Math.max(1, c.max_trucks)) * 100;
				return h !== "OPERATIVA" || fleetPct >= 85 || devPct >= 85;
			})
			.sort((a, b) => daysUntil(a.expiration_date) - daysUntil(b.expiration_date))
			.slice(0, 6);
	}, [companies]);

	const totals = overview.totals;
	const fleetUtilPct =
		totals.max_trucks_capacity > 0
			? Math.min(100, Math.round((totals.trucks / totals.max_trucks_capacity) * 100))
			: 0;
	const deliveryRate =
		totals.deliveries_7d + totals.rejections_7d > 0
			? Math.round(
					(totals.deliveries_7d / (totals.deliveries_7d + totals.rejections_7d)) * 100,
				)
			: 100;

	const sum14d = useMemo(
		() =>
			overview.daily_activity.reduce(
				(acc, p) => ({
					deliveries: acc.deliveries + p.deliveries,
					rejections: acc.rejections + p.rejections,
					loads: acc.loads + p.loads,
				}),
				{ deliveries: 0, rejections: 0, loads: 0 },
			),
		[overview.daily_activity],
	);

	const totalHealth = Math.max(1, companies.length);
	const healthBars: Array<{
		key: CompanyHealth;
		label: string;
		count: number;
		barClass: string;
	}> = [
		{
			key: "OPERATIVA",
			label: "Operativas",
			count: healthStats.OPERATIVA,
			barClass: "bg-emerald-500",
		},
		{
			key: "POR_VENCER",
			label: `Por vencer (≤${EXPIRING_DAYS}d)`,
			count: healthStats.POR_VENCER,
			barClass: "bg-amber-500",
		},
		{
			key: "VENCIDA",
			label: "Vencidas",
			count: healthStats.VENCIDA,
			barClass: "bg-destructive",
		},
		{
			key: "SUSPENDIDA",
			label: "Suspendidas",
			count: healthStats.SUSPENDIDA,
			barClass: "bg-orange-500",
		},
		{
			key: "INACTIVA",
			label: "Deshabilitadas",
			count: healthStats.INACTIVA,
			barClass: "bg-muted-foreground/40",
		},
	];

	const urgentCount =
		healthStats.VENCIDA + healthStats.POR_VENCER + healthStats.SUSPENDIDA;

	return (
		<div className="space-y-4">
			{/* Top Executive KPI Strip */}
			<div className="grid gap-3 sm:grid-cols-2 lg:grid-cols-3 xl:grid-cols-6">
				<KpiCard
					hint={`${formatInteger(totals.users)} usuarios (${formatInteger(totals.active_users)} activos)`}
					icon={<BuildingIcon />}
					label="Empresas operativas"
					onClick={() => onFilterCompanies("ALL")}
					tone="ok"
					value={`${formatInteger(healthStats.OPERATIVA + healthStats.POR_VENCER)}/${formatInteger(totals.companies)}`}
				/>
				<KpiCard
					hint={`${fleetUtilPct}% de ${formatInteger(totals.max_trucks_capacity)} cupos`}
					icon={<TruckIcon />}
					label="Flota registrada"
					onClick={() => onFilterCompanies("ALL")}
					value={formatInteger(totals.trucks)}
				/>
				<KpiCard
					hint={`${formatInteger(totals.devices_total)} total · ${formatInteger(totals.devices_blocked)} bloq.`}
					icon={<SmartphoneIcon />}
					label="Dispositivos activos"
					onClick={() => onNavigate("devices")}
					tone={totals.devices_blocked > 0 ? "warn" : "plain"}
					value={formatInteger(totals.devices_active)}
				/>
				<KpiCard
					hint={`${formatInteger(totals.scans_today)} hoy · ${deliveryRate}% éxito`}
					icon={<PackageCheckIcon />}
					label="Entregas (7 días)"
					tone="ok"
					value={formatInteger(totals.deliveries_7d)}
				/>
				<KpiCard
					hint={`${formatInteger(totals.routes_in_progress)} en curso · ${formatInteger(totals.routes_total)} hist.`}
					icon={<RouteIcon />}
					label="Rutas hoy"
					value={formatInteger(totals.routes_today)}
				/>
				<KpiCard
					hint={`${formatInteger(totals.sync_batches_7d)} lotes offline (7d)`}
					icon={<ShieldAlertIcon />}
					label="Alertas seguridad (7d)"
					onClick={() => onNavigate("security")}
					tone={totals.security_events_7d > 0 ? "warn" : "plain"}
					value={formatInteger(totals.security_events_7d)}
				/>
			</div>

			{/* Actionable Alert Banner */}
			{urgentCount > 0 ? (
				<div className="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-amber-300/70 bg-amber-50/90 px-4 py-3 text-amber-950 text-sm dark:border-amber-800/60 dark:bg-amber-950/30 dark:text-amber-200">
					<div className="flex items-center gap-2.5">
						<TriangleAlertIcon className="size-4 shrink-0 text-amber-600 dark:text-amber-400" />
						<span>
							<strong>Atención comercial:</strong>{" "}
							{healthStats.VENCIDA > 0
								? `${formatInteger(healthStats.VENCIDA)} vencida(s)`
								: null}
							{healthStats.VENCIDA > 0 && healthStats.POR_VENCER > 0 ? " · " : null}
							{healthStats.POR_VENCER > 0
								? `${formatInteger(healthStats.POR_VENCER)} por vencer en ≤${EXPIRING_DAYS} días`
								: null}
							{(healthStats.VENCIDA > 0 || healthStats.POR_VENCER > 0) &&
							healthStats.SUSPENDIDA > 0
								? " · "
								: null}
							{healthStats.SUSPENDIDA > 0
								? `${formatInteger(healthStats.SUSPENDIDA)} suspendida(s)`
								: null}
							.
						</span>
					</div>
					<Button
						onClick={() =>
							onFilterCompanies(
								healthStats.VENCIDA > 0
									? "VENCIDA"
									: healthStats.POR_VENCER > 0
										? "POR_VENCER"
										: "SUSPENDIDA",
							)
						}
						size="sm"
						variant="outline"
					>
						Revisar cuentas
						<ArrowRightIcon />
					</Button>
				</div>
			) : null}

			{/* Analytics Row: 14-day Activity Chart + Account Health & Infrastructure */}
			<div className="grid gap-4 lg:grid-cols-12">
				<div className="lg:col-span-8">
					<DataCard
						actions={
							<div className="flex flex-wrap items-center gap-3 text-xs">
								<span className="flex items-center gap-1.5">
									<span className="size-2 rounded-full bg-emerald-500" />
									Entregas: <strong>{formatInteger(sum14d.deliveries)}</strong>
								</span>
								<span className="flex items-center gap-1.5">
									<span className="size-2 rounded-full bg-rose-500" />
									Rechazos: <strong>{formatInteger(sum14d.rejections)}</strong>
								</span>
								<span className="flex items-center gap-1.5">
									<span className="size-2 rounded-full bg-slate-400" />
									Cargas: <strong>{formatInteger(sum14d.loads)}</strong>
								</span>
							</div>
						}
						title="Actividad global de escaneos (14 días)"
					>
						<div className="p-4">
							<ChartContainer
								className="aspect-auto h-64 w-full"
								config={activityChartConfig}
							>
								<BarChart accessibilityLayer data={overview.daily_activity}>
									<CartesianGrid className="stroke-border" vertical={false} />
									<XAxis
										axisLine={false}
										dataKey="date"
										tickFormatter={(v) => formatDayMonth(String(v))}
										tickLine={false}
										tickMargin={8}
									/>
									<YAxis
										allowDecimals={false}
										axisLine={false}
										tickLine={false}
										width={32}
									/>
									<ChartTooltip content={<ChartTooltipContent />} cursor={false} />
									<Bar
										dataKey="deliveries"
										fill="var(--color-deliveries)"
										radius={[2, 2, 0, 0]}
										stackId="a"
									/>
									<Bar
										dataKey="rejections"
										fill="var(--color-rejections)"
										stackId="a"
									/>
									<Bar
										dataKey="loads"
										fill="var(--color-loads)"
										radius={[2, 2, 0, 0]}
										stackId="a"
									/>
								</BarChart>
							</ChartContainer>
						</div>
					</DataCard>
				</div>

				<div className="flex flex-col gap-4 lg:col-span-4">
					<DataCard title="Salud de suscripciones">
						<div className="space-y-3 p-4">
							{healthBars.map((item) => {
								const pct = Math.round((item.count / totalHealth) * 100);
								return (
									<button
										className="group block w-full space-y-1 text-left"
										key={item.key}
										onClick={() => onFilterCompanies(item.key)}
										type="button"
									>
										<div className="flex items-center justify-between text-xs">
											<span className="text-foreground/90 group-hover:text-primary">
												{item.label}
											</span>
											<span className="font-mono text-muted-foreground">
												{formatInteger(item.count)} ({pct}%)
											</span>
										</div>
										<div className="h-1.5 w-full overflow-hidden rounded-full bg-muted">
											<div
												className={`h-full rounded-full transition-all ${item.barClass}`}
												style={{ width: `${pct}%` }}
											/>
										</div>
									</button>
								);
							})}
						</div>
					</DataCard>

					<DataCard
						actions={
							<Button
								className="h-7 text-xs"
								onClick={() => onNavigate("system")}
								size="sm"
								variant="ghost"
							>
								Diagnóstico
								<ArrowRightIcon />
							</Button>
						}
						title="Infraestructura"
					>
						<div className="grid grid-cols-2 gap-2.5 p-3.5 text-xs">
							<div className="rounded-lg border bg-muted/20 p-2.5">
								<div className="flex items-center gap-1.5 text-muted-foreground">
									<DatabaseIcon className="size-3.5" />
									Base de datos
								</div>
								<div className="mt-1 flex items-center gap-1.5 font-medium uppercase">
									<span
										className={`size-2 rounded-full ${
											overview.system.database_ok ? "bg-emerald-500" : "bg-destructive"
										}`}
									/>
									{overview.system.database_engine}
								</div>
							</div>
							<div className="rounded-lg border bg-muted/20 p-2.5">
								<div className="flex items-center gap-1.5 text-muted-foreground">
									<ServerIcon className="size-3.5" />
									Caché / Rate-limit
								</div>
								<div className="mt-1 font-medium capitalize">
									{overview.system.cache_backend}
								</div>
							</div>
							<div className="rounded-lg border bg-muted/20 p-2.5">
								<div className="flex items-center gap-1.5 text-muted-foreground">
									<HardDriveIcon className="size-3.5" />
									POD Almacenado
								</div>
								<div className="mt-1 font-medium">
									{formatBytes(totals.pod_storage_bytes)}
								</div>
							</div>
							<div className="rounded-lg border bg-muted/20 p-2.5">
								<div className="flex items-center gap-1.5 text-muted-foreground">
									<ActivityIcon className="size-3.5" />
									API / Entorno
								</div>
								<div className="mt-1 truncate font-medium">
									v{overview.system.version} · {overview.system.environment}
								</div>
							</div>
						</div>
					</DataCard>
				</div>
			</div>

			{/* Operational Intelligence Row: Top Companies + Attention & Security Breakdown */}
			<div className="grid gap-4 lg:grid-cols-12">
				<div className="lg:col-span-7">
					<DataCard
						actions={
							<Button
								className="h-7 text-xs"
								onClick={() => onFilterCompanies("ALL")}
								size="sm"
								variant="ghost"
							>
								Ver todas ({formatInteger(companies.length)})
								<ArrowRightIcon />
							</Button>
						}
						title="Empresas con mayor actividad (7 días)"
					>
						<div className="divide-y">
							{overview.top_companies.length === 0 ? (
								<div className="p-8 text-center text-muted-foreground text-sm">
									Todavía no hay empresas registradas.
								</div>
							) : (
								overview.top_companies.map((c) => {
									const pct = Math.min(
										100,
										Math.round((c.trucks_count / Math.max(1, c.max_trucks)) * 100),
									);
									return (
										<button
											className="flex w-full flex-wrap items-center justify-between gap-3 px-4 py-3 text-left transition-colors hover:bg-muted/40"
											key={c.id}
											onClick={() => onInspectCompany(c.id)}
											type="button"
										>
											<div className="min-w-0 flex-1">
												<div className="truncate font-medium text-sm">{c.name}</div>
												<div className="text-muted-foreground text-xs">
													RIF {c.tax_id} · Última actividad:{" "}
													{formatRelative(c.last_activity_at)}
												</div>
											</div>
											<div className="w-32 space-y-1">
												<div className="flex justify-between text-[11px] text-muted-foreground">
													<span>Flota</span>
													<span className="font-mono">
														{c.trucks_count}/{c.max_trucks}
													</span>
												</div>
												<Progress className="h-1.5" value={pct} />
											</div>
											<div className="text-right">
												<div className="font-mono font-semibold text-sm">
													{formatInteger(c.scans_7d)} esc.
												</div>
												<div className="text-muted-foreground text-xs">
													{formatInteger(c.routes_today)} rutas hoy ·{" "}
													{formatInteger(c.active_devices)} disp.
												</div>
											</div>
										</button>
									);
								})
							)}
						</div>
					</DataCard>
				</div>

				<div className="flex flex-col gap-4 lg:col-span-5">
					<DataCard title="Cuentas que requieren atención">
						<div className="divide-y">
							{attentionList.length === 0 ? (
								<div className="p-6 text-center text-muted-foreground text-xs">
									Todas las cuentas están operativas, vigentes y con cupo holgado.
								</div>
							) : (
								attentionList.map((company) => (
									<button
										className="flex w-full items-center justify-between gap-2 px-4 py-2.5 text-left transition-colors hover:bg-muted/40"
										key={company.id}
										onClick={() => onInspectCompany(company.id)}
										type="button"
									>
										<div className="min-w-0">
											<div className="truncate font-medium text-sm">{company.name}</div>
											<div className="text-xs">
												<DaysCell company={company} /> ·{" "}
												<span className="text-muted-foreground">
													{company.trucks_count}/{company.max_trucks} camiones
												</span>
											</div>
										</div>
										<HealthBadge company={company} />
									</button>
								))
							)}
						</div>
					</DataCard>

					<DataCard
						actions={
							<Button
								className="h-7 text-xs"
								onClick={() => onNavigate("security")}
								size="sm"
								variant="ghost"
							>
								Ver auditoría
								<ArrowRightIcon />
							</Button>
						}
						title="Señales antifraude (30 días)"
					>
						<div className="p-4">
							{overview.security_breakdown.length === 0 ? (
								<p className="text-center text-muted-foreground text-xs">
									Sin eventos de seguridad en los últimos 30 días.
								</p>
							) : (
								<div className="flex flex-wrap gap-2">
									{overview.security_breakdown.map((item) => (
										<Badge
											className="gap-1.5 px-2.5 py-1 text-xs"
											key={item.event_type}
											variant="secondary"
										>
											<span>
												{SECURITY_EVENT_LABEL[item.event_type] ?? item.event_type}
											</span>
											<span className="rounded bg-background/80 px-1.5 py-0.5 font-mono font-semibold text-[11px]">
												{formatInteger(item.count)}
											</span>
										</Badge>
									))}
								</div>
							)}
						</div>
					</DataCard>
				</div>
			</div>
		</div>
	);
}
