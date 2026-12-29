import { useState } from "react";
import { MapPinIcon, ShieldCheckIcon } from "lucide-react";
import { DataCard } from "@/components/page-header";
import { PaginationFooter } from "@/components/pagination-footer";
import {
	MapLocationDialog,
	type Coords,
} from "@/components/platform/platform-shared";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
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
import {
	SECURITY_EVENT_LABEL,
	formatDateTime,
	formatInteger,
	formatSecurityDetail,
} from "@/lib/format";
import {
	platformApi,
	type CompanyOut,
	type PlatformSecurityCount,
	type PlatformSecurityEventItem,
} from "@/lib/platform";
import { useAsyncData } from "@/lib/use-async";

const ALL_TYPES = [
	"MOCK_GPS",
	"SPEED_ANOMALY",
	"TIMESTAMP_SKEW",
	"STALE_SCAN",
	"PIN_LOCKOUT",
	"DEVICE_LIMIT",
	"CROSS_TENANT",
	"MANIFEST_MISMATCH",
	"DUPLICATE_SCAN",
	"OTHER",
];

const ALL = "__all__";
const PAGE_SIZE = 50;

export function PlatformSecurity({
	companies,
	breakdown,
	onInspectCompany,
}: {
	companies: CompanyOut[];
	breakdown: PlatformSecurityCount[];
	onInspectCompany: (companyId: string) => void;
}) {
	const [companyFilter, setCompanyFilter] = useState(ALL);
	const [typeFilter, setTypeFilter] = useState(ALL);
	const [page, setPage] = useState(0);
	const [coords, setCoords] = useState<Coords | null>(null);

	const query = new URLSearchParams();
	query.set("limit", String(PAGE_SIZE));
	query.set("offset", String(page * PAGE_SIZE));
	if (companyFilter !== ALL) query.set("company_id", companyFilter);
	if (typeFilter !== ALL) query.set("event_type", typeFilter);

	const state = useAsyncData<PlatformSecurityEventItem[]>(
		() =>
			platformApi<PlatformSecurityEventItem[]>(
				`/api/v1/platform/security-events?${query.toString()}`,
			),
		[companyFilter, typeFilter, page],
	);

	const events = state.data ?? [];

	return (
		<div className="space-y-4">
			{breakdown.length > 0 ? (
				<div className="flex flex-wrap items-center gap-2 rounded-xl border bg-card p-3">
					<span className="text-muted-foreground text-xs uppercase tracking-wide">
						Últimos 30 días:
					</span>
					<button
						className={`rounded-full border px-2.5 py-1 text-xs transition-colors ${
							typeFilter === ALL
								? "border-primary bg-primary text-primary-foreground"
								: "bg-muted/50 hover:bg-muted"
						}`}
						onClick={() => {
							setTypeFilter(ALL);
							setPage(0);
						}}
						type="button"
					>
						Todos
					</button>
					{breakdown.map((item) => {
						const active = typeFilter === item.event_type;
						return (
							<button
								className={`inline-flex items-center gap-1.5 rounded-full border px-2.5 py-1 text-xs transition-colors ${
									active
										? "border-primary bg-primary text-primary-foreground"
										: "bg-muted/50 hover:bg-muted"
								}`}
								key={item.event_type}
								onClick={() => {
									setTypeFilter(active ? ALL : item.event_type);
									setPage(0);
								}}
								type="button"
							>
								<span>{SECURITY_EVENT_LABEL[item.event_type] ?? item.event_type}</span>
								<span className="font-mono font-semibold">{formatInteger(item.count)}</span>
							</button>
						);
					})}
				</div>
			) : null}

			<DataCard
				actions={
					<div className="flex flex-wrap items-center gap-2">
						<Select
							onValueChange={(val) => {
								setCompanyFilter(val);
								setPage(0);
							}}
							value={companyFilter}
						>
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
						<Select
							onValueChange={(val) => {
								setTypeFilter(val);
								setPage(0);
							}}
							value={typeFilter}
						>
							<SelectTrigger className="h-8 w-52">
								<SelectValue />
							</SelectTrigger>
							<SelectContent>
								<SelectItem value={ALL}>Todos los tipos</SelectItem>
								{ALL_TYPES.map((t) => (
									<SelectItem key={t} value={t}>
										{SECURITY_EVENT_LABEL[t] ?? t}
									</SelectItem>
								))}
							</SelectContent>
						</Select>
					</div>
				}
				title="Monitor global de seguridad y antifraude"
			>
				{state.error ? (
					<div className="p-4 text-destructive text-sm">{state.error}</div>
				) : (
					<div className="overflow-x-auto">
						<Table>
							<TableHeader>
								<TableRow>
									<TableHead className="ps-4">Fecha</TableHead>
									<TableHead>Empresa</TableHead>
									<TableHead>Tipo</TableHead>
									<TableHead>Usuario</TableHead>
									<TableHead>Dispositivo</TableHead>
									<TableHead>Ubicación</TableHead>
									<TableHead className="pe-4">Detalle</TableHead>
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
								) : events.length === 0 ? (
									<TableRow>
										<TableCell
											className="py-10 text-center text-muted-foreground"
											colSpan={7}
										>
											<div className="flex flex-col items-center gap-2">
												<ShieldCheckIcon className="size-6 text-emerald-600/70" />
												<span>
													{page > 0
														? `No hay más eventos en la página ${page + 1}.`
														: "Sin eventos de seguridad para los filtros seleccionados."}
												</span>
											</div>
										</TableCell>
									</TableRow>
								) : (
									events.map((ev) => {
										const detail = formatSecurityDetail(ev.event_type, ev.detail);
										return (
											<TableRow key={ev.id}>
												<TableCell className="ps-4 whitespace-nowrap text-muted-foreground text-xs">
													{formatDateTime(ev.created_at)}
												</TableCell>
												<TableCell>
													<button
														className="text-left text-sm hover:text-primary hover:underline"
														onClick={() => onInspectCompany(ev.company_id)}
														type="button"
													>
														{ev.company_name}
													</button>
												</TableCell>
												<TableCell>
													<Badge variant="secondary">
														{SECURITY_EVENT_LABEL[ev.event_type] ?? ev.event_type}
													</Badge>
												</TableCell>
												<TableCell className="text-xs">
													{ev.user?.full_name ?? (
														<span className="text-muted-foreground">—</span>
													)}
												</TableCell>
												<TableCell className="font-mono text-xs">
													{ev.device_uuid ? `${ev.device_uuid.slice(0, 14)}…` : "—"}
												</TableCell>
												<TableCell>
													{ev.latitude != null && ev.longitude != null ? (
														<Button
															onClick={() =>
																setCoords({
																	latitude: ev.latitude as number,
																	longitude: ev.longitude as number,
																})
															}
															size="sm"
															variant="ghost"
														>
															<MapPinIcon />
															Ver
														</Button>
													) : (
														<span className="text-muted-foreground">—</span>
													)}
												</TableCell>
												<TableCell className="pe-4 max-w-[280px]">
													<span
														className="block truncate text-muted-foreground text-xs"
														title={detail}
													>
														{detail}
													</span>
												</TableCell>
											</TableRow>
										);
									})
								)}
							</TableBody>
						</Table>
					</div>
				)}
				<PaginationFooter
					count={events.length}
					noun="evento(s)"
					onNext={() => setPage((p) => p + 1)}
					onPrevious={() => setPage((p) => Math.max(0, p - 1))}
					page={page}
					pageSize={PAGE_SIZE}
				/>
			</DataCard>

			<MapLocationDialog coords={coords} onClose={() => setCoords(null)} />
		</div>
	);
}
