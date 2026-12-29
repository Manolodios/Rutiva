import { useState } from "react";
import {
	BanIcon,
	CalendarPlusIcon,
	CheckCircle2Icon,
	ExternalLinkIcon,
	HardDriveIcon,
	KeyRoundIcon,
	LockOpenIcon,
	PackageIcon,
	PencilIcon,
	PlusIcon,
	RouteIcon,
	ShieldAlertIcon,
	SmartphoneIcon,
	Trash2Icon,
	TruckIcon,
	UsersIcon,
} from "lucide-react";
import { toast } from "sonner";
import {
	CreateCompanyUserDialog,
	ResetPinDialog,
} from "@/components/platform/company-dialogs";
import { CopyInline, DaysCell, HealthBadge } from "@/components/platform/platform-shared";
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
import { Skeleton } from "@/components/ui/skeleton";
import {
	Table,
	TableBody,
	TableCell,
	TableHead,
	TableHeader,
	TableRow,
} from "@/components/ui/table";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import {
	ROLE_LABEL,
	ROUTE_STATUS_LABEL,
	SECURITY_EVENT_LABEL,
	formatDate,
	formatDateTime,
	formatInteger,
	formatRelative,
	formatSecurityDetail,
} from "@/lib/format";
import { errorMessage } from "@/lib/mutate";
import {
	addMonths,
	formatBytes,
	platformApi,
	type CompanyOut,
	type PlatformCompanyDetailOut,
} from "@/lib/platform";
import { useAsyncData } from "@/lib/use-async";

