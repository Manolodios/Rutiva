import { useMemo, useState, type FormEvent } from "react";
import {
	BuildingIcon,
	InboxIcon,
	LayoutDashboardIcon,
	LockIcon,
	LogInIcon,
	LogOutIcon,
	PlusIcon,
	RefreshCwIcon,
	ServerIcon,
	ShieldAlertIcon,
	SmartphoneIcon,
	UsersIcon,
} from "lucide-react";
import { toast } from "sonner";
import { DesktopUpdateHeaderButton } from "@/components/desktop-updater";
import { Logo } from "@/components/logo";
import { CompanyDetailDialog } from "@/components/platform/company-detail-dialog";
import {
	LicenseDialog,
	NewCompanyDialog,
} from "@/components/platform/company-dialogs";
import { PlatformCompanies } from "@/components/platform/platform-companies";
import { PlatformDevices } from "@/components/platform/platform-devices";
import {
	PlatformOverview,
	type PlatformSection,
} from "@/components/platform/platform-overview";
import { PlatformRegistrations } from "@/components/platform/platform-registrations";
import { PlatformSecurity } from "@/components/platform/platform-security";
import { PlatformSystem } from "@/components/platform/platform-system";
import { PlatformUsers } from "@/components/platform/platform-users";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Skeleton } from "@/components/ui/skeleton";
import { setSession, type Session } from "@/lib/api";
import { formatInteger } from "@/lib/format";
import { errorMessage } from "@/lib/mutate";
import {
	clearPlatformKey,
	companyHealth,
	getPlatformKey,
	platformApi,
	PlatformError,
	setPlatformKey,
	type CompanyHealth,
	type CompanyOut,
	type PlatformOverviewOut,
	type RegistrationRequestOut,
} from "@/lib/platform";
import { useAsyncData } from "@/lib/use-async";

/* ------------------------------- gate ----------------------------------- */

function PlatformGate({ onUnlock }: { onUnlock: (key: string) => void }) {
	const [value, setValue] = useState("");
	const [busy, setBusy] = useState(false);
	const [error, setError] = useState<string | null>(null);

	async function submit(event: FormEvent<HTMLFormElement>) {
		event.preventDefault();
		const candidate = value.trim();
		if (!candidate || busy) return;

		setBusy(true);
		setError(null);
		setPlatformKey(candidate);
		try {
			await platformApi<CompanyOut[]>("/api/v1/platform/companies");
			onUnlock(candidate);
		} catch (err) {
			clearPlatformKey();
			setError(
				err instanceof PlatformError && err.status === 403
					? "Clave de plataforma inválida. Revísela e intente de nuevo."
					: errorMessage(err),
			);
		} finally {
			setBusy(false);
		}
	}

	return (
		<div className="flex min-h-svh items-center justify-center bg-muted/30 p-4">
			<div className="w-full max-w-sm space-y-6 rounded-xl border bg-card p-8 shadow-sm">
				<div className="space-y-2 text-center">
					<div className="flex justify-center">
						<Logo className="text-2xl text-foreground" />
					</div>
					<div className="flex items-center justify-center gap-1.5 font-medium text-foreground text-sm">
						<LockIcon className="size-3.5 text-primary" />
						Centro de control Super Admin
					</div>
					<p className="text-muted-foreground text-xs">
						Consola del operador Rutiva: supervise empresas, licencias, usuarios,
						dispositivos, seguridad antifraude e infraestructura global.
					</p>
				</div>

				<form className="space-y-4" onSubmit={submit}>
					<div className="space-y-2">
						<label className="font-medium text-sm" htmlFor="platform-key">
							Clave de plataforma
						</label>
						<Input
							autoComplete="off"
							autoFocus
							id="platform-key"
							onChange={(event) => setValue(event.target.value)}
							placeholder="platform-…"
							type="password"
							value={value}
						/>
						<p className="text-muted-foreground text-xs">
							La clave vive en la configuración del servidor (
							<code className="font-mono">PLATFORM_API_KEY</code>). Se conserva solo
							en memoria y se limpia al recargar.
						</p>
					</div>

					{error ? (
						<p className="rounded-md bg-destructive/10 px-3 py-2 text-destructive text-sm">
							{error}
						</p>
					) : null}

					<Button className="w-full" disabled={busy} size="lg" type="submit">
						{busy ? "Verificando…" : "Entrar al centro de control"}
					</Button>
				</form>

				<a
					className="flex items-center justify-center gap-1.5 text-muted-foreground text-xs underline-offset-4 hover:underline"
					href="#/"
				>
					<LogInIcon className="size-3.5" />
					Volver al panel de la empresa
				</a>
			</div>
		</div>
	);
}

