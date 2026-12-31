import { FlaskConical, LogOut, MessageCircle } from "lucide-react";
import { cn } from "@/lib/utils";
import { SidebarInset, SidebarProvider } from "@/components/ui/sidebar";
import { AppHeader } from "@/components/app-header";
import { AppSidebar } from "@/components/app-sidebar";
import { DEMO_WHATSAPP_URL, exitDemoMode, isDemoMode } from "@/lib/demo-mode";
import { DashboardProvider } from "@/lib/use-dashboard";

export function AppShell({ children }: { children: React.ReactNode }) {
	const demo = isDemoMode();

	return (
		<DashboardProvider>
			<SidebarProvider className={cn("[--app-wrapper-max-width:80rem]")}>
				<AppSidebar />
				<SidebarInset>
					{demo ? (
						<div className="flex flex-wrap items-center justify-between gap-2 border-b border-amber-500/30 bg-amber-500/15 px-4 py-2 text-xs text-amber-950 dark:text-amber-100">
							<div className="flex items-center gap-2 font-medium">
								<FlaskConical className="size-4 shrink-0 text-amber-600 dark:text-amber-400" />
								<span>
									<b>MODO DEMOSTRACIÓN</b> · Datos ficticios en tu navegador · Sin conexión al servidor real
								</span>
							</div>
							<div className="flex items-center gap-2">
								<a
									className="inline-flex items-center gap-1.5 rounded-full bg-primary px-3 py-1 font-semibold text-primary-foreground shadow-xs transition-colors hover:bg-primary/90"
									href={DEMO_WHATSAPP_URL}
									rel="noreferrer"
									target="_blank"
								>
									<MessageCircle className="size-3.5" />
									Activar cuenta real
								</a>
								<button
									className="inline-flex items-center gap-1 rounded-full border border-amber-700/30 px-3 py-1 font-medium transition-colors hover:bg-amber-500/20"
									onClick={() => exitDemoMode()}
									type="button"
								>
									<LogOut className="size-3.5" />
									Salir
								</button>
							</div>
						</div>
					) : null}
					<AppHeader />
					<div
						className={cn(
							"relative flex flex-1 flex-col p-4 md:p-6",
							"mx-auto w-full max-w-(--app-wrapper-max-width)",
							"before:pointer-events-none before:absolute before:inset-x-0 before:top-0 before:h-56 before:bg-[radial-gradient(80%_100%_at_50%_0%,rgba(220,38,38,0.07),transparent_70%)] before:content-['']"
						)}
					>
						{children}
					</div>
				</SidebarInset>
			</SidebarProvider>
		</DashboardProvider>
	);
}