export function CompanyDetailDialog({
	companyId,
	onClose,
	onChanged,
	onEdit,
	onImpersonate,
}: {
	companyId: string | null;
	onClose: () => void;
	onChanged: () => void;
	onEdit: (company: CompanyOut) => void;
	onImpersonate: (company: CompanyOut, userId?: string) => Promise<void>;
}) {
	const state = useAsyncData<PlatformCompanyDetailOut | null>(
		async () => {
			if (!companyId) return null;
			return platformApi<PlatformCompanyDetailOut>(
				`/api/v1/platform/companies/${companyId}/detail`,
			);
		},
		[companyId],
	);

	const [busyKey, setBusyKey] = useState<string | null>(null);
	const [creatingUser, setCreatingUser] = useState(false);
	const [resetUser, setResetUser] = useState<{
		id: string;
		full_name: string;
		user_cedula: string;
	} | null>(null);

	const detail = state.data;
	const company = detail?.company ?? null;

	async function quickPatchCompany(body: Record<string, unknown>, successText: string) {
		if (!company) return;
		setBusyKey("company");
		try {
			await platformApi(`/api/v1/platform/companies/${company.id}`, {
				method: "PATCH",
				body,
			});
			toast.success(successText);
			state.reload();
			onChanged();
		} catch (err) {
			toast.error(errorMessage(err));
		} finally {
			setBusyKey(null);
		}
	}

	async function toggleUserActive(userId: string, nextActive: boolean) {
		setBusyKey(`user-${userId}`);
		try {
			await platformApi(`/api/v1/platform/users/${userId}`, {
				method: "PATCH",
				body: { is_active: nextActive },
			});
			toast.success(nextActive ? "Usuario activado" : "Usuario desactivado");
			state.reload();
			onChanged();
		} catch (err) {
			toast.error(errorMessage(err));
		} finally {
			setBusyKey(null);
		}
	}

	async function deviceAction(
		deviceId: string,
		action: "release" | "block" | "unblock",
	) {
		if (!company) return;
		setBusyKey(`dev-${deviceId}`);
		try {
			if (action === "release") {
				await platformApi(
					`/api/v1/platform/companies/${company.id}/devices/${deviceId}`,
					{ method: "DELETE" },
				);
				toast.success("Ranura de dispositivo liberada");
			} else if (action === "block") {
				await platformApi(
					`/api/v1/platform/companies/${company.id}/devices/${deviceId}/block`,
					{ method: "POST" },
				);
				toast.success("Dispositivo bloqueado");
			} else {
				await platformApi(
					`/api/v1/platform/companies/${company.id}/devices/${deviceId}/unblock`,
					{ method: "POST" },
				);
				toast.success("Dispositivo desbloqueado");
			}
			state.reload();
			onChanged();
		} catch (err) {
			toast.error(errorMessage(err));
		} finally {
			setBusyKey(null);
		}
	}

	const fleetPct = company
		? Math.min(100, Math.round((company.trucks_count / Math.max(1, company.max_trucks)) * 100))
		: 0;
	const devicesPct = company
		? Math.min(
				100,
				Math.round((company.active_devices / Math.max(1, company.max_trucks)) * 100),
			)
		: 0;

	return (
		<>
			<Dialog
				onOpenChange={(next) => (next ? undefined : onClose())}
				open={companyId !== null}
			>
				<DialogContent className="max-h-[90vh] overflow-y-auto sm:max-w-4xl">
					{state.loading && !detail ? (
						<div className="space-y-4 py-4">
							<Skeleton className="h-7 w-64" />
							<div className="grid gap-3 sm:grid-cols-4">
								{Array.from({ length: 4 }, (_, i) => (
									<Skeleton className="h-20 rounded-lg" key={i} />
								))}
							</div>
							<Skeleton className="h-56 w-full rounded-lg" />
						</div>
					) : state.error || !detail || !company ? (
						<div className="space-y-3 py-6 text-center">
							<p className="text-destructive text-sm">
								{state.error ?? "No se pudo cargar el detalle de la empresa."}
							</p>
							<Button onClick={state.reload} size="sm" variant="outline">
								Reintentar
							</Button>
						</div>
					) : (
						<>
							<DialogHeader>
								<div className="flex flex-wrap items-start justify-between gap-3 pr-6">
									<div>
										<div className="flex flex-wrap items-center gap-2">
											<DialogTitle className="text-lg">{company.name}</DialogTitle>
											<HealthBadge company={company} />
										</div>
										<DialogDescription className="mt-1 flex flex-wrap items-center gap-x-3 gap-y-1 text-xs">
											<span>RIF {company.tax_id}</span>
											<span>·</span>
											<CopyInline label="Licencia" value={company.license_key} />
											<span>·</span>
											<span>Creada {formatDate(company.created_at)}</span>
										</DialogDescription>
									</div>
									<div className="flex flex-wrap items-center gap-1.5">
										<Button
											disabled={busyKey !== null}
											onClick={() => void onImpersonate(company)}
											size="sm"
											variant="default"
										>
											<ExternalLinkIcon />
											Entrar al panel
										</Button>
										<Button
											onClick={() => {
												onClose();
												onEdit(company);
											}}
											size="sm"
											variant="outline"
										>
											<PencilIcon />
											Editar
										</Button>
									</div>
								</div>
							</DialogHeader>

							<Tabs className="mt-1" defaultValue="summary">
								<TabsList className="w-full justify-start overflow-x-auto">
									<TabsTrigger value="summary">Resumen</TabsTrigger>
									<TabsTrigger value="users">
										Usuarios ({detail.users.length})
									</TabsTrigger>
									<TabsTrigger value="fleet">
										Flota ({detail.trucks.length})
									</TabsTrigger>
									<TabsTrigger value="devices">
										Dispositivos ({detail.devices.length})
									</TabsTrigger>
									<TabsTrigger value="activity">
										Rutas y seguridad
									</TabsTrigger>
								</TabsList>

								{/* ----------------------- RESUMEN ----------------------- */}
								<TabsContent className="mt-4 space-y-4" value="summary">
									<div className="grid gap-3 sm:grid-cols-2 lg:grid-cols-4">
										<div className="rounded-lg border p-3">
											<div className="flex items-center justify-between text-muted-foreground text-xs">
												<span>Vigencia</span>
												<CalendarPlusIcon className="size-3.5" />
											</div>
											<div className="mt-1 font-semibold text-sm">
												{formatDate(company.expiration_date)}
											</div>
											<div className="text-xs">
												<DaysCell company={company} />
											</div>
										</div>
										<div className="rounded-lg border p-3">
											<div className="flex items-center justify-between text-muted-foreground text-xs">
												<span>Rutas</span>
												<RouteIcon className="size-3.5" />
											</div>
											<div className="mt-1 font-semibold text-lg">
												{formatInteger(detail.stats.routes_total)}
											</div>
											<div className="text-muted-foreground text-xs">
												{formatInteger(detail.stats.routes_today)} hoy ·{" "}
												{formatInteger(detail.stats.routes_in_progress)} en curso
											</div>
										</div>
										<div className="rounded-lg border p-3">
											<div className="flex items-center justify-between text-muted-foreground text-xs">
												<span>Escaneos (7 días)</span>
												<PackageIcon className="size-3.5" />
											</div>
											<div className="mt-1 font-semibold text-lg">
												{formatInteger(detail.stats.scans_7d)}
											</div>
											<div className="text-muted-foreground text-xs">
												{formatInteger(detail.stats.deliveries_7d)} entregas ·{" "}
												{formatInteger(detail.stats.rejections_7d)} rechazos
											</div>
										</div>
										<div className="rounded-lg border p-3">
											<div className="flex items-center justify-between text-muted-foreground text-xs">
												<span>Evidencias POD</span>
												<HardDriveIcon className="size-3.5" />
											</div>
											<div className="mt-1 font-semibold text-lg">
												{formatBytes(detail.stats.pod_storage_bytes)}
											</div>
											<div className="text-muted-foreground text-xs">
												{formatInteger(detail.stats.pod_files_count)} archivos ·{" "}
												{formatInteger(detail.stats.products_count)} productos
											</div>
										</div>
									</div>

									<div className="grid gap-3 sm:grid-cols-2">
										<div className="space-y-2 rounded-lg border p-3.5">
											<div className="flex items-center justify-between text-xs">
												<span className="font-medium flex items-center gap-1.5">
													<TruckIcon className="size-3.5 text-muted-foreground" />
													Uso de camiones
												</span>
												<span className="font-mono">
													{company.trucks_count}/{company.max_trucks} ({fleetPct}%)
												</span>
											</div>
											<Progress className="h-2" value={fleetPct} />
										</div>
										<div className="space-y-2 rounded-lg border p-3.5">
											<div className="flex items-center justify-between text-xs">
												<span className="font-medium flex items-center gap-1.5">
													<SmartphoneIcon className="size-3.5 text-muted-foreground" />
													Ranuras de dispositivos activos
												</span>
												<span className="font-mono">
													{company.active_devices}/{company.max_trucks} ({devicesPct}%)
												</span>
											</div>
											<Progress className="h-2" value={devicesPct} />
										</div>
									</div>

									<div className="flex flex-wrap items-center justify-between gap-2 rounded-lg border bg-muted/30 p-3">
										<div className="text-xs">
											<div className="font-medium">Acciones rápidas de cuenta</div>
											<div className="text-muted-foreground">
												Última actividad: {formatRelative(company.last_activity_at)} ·{" "}
												Alertas 30d: {formatInteger(detail.stats.security_events_30d)}
											</div>
										</div>
										<div className="flex flex-wrap gap-1.5">
											<Button
												disabled={busyKey !== null}
												onClick={() =>
													void quickPatchCompany(
														{ expiration_date: addMonths(1, company.expiration_date) },
														"Licencia renovada +1 mes",
													)
												}
												size="sm"
												variant="secondary"
											>
												+1 mes
											</Button>
											<Button
												disabled={busyKey !== null}
												onClick={() =>
													void quickPatchCompany(
														{ expiration_date: addMonths(3, company.expiration_date) },
														"Licencia renovada +3 meses",
													)
												}
												size="sm"
												variant="secondary"
											>
												+3 meses
											</Button>
											<Button
												disabled={busyKey !== null}
												onClick={() =>
													void quickPatchCompany(
														{ expiration_date: addMonths(12, company.expiration_date) },
														"Licencia renovada +12 meses",
													)
												}
												size="sm"
												variant="secondary"
											>
												+12 meses
											</Button>
											{company.subscription_status === "ACTIVE" ? (
												<Button
													disabled={busyKey !== null}
													onClick={() =>
														void quickPatchCompany(
															{ subscription_status: "SUSPENDED" },
															`Cuenta de ${company.name} suspendida`,
														)
													}
													size="sm"
													variant="destructive"
												>
													Suspender
												</Button>
											) : (
												<Button
													disabled={busyKey !== null}
													onClick={() =>
														void quickPatchCompany(
															{ subscription_status: "ACTIVE", is_active: true },
															`Cuenta de ${company.name} reactivada`,
														)
													}
													size="sm"
													variant="default"
												>
													Reactivar
												</Button>
											)}
										</div>
									</div>
								</TabsContent>

								{/* ----------------------- USUARIOS ----------------------- */}
								<TabsContent className="mt-4 space-y-3" value="users">
									<div className="flex items-center justify-between">
										<div className="text-muted-foreground text-xs">
											Gestione los usuarios de esta empresa sin salir del panel de plataforma.
										</div>
										<Button
											onClick={() => setCreatingUser(true)}
											size="sm"
										>
											<PlusIcon />
											Nuevo usuario
										</Button>
									</div>
									<div className="rounded-lg border">
										<Table>
											<TableHeader>
												<TableRow>
													<TableHead className="ps-3">Nombre</TableHead>
													<TableHead>Cédula</TableHead>
													<TableHead>Rol</TableHead>
													<TableHead>Último ingreso</TableHead>
													<TableHead>Estado</TableHead>
													<TableHead className="pe-3 text-right">Acciones</TableHead>
												</TableRow>
											</TableHeader>
											<TableBody>
												{detail.users.length === 0 ? (
													<TableRow>
														<TableCell
															className="py-8 text-center text-muted-foreground text-sm"
															colSpan={6}
														>
															Sin usuarios registrados.
														</TableCell>
													</TableRow>
												) : (
													detail.users.map((u) => (
														<TableRow key={u.id}>
															<TableCell className="ps-3 font-medium">
																{u.full_name}
															</TableCell>
															<TableCell className="font-mono text-xs">
																{u.user_cedula}
															</TableCell>
															<TableCell>
																<Badge variant="outline">
																	{ROLE_LABEL[u.role] ?? u.role}
																</Badge>
															</TableCell>
															<TableCell className="text-muted-foreground text-xs">
																{formatDateTime(u.last_login_at)}
															</TableCell>
															<TableCell>
																<Badge variant={u.is_active ? "secondary" : "destructive"}>
																	{u.is_active ? "Activo" : "Inactivo"}
																</Badge>
															</TableCell>
															<TableCell className="pe-3 text-right">
																<div className="flex justify-end gap-1">
																	<Button
																		onClick={() =>
																			setResetUser({
																				id: u.id,
																				full_name: u.full_name,
																				user_cedula: u.user_cedula,
																			})
																		}
																		size="sm"
																		variant="ghost"
																	>
																		<KeyRoundIcon />
																		PIN
																	</Button>
																	<Button
																		disabled={busyKey === `user-${u.id}`}
																		onClick={() =>
																			void toggleUserActive(u.id, !u.is_active)
																		}
																		size="sm"
																		variant="ghost"
																	>
																		{u.is_active ? "Desactivar" : "Activar"}
																	</Button>
																</div>
															</TableCell>
														</TableRow>
													))
												)}
											</TableBody>
										</Table>
									</div>
								</TabsContent>

								{/* ----------------------- FLOTA ----------------------- */}
								<TabsContent className="mt-4 space-y-3" value="fleet">
									<div className="rounded-lg border">
										<Table>
											<TableHeader>
												<TableRow>
													<TableHead className="ps-3">Placa</TableHead>
													<TableHead>Modelo</TableHead>
													<TableHead>Conductor asignado</TableHead>
													<TableHead className="pe-3">Estado</TableHead>
												</TableRow>
											</TableHeader>
											<TableBody>
												{detail.trucks.length === 0 ? (
													<TableRow>
														<TableCell
															className="py-8 text-center text-muted-foreground text-sm"
															colSpan={4}
														>
															Sin camiones registrados en esta empresa.
														</TableCell>
													</TableRow>
												) : (
													detail.trucks.map((truck) => (
														<TableRow key={truck.id}>
															<TableCell className="ps-3 font-mono font-medium">
																{truck.license_plate}
															</TableCell>
															<TableCell>{truck.model ?? "—"}</TableCell>
															<TableCell>
																{truck.assigned_driver_name ?? (
																	<span className="text-muted-foreground">Sin asignar</span>
																)}
															</TableCell>
															<TableCell className="pe-3">
																<Badge variant={truck.is_active ? "secondary" : "outline"}>
																	{truck.is_active ? "Activo" : "Inactivo"}
																</Badge>
															</TableCell>
														</TableRow>
													))
												)}
											</TableBody>
										</Table>
									</div>
								</TabsContent>

								{/* ----------------------- DISPOSITIVOS ----------------------- */}
								<TabsContent className="mt-4 space-y-3" value="devices">
									<div className="rounded-lg border">
										<Table>
											<TableHeader>
												<TableRow>
													<TableHead className="ps-3">UUID</TableHead>
													<TableHead>Usuario</TableHead>
													<TableHead>App</TableHead>
													<TableHead>Último latido</TableHead>
													<TableHead>Estado</TableHead>
													<TableHead className="pe-3 text-right">Acciones</TableHead>
												</TableRow>
											</TableHeader>
											<TableBody>
												{detail.devices.length === 0 ? (
													<TableRow>
														<TableCell
															className="py-8 text-center text-muted-foreground text-sm"
															colSpan={6}
														>
															Sin dispositivos móviles registrados.
														</TableCell>
													</TableRow>
												) : (
													detail.devices.map((dev) => (
														<TableRow key={dev.id}>
															<TableCell className="ps-3 font-mono text-xs">
																{dev.device_uuid.slice(0, 16)}…
															</TableCell>
															<TableCell>{dev.user?.full_name ?? "—"}</TableCell>
															<TableCell className="text-xs">
																{dev.platform ?? "—"} {dev.app_version ?? ""}
															</TableCell>
															<TableCell className="text-muted-foreground text-xs">
																{formatDateTime(dev.last_seen_at)}
															</TableCell>
															<TableCell>
																<Badge variant={dev.is_active ? "secondary" : "destructive"}>
																	{dev.is_active ? "Activo" : "Bloqueado"}
																</Badge>
															</TableCell>
															<TableCell className="pe-3 text-right">
																<div className="flex justify-end gap-1">
																	<Button
																		disabled={busyKey === `dev-${dev.id}`}
																		onClick={() => void deviceAction(dev.id, "release")}
																		size="sm"
																		variant="ghost"
																	>
																		<Trash2Icon />
																		Liberar
																	</Button>
																	{dev.is_active ? (
																		<Button
																			className="text-destructive"
																			disabled={busyKey === `dev-${dev.id}`}
																			onClick={() => void deviceAction(dev.id, "block")}
																			size="sm"
																			variant="ghost"
																		>
																			<BanIcon />
																			Bloquear
																		</Button>
																	) : (
																		<Button
																			disabled={busyKey === `dev-${dev.id}`}
																			onClick={() => void deviceAction(dev.id, "unblock")}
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
								</TabsContent>

								{/* ----------------------- RUTAS Y SEGURIDAD ----------------------- */}
								<TabsContent className="mt-4 space-y-4" value="activity">
									<div className="space-y-2">
										<h4 className="flex items-center gap-1.5 font-medium text-sm">
											<RouteIcon className="size-4 text-muted-foreground" />
											Últimas rutas ({detail.recent_routes.length})
										</h4>
										<div className="rounded-lg border">
											<Table>
												<TableHeader>
													<TableRow>
														<TableHead className="ps-3">Fecha</TableHead>
														<TableHead>Camión</TableHead>
														<TableHead>Conductor</TableHead>
														<TableHead>Estado</TableHead>
														<TableHead className="pe-3 text-right">Avance</TableHead>
													</TableRow>
												</TableHeader>
												<TableBody>
													{detail.recent_routes.length === 0 ? (
														<TableRow>
															<TableCell
																className="py-6 text-center text-muted-foreground text-xs"
																colSpan={5}
															>
																Sin rutas registradas.
															</TableCell>
														</TableRow>
													) : (
														detail.recent_routes.map((route) => {
															const pct =
																route.assigned_units > 0
																	? Math.round(
																			(route.delivered_units / route.assigned_units) * 100,
																		)
																	: 0;
															return (
																<TableRow key={route.id}>
																	<TableCell className="ps-3 text-xs">
																		{formatDate(route.route_date)}
																	</TableCell>
																	<TableCell className="font-mono text-xs">
																		{route.truck_plate ?? "—"}
																	</TableCell>
																	<TableCell className="text-xs">
																		{route.driver_name ?? "—"}
																	</TableCell>
																	<TableCell>
																		<Badge variant="outline">
																			{ROUTE_STATUS_LABEL[route.status] ?? route.status}
																		</Badge>
																	</TableCell>
																	<TableCell className="pe-3 text-right font-mono text-xs">
																		{route.delivered_units}/{route.assigned_units} ({pct}%)
																	</TableCell>
																</TableRow>
															);
														})
													)}
												</TableBody>
											</Table>
										</div>
									</div>

									<div className="space-y-2">
										<h4 className="flex items-center gap-1.5 font-medium text-sm">
											<ShieldAlertIcon className="size-4 text-muted-foreground" />
											Eventos antifraude recientes ({detail.recent_security_events.length})
										</h4>
										<div className="rounded-lg border">
											<Table>
												<TableHeader>
													<TableRow>
														<TableHead className="ps-3">Fecha</TableHead>
														<TableHead>Tipo</TableHead>
														<TableHead>Usuario</TableHead>
														<TableHead className="pe-3">Detalle</TableHead>
													</TableRow>
												</TableHeader>
												<TableBody>
													{detail.recent_security_events.length === 0 ? (
														<TableRow>
															<TableCell
																className="py-6 text-center text-muted-foreground text-xs"
																colSpan={4}
															>
																<span className="inline-flex items-center gap-1.5">
																	<CheckCircle2Icon className="size-3.5 text-emerald-600" />
																	Sin alertas de seguridad para esta empresa.
																</span>
															</TableCell>
														</TableRow>
													) : (
														detail.recent_security_events.map((ev) => (
															<TableRow key={ev.id}>
																<TableCell className="ps-3 whitespace-nowrap text-muted-foreground text-xs">
																	{formatDateTime(ev.created_at)}
																</TableCell>
																<TableCell>
																	<Badge variant="secondary">
																		{SECURITY_EVENT_LABEL[ev.event_type] ?? ev.event_type}
																	</Badge>
																</TableCell>
																<TableCell className="text-xs">
																	{ev.user?.full_name ?? "—"}
																</TableCell>
																<TableCell className="pe-3 max-w-[260px] truncate text-muted-foreground text-xs">
																	{formatSecurityDetail(ev.event_type, ev.detail)}
																</TableCell>
															</TableRow>
														))
													)}
												</TableBody>
											</Table>
										</div>
									</div>
								</TabsContent>
							</Tabs>

							<DialogFooter className="border-t pt-3">
								<div className="flex w-full items-center justify-between gap-2">
									<div className="flex items-center gap-2 text-muted-foreground text-xs">
										<UsersIcon className="size-3.5" />
										{formatInteger(company.users_count)} usuarios ·{" "}
										{formatInteger(detail.stats.scans_total)} escaneos históricos
									</div>
									<Button onClick={onClose} variant="outline">
										Cerrar
									</Button>
								</div>
							</DialogFooter>
						</>
					)}
				</DialogContent>
			</Dialog>

			{company ? (
				<CreateCompanyUserDialog
					companyId={company.id}
					companyName={company.name}
					onCreated={() => {
						state.reload();
						onChanged();
					}}
					onOpenChange={setCreatingUser}
					open={creatingUser}
				/>
			) : null}

			<ResetPinDialog
				onClose={() => setResetUser(null)}
				onReset={state.reload}
				user={resetUser}
			/>
		</>
	);
}
