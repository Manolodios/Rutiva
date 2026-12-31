import { useMemo, useState } from "react";
import {
	ArrowRight,
	Bell,
	CheckCheck,
	ClockAlert,
	Gauge,
	Lock,
	MapPinOff,
	PackageX,
	RefreshCw,
	ShieldAlert,
	ShieldCheck,
	Smartphone,
	User,
} from "lucide-react";
import { Button } from "@/components/ui/button";
import {
	DropdownMenu,
	DropdownMenuContent,
	DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";
import {
	SECURITY_EVENT_LABEL,
	formatDateTime,
	formatRelative,
	formatSecurityDetail,
	securityEventSeverity,
	type SecuritySeverity,
} from "@/lib/format";
import { useDashboardData } from "@/lib/use-dashboard";
import { cn } from "@/lib/utils";

const SEEN_STORAGE_KEY = "rutiva.notifications.seenAt";

function readSeenAt(): number {
	try {
		const raw = localStorage.getItem(SEEN_STORAGE_KEY);
		const parsed = raw ? Number(raw) : 0;
		return Number.isFinite(parsed) ? parsed : 0;
	} catch {
		return 0;
	}
}

function writeSeenAt(ts: number): void {
	try {
		localStorage.setItem(SEEN_STORAGE_KEY, String(ts));
	} catch {
		/* storage unavailable */
	}
}

function EventIcon({ eventType, className }: { eventType: string; className?: string }) {
	switch (eventType) {
		case "MOCK_GPS":
		case "MOCK_LOCATION":
			return <MapPinOff className={className} />;
		case "SPEED_ANOMALY":
		case "IMPOSSIBLE_SPEED":
			return <Gauge className={className} />;
		case "MANIFEST_MISMATCH":
		case "OUT_OF_MANIFEST":
			return <PackageX className={className} />;
		case "TIMESTAMP_SKEW":
		case "STALE_SCAN":
			return <ClockAlert className={className} />;
		case "PIN_LOCKOUT":
			return <Lock className={className} />;
		case "DEVICE_LIMIT":
			return <Smartphone className={className} />;
		default:
			return <ShieldAlert className={className} />;
	}
}

const SEVERITY_STYLES: Record<
	SecuritySeverity,
	{ iconBox: string; badge: string; label: string }
> = {
	critical: {
		iconBox:
			"bg-red-500/12 text-red-600 ring-1 ring-red-500/20 dark:bg-red-500/15 dark:text-red-400",
		badge:
			"bg-red-500/10 text-red-700 dark:bg-red-500/20 dark:text-red-300",
		label: "Crítica",
	},
	warning: {
		iconBox:
			"bg-amber-500/15 text-amber-700 ring-1 ring-amber-500/25 dark:bg-amber-500/15 dark:text-amber-300",
		badge:
			"bg-amber-500/15 text-amber-800 dark:bg-amber-500/20 dark:text-amber-300",
		label: "Aviso",
	},
	info: {
		iconBox:
			"bg-muted text-muted-foreground ring-1 ring-border",
		badge: "bg-muted text-muted-foreground",
		label: "Info",
	},
};

export function NotificationBell() {
	const { summary, securityEvents, reload } = useDashboardData();
	const [open, setOpen] = useState(false);
	const [refreshing, setRefreshing] = useState(false);
	const [seenAt, setSeenAt] = useState<number>(() => readSeenAt());

	const total24h = summary?.alerts?.security_events_24h ?? securityEvents.length;

	const unreadCount = useMemo(() => {
		if (securityEvents.length === 0) return total24h > 0 && seenAt === 0 ? total24h : 0;
		return securityEvents.filter((ev) => {
			const ts = Date.parse(ev.created_at);
			return Number.isFinite(ts) ? ts > seenAt : seenAt === 0;
		}).length;
	}, [securityEvents, seenAt, total24h]);

	function markAllSeen() {
		const latest = securityEvents.reduce((max, ev) => {
			const ts = Date.parse(ev.created_at);
			return Number.isFinite(ts) && ts > max ? ts : max;
		}, Date.now());
		setSeenAt(latest);
		writeSeenAt(latest);
	}

	async function handleRefresh() {
		if (refreshing) return;
		setRefreshing(true);
		try {
			await reload();
		} finally {
			setRefreshing(false);
		}
	}

	function goToSecurity() {
		markAllSeen();
		setOpen(false);
		window.location.hash = "#/seguridad";
	}

	return (
		<DropdownMenu onOpenChange={setOpen} open={open}>
			<DropdownMenuTrigger asChild>
				<Button
					aria-label="Notificaciones"
					className="relative"
					size="icon-sm"
					variant="outline"
				>
					<Bell className="size-4" />
					{unreadCount > 0 ? (
						<span className="absolute -top-1.5 -right-1.5 flex h-4 min-w-4 items-center justify-center rounded-full bg-destructive px-1 font-bold text-[10px] text-white shadow-xs ring-2 ring-background">
							{unreadCount > 9 ? "9+" : unreadCount}
						</span>
					) : null}
				</Button>
			</DropdownMenuTrigger>

			<DropdownMenuContent
				align="end"
				className="w-[calc(100vw-1.5rem)] max-w-96 overflow-hidden rounded-xl p-0 shadow-lg"
				sideOffset={8}
			>
				{/* Header */}
				<div className="flex items-center justify-between border-b bg-muted/30 px-4 py-3">
					<div className="flex items-center gap-2">
						<span className="font-heading font-semibold text-sm">Notificaciones</span>
						<span
							className={cn(
								"rounded-full px-2 py-0.5 font-mono text-[11px] font-medium",
								total24h > 0
									? "bg-destructive/10 text-destructive"
									: "bg-muted text-muted-foreground",
							)}
						>
							{total24h} en 24 h
						</span>
					</div>

					<div className="flex items-center gap-1">
						{unreadCount > 0 ? (
							<button
								className="inline-flex items-center gap-1 rounded-md px-2 py-1 text-[11px] font-medium text-muted-foreground transition-colors hover:bg-muted hover:text-foreground"
								onClick={markAllSeen}
								title="Marcar todas como vistas"
								type="button"
							>
								<CheckCheck className="size-3.5" />
								<span className="hidden sm:inline">Vistas</span>
							</button>
						) : null}
						<button
							aria-label="Actualizar alertas"
							className="inline-flex size-7 items-center justify-center rounded-md text-muted-foreground transition-colors hover:bg-muted hover:text-foreground disabled:opacity-50"
							disabled={refreshing}
							onClick={() => void handleRefresh()}
							title="Actualizar"
							type="button"
						>
							<RefreshCw className={cn("size-3.5", refreshing && "animate-spin")} />
						</button>
					</div>
				</div>

				{/* Body */}
				{securityEvents.length === 0 ? (
					<div className="flex flex-col items-center justify-center px-6 py-10 text-center">
						<div className="flex size-10 items-center justify-center rounded-full bg-emerald-500/12 text-emerald-600 dark:text-emerald-400">
							<ShieldCheck className="size-5" />
						</div>
						<p className="mt-3 font-medium text-sm">Todo en orden</p>
						<p className="mt-1 max-w-[230px] text-muted-foreground text-xs">
							No se han registrado alertas de seguridad en las últimas 24 horas.
						</p>
					</div>
				) : (
					<div className="max-h-[22rem] divide-y overflow-y-auto">
						{securityEvents.map((event) => {
							const severity = securityEventSeverity(event.event_type);
							const style = SEVERITY_STYLES[severity];
							const title =
								SECURITY_EVENT_LABEL[event.event_type] ?? event.event_type;
							const detail = formatSecurityDetail(event.event_type, event.detail);
							const ts = Date.parse(event.created_at);
							const isUnread = Number.isFinite(ts) ? ts > seenAt : seenAt === 0;

							return (
								<button
									className={cn(
										"flex w-full items-start gap-3 px-4 py-3 text-left transition-colors hover:bg-muted/60 focus-visible:bg-muted/60 focus-visible:outline-none",
										isUnread && "bg-primary/[0.025]",
									)}
									key={event.id}
									onClick={goToSecurity}
									type="button"
								>
									<div
										className={cn(
											"mt-0.5 flex size-8 shrink-0 items-center justify-center rounded-lg",
											style.iconBox,
										)}
									>
										<EventIcon className="size-4" eventType={event.event_type} />
									</div>

									<div className="min-w-0 flex-1 space-y-1">
										<div className="flex items-start justify-between gap-2">
											<span className="flex items-center gap-1.5 font-semibold text-foreground text-xs leading-snug">
												{isUnread ? (
													<span className="size-1.5 shrink-0 rounded-full bg-primary" />
												) : null}
												{title}
											</span>
											<span className="shrink-0 text-[11px] text-muted-foreground">
												{formatRelative(event.created_at)}
											</span>
										</div>

										<p className="text-muted-foreground text-xs leading-relaxed">
											{detail}
										</p>

										<div className="flex flex-wrap items-center gap-x-2 gap-y-1 pt-0.5 text-[11px]">
											<span
												className={cn(
													"rounded px-1.5 py-0.5 font-medium text-[10px]",
													style.badge,
												)}
											>
												{style.label}
											</span>
											{event.user?.full_name ? (
												<span className="inline-flex items-center gap-1 text-muted-foreground">
													<User className="size-3" />
													{event.user.full_name}
												</span>
											) : null}
											<span className="text-muted-foreground/80">
												{formatDateTime(event.created_at)}
											</span>
										</div>
									</div>
								</button>
							);
						})}
					</div>
				)}

				{/* Footer */}
				<div className="border-t bg-muted/20 p-2">
					<button
						className="flex w-full items-center justify-center gap-1.5 rounded-lg py-1.5 font-medium text-primary text-xs transition-colors hover:bg-primary/10"
						onClick={goToSecurity}
						type="button"
					>
						Ver todas en Seguridad
						<ArrowRight className="size-3.5" />
					</button>
				</div>
			</DropdownMenuContent>
		</DropdownMenu>
	);
}