/* ----------------------------- control center --------------------------- */

type PlatformBundle = {
	overview: PlatformOverviewOut;
	companies: CompanyOut[];
	registrations: RegistrationRequestOut[];
	loadedAt: Date;
};

const SECTION_META: Record<
	PlatformSection,
	{ title: string; subtitle: string }
> = {
	overview: {
		title: "Resumen ejecutivo",
		subtitle: "Telemetría global, actividad de los últimos 14 días y salud de cuentas",
	},
	registrations: {
		title: "Solicitudes de alta",
		subtitle: "Planillas enviadas por clientes listas para verificar pago y activar en 1 clic",
	},
	companies: {
		title: "Empresas y licencias",
		subtitle: "Alta de cuentas, renovaciones masivas, cupos de flota y soporte directo",
	},
	users: {
		title: "Usuarios globales",
		subtitle: "Directorio multi-empresa, cambio de roles y restablecimiento de PIN",
	},
	devices: {
		title: "Dispositivos móviles",
		subtitle: "Control remoto de ranuras de licencia y bloqueo de equipos extraviados",
	},
	security: {
		title: "Seguridad y antifraude",
		subtitle: "Auditoría consolidada de alertas GPS, velocidad, relojes y accesos",
	},
	system: {
		title: "Sistema y mantenimiento",
		subtitle: "Estado de infraestructura, desbloqueo de accesos y respaldos",
	},
};

