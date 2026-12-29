import { useEffect, useState, type ReactNode } from "react";
import { CheckIcon, CopyIcon } from "lucide-react";
import { toast } from "sonner";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import {
	Dialog,
	DialogContent,
	DialogDescription,
	DialogHeader,
	DialogTitle,
} from "@/components/ui/dialog";
import { formatInteger } from "@/lib/format";
import {
	companyHealth,
	daysUntil,
	EXPIRING_DAYS,
	HEALTH_LABEL,
	type CompanyHealth,
	type CompanyOut,
} from "@/lib/platform";

export const HEALTH_ORDER: Record<CompanyHealth, number> = {
	VENCIDA: 0,
	POR_VENCER: 1,
	SUSPENDIDA: 2,
	INACTIVA: 3,
	OPERATIVA: 4,
};

export const HEALTH_CLASS: Record<CompanyHealth, string> = {
	OPERATIVA:
		"bg-emerald-100 text-emerald-800 dark:bg-emerald-950/50 dark:text-emerald-300",
	POR_VENCER:
		"bg-amber-100 text-amber-900 dark:bg-amber-950/50 dark:text-amber-300",
	VENCIDA: "bg-destructive/10 text-destructive",
	SUSPENDIDA:
		"bg-orange-100 text-orange-900 dark:bg-orange-950/50 dark:text-orange-300",
	INACTIVA: "bg-muted text-muted-foreground",
};

export function HealthBadge({ company }: { company: CompanyOut }) {
	const health = companyHealth(company);
	return (
		<Badge className={`border-transparent ${HEALTH_CLASS[health]}`}>
			{HEALTH_LABEL[health]}
		</Badge>
	);
}

export function DaysCell({ company }: { company: CompanyOut }) {
	const health = companyHealth(company);
	const days = daysUntil(company.expiration_date);

	if (health === "SUSPENDIDA" || health === "INACTIVA") {
		return <span className="text-muted-foreground">{formatInteger(days)} días</span>;
	}
	if (days < 0) {
		return (
			<span className="font-semibold text-destructive">
				Vencida hace {formatInteger(Math.abs(days))} días
			</span>
		);
	}
	if (days === 0) {
		return <span className="font-semibold text-amber-600">Vence hoy</span>;
	}
	if (days <= EXPIRING_DAYS) {
		return (
			<span className="font-semibold text-amber-600">
				{formatInteger(days)} días
			</span>
		);
	}
	return <span>{formatInteger(days)} días</span>;
}

const TONE_CLASS: Record<"plain" | "ok" | "warn" | "bad", string> = {
	plain: "text-foreground",
	ok: "text-emerald-600 dark:text-emerald-400",
	warn: "text-amber-600 dark:text-amber-400",
	bad: "text-destructive",
};

export function KpiCard({
	label,
	value,
	hint,
	tone = "plain",
	icon,
	onClick,
}: {
	label: string;
	value: number | string;
	hint?: string;
	tone?: "plain" | "ok" | "warn" | "bad";
	icon: ReactNode;
	onClick?: () => void;
}) {
	const body = (
		<>
			<div className="flex items-center justify-between gap-2 text-muted-foreground">
				<span className="font-medium text-[11px] uppercase tracking-wider">{label}</span>
				<span className="text-muted-foreground/80 [&>svg]:size-4">{icon}</span>
			</div>
			<div className={`mt-1.5 font-heading font-semibold text-2xl tracking-tight ${TONE_CLASS[tone]}`}>
				{value}
			</div>
			{hint ? (
				<div className="mt-0.5 truncate text-muted-foreground text-xs">{hint}</div>
			) : null}
		</>
	);

	if (onClick) {
		return (
			<button
				className="w-full rounded-xl border bg-card p-3.5 text-left transition-colors hover:border-primary/40 hover:bg-accent/30"
				onClick={onClick}
				type="button"
			>
				{body}
			</button>
		);
	}

	return <div className="rounded-xl border bg-card p-3.5">{body}</div>;
}

export function CopyInline({
	value,
	label,
	className = "",
}: {
	value: string;
	label?: string;
	className?: string;
}) {
	const [copied, setCopied] = useState(false);

	useEffect(() => {
		if (!copied) return;
		const timer = setTimeout(() => setCopied(false), 1600);
		return () => clearTimeout(timer);
	}, [copied]);

	async function copy() {
		try {
			await navigator.clipboard.writeText(value);
			setCopied(true);
			if (label) toast.success(`${label} copiada`);
		} catch {
			toast.error("No se pudo copiar al portapapeles");
		}
	}

	return (
		<span className={`inline-flex items-center gap-1 ${className}`}>
			<code className="font-mono text-xs">{value}</code>
			<Button
				aria-label={`Copiar ${label ?? value}`}
				className="size-6 text-muted-foreground hover:text-foreground"
				onClick={() => void copy()}
				size="icon"
				type="button"
				variant="ghost"
			>
				{copied ? <CheckIcon className="size-3.5 text-emerald-600" /> : <CopyIcon className="size-3.5" />}
			</Button>
		</span>
	);
}

export type Coords = { latitude: number; longitude: number };

export function MapLocationDialog({
	coords,
	onClose,
}: {
	coords: Coords | null;
	onClose: () => void;
}) {
	const open = coords !== null;
	const delta = 0.008;
	const bbox = coords
		? `${coords.longitude - delta},${coords.latitude - delta},${
				coords.longitude + delta
			},${coords.latitude + delta}`
		: "";
	const src = coords
		? `https://www.openstreetmap.org/export/embed.html?bbox=${bbox}&layer=mapnik&marker=${coords.latitude},${coords.longitude}`
		: "";
	const link = coords
		? `https://www.openstreetmap.org/?mlat=${coords.latitude}&mlon=${coords.longitude}#map=16/${coords.latitude}/${coords.longitude}`
		: "#";

	return (
		<Dialog onOpenChange={(next) => (next ? undefined : onClose())} open={open}>
			<DialogContent className="sm:max-w-2xl">
				<DialogHeader>
					<DialogTitle>Ubicación del evento</DialogTitle>
					<DialogDescription className="font-mono text-xs">
						{coords ? `${coords.latitude}, ${coords.longitude}` : ""}
					</DialogDescription>
				</DialogHeader>

				<div className="h-[340px] overflow-hidden rounded-lg border">
					{open ? (
						<iframe
							className="size-full"
							loading="lazy"
							src={src}
							title="Mapa del evento"
						/>
					) : null}
				</div>

				<a
					className="text-primary text-sm underline underline-offset-4"
					href={link}
					rel="noreferrer"
					target="_blank"
				>
					Abrir en OpenStreetMap
				</a>
			</DialogContent>
		</Dialog>
	);
}
