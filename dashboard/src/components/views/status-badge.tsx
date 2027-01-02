import { Badge } from "@/components/ui/badge";
import { DETAIL_STATUS_LABEL, ROUTE_STATUS_LABEL } from "@/lib/format";

type Variant = "default" | "secondary" | "outline" | "destructive";

const ROUTE_VARIANT: Record<string, Variant> = {
	PENDING: "outline",
	IN_PROGRESS: "default",
	COMPLETED: "secondary",
	CANCELLED: "destructive",
};

const DETAIL_VARIANT: Record<string, Variant> = {
	PENDING: "outline",
	LOADED: "secondary",
	IN_TRUCK: "default",
	DELIVERED: "secondary",
	REJECTED: "destructive",
};

export function RouteStatusBadge({ status }: { status: string | null | undefined }) {
	if (!status) return <span className="text-muted-foreground text-xs">—</span>;
	return (
		<Badge variant={ROUTE_VARIANT[status] ?? "outline"}>
			{ROUTE_STATUS_LABEL[status] ?? status}
		</Badge>
	);
}

export function DetailStatusBadge({ status }: { status: string }) {
	return (
		<Badge variant={DETAIL_VARIANT[status] ?? "outline"}>
			{DETAIL_STATUS_LABEL[status] ?? status}
		</Badge>
	);
}

export function ActiveBadge({ active }: { active: boolean }) {
	return (
		<Badge variant={active ? "secondary" : "outline"}>
			{active ? "Activo" : "Inactivo"}
		</Badge>
	);
}

const HANDLING_TAG_META: Record<string, { label: string; className: string }> = {
	FRAGILE: {
		label: "FRÁGIL",
		className: "border-red-300 bg-red-50 text-red-700 dark:border-red-800 dark:bg-red-950/60 dark:text-red-300",
	},
	HEAVY: {
		label: "PESADO",
		className: "border-indigo-300 bg-indigo-50 text-indigo-700 dark:border-indigo-800 dark:bg-indigo-950/60 dark:text-indigo-300",
	},
	COLD: {
		label: "FRÍO",
		className: "border-sky-300 bg-sky-50 text-sky-700 dark:border-sky-800 dark:bg-sky-950/60 dark:text-sky-300",
	},
	DELICATE: {
		label: "NO APILAR",
		className: "border-amber-300 bg-amber-50 text-amber-800 dark:border-amber-800 dark:bg-amber-950/60 dark:text-amber-300",
	},
};

export function HandlingTagBadge({ tag }: { tag: string | null | undefined }) {
	if (!tag) return null;
	const meta = HANDLING_TAG_META[tag.toUpperCase()];
	if (!meta) return null;
	return (
		<Badge className={`ms-1.5 font-semibold text-[10px] ${meta.className}`} variant="outline">
			{meta.label}
		</Badge>
	);
}