function PlatformDashboard({ onExit }: { onExit: () => void }) {
	const state = useAsyncData<PlatformBundle>(async () => {
		const [overview, companies, registrations] = await Promise.all([
			platformApi<PlatformOverviewOut>("/api/v1/platform/overview"),
			platformApi<CompanyOut[]>("/api/v1/platform/companies"),
			platformApi<RegistrationRequestOut[]>("/api/v1/platform/registrations"),
		]);
		return { overview, companies, registrations, loadedAt: new Date() };
	}, []);

	const [section, setSection] = useState<PlatformSection>("overview");
	const [companyFilter, setCompanyFilter] = useState<"ALL" | CompanyHealth>("ALL");
	const [creating, setCreating] = useState(false);
	const [editing, setEditing] = useState<CompanyOut | null>(null);
	const [inspectingId, setInspectingId] = useState<string | null>(null);

	const companies = state.data?.companies ?? [];
	const registrations = state.data?.registrations ?? [];
	const overview = state.data?.overview ?? null;

	const pendingRegistrations = useMemo(
		() => registrations.filter((r) => r.status === "PENDING").length,
		[registrations],
	);

	const attentionCount = useMemo(() => {
		let count = 0;
		for (const c of companies) {
			if (companyHealth(c) !== "OPERATIVA") count += 1;
		}
		return count;
	}, [companies]);

	async function handleImpersonate(company: CompanyOut, userId?: string) {
		try {
			const pair = await platformApi<Session>(
				`/api/v1/platform/companies/${company.id}/impersonate`,
				{
					method: "POST",
					body: userId ? { user_id: userId } : {},
				},
			);
			setSession(pair);
			toast.success(`Sesión de soporte iniciada en ${company.name}`);
			window.location.hash = "#/";
		} catch (err) {
			toast.error(errorMessage(err));
		}
	}

	function jumpToCompanies(health: "ALL" | CompanyHealth) {
		setCompanyFilter(health);
		setSection("companies");
	}

	const navItems: Array<{
		id: PlatformSection;
		label: string;
		icon: React.ReactNode;
		badge?: number;
		badgeTone?: "default" | "warn";
	}> = [
		{
			id: "overview",
			label: "Resumen",
			icon: <LayoutDashboardIcon className="size-4" />,
		},
		{
			id: "registrations",
			label: "Solicitudes",
			icon: <InboxIcon className="size-4" />,
			badge: pendingRegistrations > 0 ? pendingRegistrations : undefined,
			badgeTone: "warn",
		},
		{
			id: "companies",
			label: "Empresas",
			icon: <BuildingIcon className="size-4" />,
			badge: attentionCount > 0 ? attentionCount : companies.length || undefined,
			badgeTone: attentionCount > 0 ? "warn" : "default",
		},
		{
			id: "users",
			label: "Usuarios",
			icon: <UsersIcon className="size-4" />,
			badge: overview?.totals.users,
		},
		{
			id: "devices",
			label: "Dispositivos",
			icon: <SmartphoneIcon className="size-4" />,
			badge: overview?.totals.devices_active,
		},
		{
			id: "security",
			label: "Seguridad",
			icon: <ShieldAlertIcon className="size-4" />,
			badge:
				overview && overview.totals.security_events_7d > 0
					? overview.totals.security_events_7d
					: undefined,
			badgeTone: "warn",
		},
		{
			id: "system",
			label: "Sistema",
			icon: <ServerIcon className="size-4" />,
		},
	];

	const meta = SECTION_META[section];

	return (
		<div className="flex min-h-svh bg-muted/30">
			{/* Desktop Left Sidebar */}
			<aside className="hidden w-60 shrink-0 flex-col border-r bg-card lg:flex">
				<div className="flex h-14 items-center justify-between border-b px-4">
					<Logo className="text-lg text-foreground" />
					<Badge className="text-[10px]" variant="secondary">
						Super admin
					</Badge>
				</div>

				<div className="flex-1 space-y-1 p-3">
					<div className="px-2 pb-1 font-medium text-[10px] text-primary/80 uppercase tracking-[0.16em]">
						Operador Rutiva
					</div>
					{navItems.map((item) => {
						const active = section === item.id;
						return (
							<button
								className={`flex w-full items-center justify-between rounded-lg px-3 py-2 text-sm transition-colors ${
									active
										? "bg-accent font-medium text-accent-foreground"
										: "text-foreground/75 hover:bg-muted/70 hover:text-foreground"
								}`}
								key={item.id}
								onClick={() => setSection(item.id)}
								type="button"
							>
								<span className="flex items-center gap-2.5">
									<span className={active ? "text-primary" : "text-muted-foreground"}>
										{item.icon}
									</span>
									{item.label}
								</span>
								{item.badge !== undefined ? (
									<span
										className={`rounded-full px-1.5 py-0.5 font-mono text-[11px] ${
											item.badgeTone === "warn"
												? "bg-amber-100 text-amber-800 dark:bg-amber-950/60 dark:text-amber-300"
												: "bg-muted text-muted-foreground"
										}`}
									>
										{formatInteger(item.badge)}
									</span>
								) : null}
							</button>
						);
					})}
				</div>

				<div className="space-y-2 border-t p-3 text-xs">
					{overview ? (
						<div className="flex items-center justify-between rounded-lg border bg-muted/30 px-2.5 py-2">
							<span className="flex items-center gap-1.5 font-medium">
								<span
									className={`size-2 rounded-full ${
										overview.system.database_ok ? "bg-emerald-500" : "bg-destructive"
									}`}
								/>
								{overview.system.database_ok ? "Sistema operativo" : "Degradado"}
							</span>
							<span className="font-mono text-muted-foreground">
								v{overview.system.version}
							</span>
						</div>
					) : null}
					<div className="flex items-center justify-between px-1">
						<a
							className="text-muted-foreground underline-offset-4 hover:text-foreground hover:underline"
							href="#/"
						>
							Ir a panel empresa
						</a>
						<button
							className="inline-flex items-center gap-1 text-muted-foreground hover:text-destructive"
							onClick={onExit}
							type="button"
						>
							<LogOutIcon className="size-3.5" />
							Salir
						</button>
					</div>
				</div>
			</aside>

			{/* Main Content Column */}
			<div className="flex min-w-0 flex-1 flex-col">
				<header className="sticky top-0 z-20 border-b bg-card/95 backdrop-blur">
					<div className="flex flex-wrap items-center justify-between gap-3 px-4 py-3 lg:px-6">
						<div className="flex items-center gap-3">
							<div className="lg:hidden">
								<Logo className="text-base text-foreground" />
							</div>
							<div>
								<h1 className="font-heading font-semibold text-base leading-tight">
									{meta.title}
								</h1>
								<p className="hidden text-muted-foreground text-xs sm:block">
									{meta.subtitle}
									{state.data?.loadedAt
										? ` · actualizado ${state.data.loadedAt.toLocaleTimeString("es-VE", {
												hour: "2-digit",
												minute: "2-digit",
											})}`
										: ""}
								</p>
							</div>
						</div>

						<div className="flex flex-wrap items-center gap-2">
							<DesktopUpdateHeaderButton />
							<Button
								disabled={state.loading}
								onClick={state.reload}
								size="sm"
								variant="outline"
							>
								<RefreshCwIcon className={state.loading ? "animate-spin" : ""} />
								Actualizar
							</Button>
							<Button onClick={() => setCreating(true)} size="sm">
								<PlusIcon />
								Nueva empresa
							</Button>
							<Button
								className="lg:hidden"
								onClick={onExit}
								size="sm"
								variant="ghost"
							>
								Salir
							</Button>
						</div>
					</div>

					{/* Mobile / Tablet Navigation Bar */}
					<div className="flex gap-1 overflow-x-auto border-t px-3 py-1.5 lg:hidden">
						{navItems.map((item) => {
							const active = section === item.id;
							return (
								<button
									className={`inline-flex shrink-0 items-center gap-1.5 rounded-md px-2.5 py-1.5 text-xs transition-colors ${
										active
											? "bg-primary font-medium text-primary-foreground"
											: "text-muted-foreground hover:bg-muted"
									}`}
									key={item.id}
									onClick={() => setSection(item.id)}
									type="button"
								>
									{item.icon}
									{item.label}
								</button>
							);
						})}
					</div>
				</header>

				<main className="mx-auto w-full max-w-[1440px] flex-1 p-4 lg:p-6">
					{state.loading && !state.data ? (
						<div className="space-y-4">
							<div className="grid gap-3 sm:grid-cols-2 lg:grid-cols-3 xl:grid-cols-6">
								{Array.from({ length: 6 }, (_, index) => (
									<Skeleton className="h-24 rounded-xl" key={index} />
								))}
							</div>
							<div className="grid gap-4 lg:grid-cols-12">
								<Skeleton className="h-80 rounded-xl lg:col-span-8" />
								<Skeleton className="h-80 rounded-xl lg:col-span-4" />
							</div>
						</div>
					) : state.error && !state.data ? (
						<div className="rounded-xl border border-destructive/30 bg-destructive/5 px-4 py-3 text-destructive text-sm">
							{state.error}{" "}
							<button
								className="underline underline-offset-4"
								onClick={onExit}
								type="button"
							>
								Cambiar la clave de plataforma
							</button>
						</div>
					) : overview ? (
						<>
							{section === "overview" ? (
								<PlatformOverview
									companies={companies}
									onFilterCompanies={jumpToCompanies}
									onInspectCompany={setInspectingId}
									onNavigate={setSection}
									overview={overview}
								/>
							) : null}

							{section === "registrations" ? (
								<PlatformRegistrations
									onChanged={state.reload}
									onInspectCompany={setInspectingId}
									registrations={registrations}
								/>
							) : null}

							{section === "companies" ? (
								<PlatformCompanies
									companies={companies}
									filter={companyFilter}
									onEdit={setEditing}
									onFilterChange={setCompanyFilter}
									onImpersonate={handleImpersonate}
									onInspect={setInspectingId}
									onReload={state.reload}
								/>
							) : null}

							{section === "users" ? (
								<PlatformUsers
									companies={companies}
									onGlobalReload={state.reload}
									onInspectCompany={setInspectingId}
								/>
							) : null}

							{section === "devices" ? (
								<PlatformDevices
									companies={companies}
									deviceTtlDays={overview.system.device_ttl_days}
									onGlobalReload={state.reload}
									onInspectCompany={setInspectingId}
								/>
							) : null}

							{section === "security" ? (
								<PlatformSecurity
									breakdown={overview.security_breakdown}
									companies={companies}
									onInspectCompany={setInspectingId}
								/>
							) : null}

							{section === "system" ? (
								<PlatformSystem
									companies={companies}
									onReload={state.reload}
									overview={overview}
								/>
							) : null}
						</>
					) : null}
				</main>
			</div>

			<NewCompanyDialog
				onCreated={state.reload}
				onOpenChange={setCreating}
				open={creating}
			/>
			<LicenseDialog
				company={editing}
				onClose={() => setEditing(null)}
				onSaved={state.reload}
			/>
			<CompanyDetailDialog
				companyId={inspectingId}
				onChanged={state.reload}
				onClose={() => setInspectingId(null)}
				onEdit={setEditing}
				onImpersonate={handleImpersonate}
			/>
		</div>
	);
}

/* -------------------------------- entry --------------------------------- */

export function PlatformApp() {
	const [key, setKey] = useState<string | null>(() => getPlatformKey());

	if (!key) return <PlatformGate onUnlock={setKey} />;

	return (
		<PlatformDashboard
			onExit={() => {
				clearPlatformKey();
				setKey(null);
			}}
		/>
	);
}
