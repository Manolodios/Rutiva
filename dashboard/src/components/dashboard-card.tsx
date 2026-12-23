import { cn } from "@/lib/utils";
import type * as React from "react";
import { Card } from "@/components/ui/card";

export function DashboardCard({
	className,
	...props
}: React.ComponentProps<typeof Card>) {
	return (
		<Card
			className={cn(
				"rounded-xl border-border/70 bg-card shadow-xs shadow-black/[0.02]",
				className,
			)}
			{...props}
		/>
	);
}
