import { useMemo, useState } from "react";
import {
	BuildingIcon,
	CalendarPlusIcon,
	CirclePauseIcon,
	CirclePlayIcon,
	DownloadIcon,
	ExternalLinkIcon,
	EyeIcon,
	MoreHorizontalIcon,
	PencilIcon,
	RefreshCwIcon,
	SearchIcon,
	ShieldAlertIcon,
} from "lucide-react";
import { toast } from "sonner";
import { DataCard } from "@/components/page-header";
import {
	CopyInline,
	DaysCell,
	HEALTH_ORDER,
	HealthBadge,
} from "@/components/platform/platform-shared";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import {
	DropdownMenu,
	DropdownMenuContent,
	DropdownMenuItem,
	DropdownMenuSeparator,
	DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";
import { Input } from "@/components/ui/input";
import { Progress } from "@/components/ui/progress";
import {
	Select,
	SelectContent,
	SelectItem,
	SelectTrigger,
	SelectValue,
} from "@/components/ui/select";
import {
	Table,
	TableBody,
	TableCell,
	TableHead,
	TableHeader,
	TableRow,
} from "@/components/ui/table";
import { formatDate, formatInteger, formatRelative } from "@/lib/format";
import { errorMessage } from "@/lib/mutate";
import {
	addMonths,
	companyHealth,
	daysUntil,
	exportCompaniesCsv,
	platformApi,
	type BulkRenewResult,
	type CompanyHealth,
	type CompanyOut,
} from "@/lib/platform";

type SortMode = "urgency" | "activity" | "fleet" | "name" | "newest";

export function PlatformCompanies({
	companies,
	filter,
	onFilterChange,
	onInspect,
	onEdit,
	onImpersonate,
	onReload,
}: {
	companies: CompanyOut[];
	filter: "ALL" | CompanyHealth;
	onFilterChange: (next: "ALL" | CompanyHealth) => void;
	onInspect: (companyId: string) => void;
	onEdit: (company: CompanyOut) => void;
	onImpersonate: (company: CompanyOut) => Promise<void>;
	onReload: () => void;
}) {
	const [search, setSearch] = useState("");
	const [sort, setSort] = useState<SortMode>("urgency");
	const [selectedIds, setSelectedIds] = useState<Set<string>>(() => new Set());
	const [busyId, setBusyId] = useState<string | null>(null);
	const [bulkBusy, setBulkBusy] = useState(false);

	const visible = useMemo(() => {
		const term = search.trim().toLowerCase();
		return companies
			.filter((company) => {
				if (filter !== "ALL" && companyHealth(company) !== filter) return false;
				if (!term) return true;
				return (
					company.name.toLowerCase().includes(term) ||
					company.tax_id.toLowerCase().includes(term) ||
					company.license_key.toLowerCase().includes(term)
				);
			})
			.sort((a, b) => {
				if (sort === "activity") {
					return (b.scans_7d ?? 0) - (a.scans_7d ?? 0);
				}
				if (sort === "fleet") {
					return b.trucks_count - a.trucks_count || b.max_trucks - a.max_trucks;
				}
				if (sort === "name") {
					return a.name.localeCompare(b.name, "es");
				}
				if (sort === "newest") {
					return b.created_at.localeCompare(a.created_at);
				}
				return (
					HEALTH_ORDER[companyHealth(a)] - HEALTH_ORDER[companyHealth(b)] ||
					daysUntil(a.expiration_date) - daysUntil(b.expiration_date)
				);
			});
	}, [companies, filter, search, sort]);

	const visibleIds = useMemo(() => visible.map((c) => c.id), [visible]);
	const allVisibleSelected =
		visibleIds.length > 0 && visibleIds.every((id) => selectedIds.has(id));

	function toggleOne(id: string) {
		setSelectedIds((prev) => {
			const next = new Set(prev);
			if (next.has(id)) next.delete(id);
			else next.add(id);
			return next;
		});
	}

	function toggleAllVisible() {
		setSelectedIds((prev) => {
			const next = new Set(prev);
			if (allVisibleSelected) {
				for (const id of visibleIds) next.delete(id);
			} else {
				for (const id of visibleIds) next.add(id);
			}
			return next;
		});
	}

	async function quickRenew(company: CompanyOut, months: number) {
		setBusyId(company.id);
		try {
			await platformApi(`/api/v1/platform/companies/${company.id}/license`, {
				method: "PATCH",
				body: { expiration_date: addMonths(months, company.expiration_date) },
			});
			toast.success(`Licencia de ${company.name} renovada +${months} mes(es)`);
			onReload();
		} catch (err) {
			toast.error(errorMessage(err));
		} finally {
			setBusyId(null);
		}
	}

	async function toggleSuspend(company: CompanyOut) {
		setBusyId(company.id);
		const suspending = company.subscription_status === "ACTIVE";
		try {
			await platformApi(`/api/v1/platform/companies/${company.id}/license`, {
				method: "PATCH",
				body: suspending
					? { subscription_status: "SUSPENDED" }
					: { subscription_status: "ACTIVE", is_active: true },
			});
			toast.success(
				suspending
					? `${company.name} suspendida`
					: `${company.name} reactivada`,
			);
			onReload();
		} catch (err) {
			toast.error(errorMessage(err));
		} finally {
			setBusyId(null);
		}
	}

	async function rotateLicense(company: CompanyOut) {
		setBusyId(company.id);
		try {
			const updated = await platformApi<CompanyOut>(
				`/api/v1/platform/companies/${company.id}/rotate-license`,
				{ method: "POST" },
			);
			toast.success(`Nueva clave para ${company.name}: ${updated.license_key}`);
			onReload();
		} catch (err) {
			toast.error(errorMessage(err));
		} finally {
			setBusyId(null);
		}
	}

	async function bulkRenew(months: number) {
		const ids = Array.from(selectedIds);
		if (ids.length === 0) return;
		setBulkBusy(true);
		try {
			const res = await platformApi<BulkRenewResult>(
				"/api/v1/platform/companies/bulk-renew",
				{
					method: "POST",
					body: { company_ids: ids, months },
				},
			);
			toast.success(
				`${formatInteger(res.updated)} cuenta(s) renovada(s) +${months} mes(es)`,
			);
			setSelectedIds(new Set());
			onReload();
		} catch (err) {
			toast.error(errorMessage(err));
		} finally {
			setBulkBusy(false);
		}
	}

	const selectedCompanies = useMemo(
		() => companies.filter((c) => selectedIds.has(c.id)),
		[companies, selectedIds],
	);

	return (
		<div className="space-y-3">
			{selectedIds.size > 0 ? (
				<div className="flex flex-wrap items-center justify-between gap-2 rounded-xl border border-primary/30 bg-primary/5 px-4 py-2.5 text-sm">
					<div className="font-medium">
						{formatInteger(selectedIds.size)}{" "}
						{selectedIds.size === 1 ? "empresa seleccionada" : "empresas seleccionadas"}
					</div>
					<div className="flex flex-wrap items-center gap-1.5">
						<Button
							disabled={bulkBusy}
							onClick={() => void bulkRenew(1)}
							size="sm"
							variant="secondary"
						>
							<CalendarPlusIcon />
							+1 mes
						</Button>
						<Button
							disabled={bulkBusy}
							onClick={() => void bulkRenew(3)}
							size="sm"
							variant="secondary"
						>
							<CalendarPlusIcon />
							+3 meses
						</Button>
						<Button
							disabled={bulkBusy}
							onClick={() => void bulkRenew(12)}
							size="sm"
							variant="default"
						>
							<CalendarPlusIcon />
							+12 meses
						</Button>
						<Button
							onClick={() =>
								exportCompaniesCsv(selectedCompanies, "rutiva-empresas-seleccion")
							}
							size="sm"
							variant="outline"
						>
							<DownloadIcon />
							Exportar selección
						</Button>
						<Button
							onClick={() => setSelectedIds(new Set())}
							size="sm"
							variant="ghost"
						>
							Limpiar
						</Button>
					</div>
				</div>
			) : null}

			<DataCard
				actions={
					<div className="flex flex-wrap items-center gap-2">
						<div className="relative">
							<Input
								className="h-8 w-56 ps-8"
								onChange={(event) => setSearch(event.target.value)}
								placeholder="Buscar empresa, RIF o licencia"
								value={search}
							/>
							<SearchIcon className="absolute start-2.5 top-2 size-3.5 text-muted-foreground" />
						</div>
						<Select
							onValueChange={(value) =>
								onFilterChange(value as "ALL" | CompanyHealth)
							}
							value={filter}
						>
							<SelectTrigger className="h-8 w-40">
								<SelectValue />
							</SelectTrigger>
							<SelectContent>
								<SelectItem value="ALL">Todos los estados</SelectItem>
								<SelectItem value="OPERATIVA">Operativas</SelectItem>
								<SelectItem value="POR_VENCER">Por vencer</SelectItem>
								<SelectItem value="VENCIDA">Vencidas</SelectItem>
								<SelectItem value="SUSPENDIDA">Suspendidas</SelectItem>
								<SelectItem value="INACTIVA">Deshabilitadas</SelectItem>
							</SelectContent>
						</Select>
						<Select onValueChange={(v) => setSort(v as SortMode)} value={sort}>
							<SelectTrigger className="h-8 w-40">
								<SelectValue />
							</SelectTrigger>
							<SelectContent>
								<SelectItem value="urgency">Orden: Urgencia</SelectItem>
								<SelectItem value="activity">Orden: Actividad 7d</SelectItem>
								<SelectItem value="fleet">Orden: Flota</SelectItem>
								<SelectItem value="name">Orden: Nombre A-Z</SelectItem>
								<SelectItem value="newest">Orden: Más recientes</SelectItem>
							</SelectContent>
						</Select>
						<Button
							onClick={() => exportCompaniesCsv(visible)}
							size="sm"
							variant="outline"
						>
							<DownloadIcon />
							CSV
						</Button>
						<span className="text-muted-foreground text-xs">
							{formatInteger(visible.length)} de {formatInteger(companies.length)}
						</span>
					</div>
				}
				title="Directorio de cuentas"
			>
				<div className="overflow-x-auto">
					<Table>
						<TableHeader>
							<TableRow>
								<TableHead className="w-10 ps-4">
									<Checkbox
										aria-label="Seleccionar todas las cuentas visibles"
										checked={allVisibleSelected}
										onCheckedChange={() => toggleAllVisible()}
									/>
								</TableHead>
								<TableHead>Empresa</TableHead>
								<TableHead>Licencia</TableHead>
								<TableHead>Estado</TableHead>
								<TableHead>Vigencia</TableHead>
								<TableHead>Flota y cupos</TableHead>
								<TableHead>Actividad 7d</TableHead>
								<TableHead className="pe-4 text-right">Acciones</TableHead>
							</TableRow>
						</TableHeader>
						<TableBody>
							{visible.length === 0 ? (
								<TableRow>
									<TableCell
										className="py-10 text-center text-muted-foreground"
										colSpan={8}
									>
										<div className="flex flex-col items-center gap-2">
											<BuildingIcon className="size-6 opacity-40" />
											<span>
												{companies.length === 0
													? "Todavía no hay empresas registradas. Use “Nueva empresa” para crear la primera."
													: "Ninguna empresa coincide con el filtro."}
											</span>
										</div>
									</TableCell>
								</TableRow>
							) : (
								visible.map((company) => {
									const fleetPct = Math.min(
										100,
										Math.round(
											(company.trucks_count / Math.max(1, company.max_trucks)) * 100,
										),
									);
									const isBusy = busyId === company.id;
									return (
										<TableRow key={company.id}>
											<TableCell className="ps-4">
												<Checkbox
													aria-label={`Seleccionar ${company.name}`}
													checked={selectedIds.has(company.id)}
													onCheckedChange={() => toggleOne(company.id)}
												/>
											</TableCell>
											<TableCell>
												<button
													className="text-left hover:underline"
													onClick={() => onInspect(company.id)}
													type="button"
												>
													<div className="font-medium">{company.name}</div>
												</button>
												<div className="text-muted-foreground text-xs">
													RIF {company.tax_id} · {formatInteger(company.users_count)}{" "}
													usuarios
												</div>
											</TableCell>
											<TableCell className="whitespace-nowrap">
												<CopyInline label="Licencia" value={company.license_key} />
											</TableCell>
											<TableCell>
												<HealthBadge company={company} />
											</TableCell>
											<TableCell className="whitespace-nowrap text-xs">
												<div className="font-medium">
													{formatDate(company.expiration_date)}
												</div>
												<div>
													<DaysCell company={company} />
												</div>
											</TableCell>
											<TableCell className="min-w-[140px]">
												<div className="flex items-center justify-between text-xs">
													<span>
														{formatInteger(company.trucks_count)}/
														{formatInteger(company.max_trucks)} cam.
													</span>
													<span className="text-muted-foreground">
														{formatInteger(company.active_devices)} disp.
													</span>
												</div>
												<Progress className="mt-1 h-1.5" value={fleetPct} />
											</TableCell>
											<TableCell className="whitespace-nowrap text-xs">
												<div className="font-medium">
													{formatInteger(company.scans_7d ?? 0)} escaneos
													{(company.security_events_7d ?? 0) > 0 ? (
														<span className="ms-1.5 inline-flex items-center gap-0.5 text-amber-600">
															<ShieldAlertIcon className="size-3" />
															{company.security_events_7d}
														</span>
													) : null}
												</div>
												<div className="text-muted-foreground">
													{formatInteger(company.routes_today ?? 0)} rutas hoy ·{" "}
													{formatRelative(company.last_activity_at)}
												</div>
											</TableCell>
											<TableCell className="pe-4 text-right">
												<div className="flex justify-end gap-1">
													<Button
														onClick={() => onInspect(company.id)}
														size="sm"
														variant="ghost"
													>
														<EyeIcon />
														Inspeccionar
													</Button>
													<Button
														disabled={isBusy}
														onClick={() => void onImpersonate(company)}
														size="sm"
														title="Entrar al panel como administrador de esta empresa"
														variant="outline"
													>
														<ExternalLinkIcon />
														Entrar
													</Button>
													<DropdownMenu>
														<DropdownMenuTrigger asChild>
															<Button
																aria-label={`Más acciones para ${company.name}`}
																disabled={isBusy}
																size="icon"
																variant="ghost"
															>
																<MoreHorizontalIcon className="size-4" />
															</Button>
														</DropdownMenuTrigger>
														<DropdownMenuContent align="end" className="w-48">
															<DropdownMenuItem onClick={() => onEdit(company)}>
																<PencilIcon />
																Editar empresa / licencia
															</DropdownMenuItem>
															<DropdownMenuItem
																onClick={() => void quickRenew(company, 12)}
															>
																<CalendarPlusIcon />
																Renovar +12 meses
															</DropdownMenuItem>
															<DropdownMenuItem
																onClick={() => void quickRenew(company, 3)}
															>
																<CalendarPlusIcon />
																Renovar +3 meses
															</DropdownMenuItem>
															<DropdownMenuItem
																onClick={() => void quickRenew(company, 1)}
															>
																<CalendarPlusIcon />
																Renovar +1 mes
															</DropdownMenuItem>
															<DropdownMenuSeparator />
															<DropdownMenuItem
																onClick={() => void rotateLicense(company)}
															>
																<RefreshCwIcon />
																Rotar clave de licencia
															</DropdownMenuItem>
															<DropdownMenuItem
																onClick={() => void toggleSuspend(company)}
																variant={
																	company.subscription_status === "ACTIVE"
																		? "destructive"
																		: "default"
																}
															>
																{company.subscription_status === "ACTIVE" ? (
																	<>
																		<CirclePauseIcon />
																		Suspender cuenta
																	</>
																) : (
																	<>
																		<CirclePlayIcon />
																		Reactivar cuenta
																	</>
																)}
															</DropdownMenuItem>
														</DropdownMenuContent>
													</DropdownMenu>
												</div>
											</TableCell>
										</TableRow>
									);
								})
							)}
						</TableBody>
					</Table>
				</div>
			</DataCard>
		</div>
	);
}
