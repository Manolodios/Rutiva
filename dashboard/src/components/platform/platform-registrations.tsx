import { useMemo, useState } from "react";
import {
	CheckCircle2Icon,
	ClipboardCheckIcon,
	CopyIcon,
	CreditCardIcon,
	ExternalLinkIcon,
	InboxIcon,
	Link2Icon,
	MailIcon,
	MessageCircleIcon,
	PhoneIcon,
	SparklesIcon,
	TruckIcon,
	UserIcon,
	XCircleIcon,
} from "lucide-react";
import { toast } from "sonner";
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
import { Input } from "@/components/ui/input";
import { Textarea } from "@/components/ui/textarea";
import { formatRelative } from "@/lib/format";
import { errorMessage } from "@/lib/mutate";
import {
	platformApi,
	type CompanyCreatedOut,
	type RegistrationRequestOut,
} from "@/lib/platform";

type FilterStatus = "PENDING" | "APPROVED" | "REJECTED" | "ALL";

const PAYMENT_METHOD_LABEL: Record<string, string> = {
	PAGO_MOVIL: "Pago Móvil",
	TRANSFERENCIA: "Transferencia",
	BINANCE: "Binance",
};

function sanitizeWhatsAppPhone(phone: string): string {
	const digits = phone.replace(/\D/g, "");
	if (digits.startsWith("0") && digits.length === 11) {
		return `58${digits.slice(1)}`;
	}
	return digits;
}

function buildWelcomeMessage(
	req: RegistrationRequestOut,
	created: CompanyCreatedOut,
): string {
	const origin = typeof window !== "undefined" ? window.location.origin : "";
	const loginUrl = origin ? `${origin}/app/` : "Rutiva";
	return (
		`¡Hola, ${req.contact_name}! Tu cuenta de Rutiva para ${created.name} ya está activa.\n\n` +
		`• Panel web: ${loginUrl}\n` +
		`• Usuario (Cédula): ${req.admin_cedula}\n` +
		`• PIN: el que elegiste en la planilla\n` +
		`• Clave de licencia (app móvil): ${created.license_key}\n` +
		`• Cupo: ${created.max_trucks} camiones · Vigente hasta: ${created.expiration_date}\n\n` +
		`Cuando quieras coordinamos el onboarding para cargar tus productos y camiones.`
	);
}

export function PlatformRegistrations({
	registrations,
	onChanged,
	onInspectCompany,
}: {
	registrations: RegistrationRequestOut[];
	onChanged: () => void;
	onInspectCompany: (companyId: string) => void;
}) {
	const [filter, setFilter] = useState<FilterStatus>("PENDING");
	const [approving, setApproving] = useState<RegistrationRequestOut | null>(null);
	const [approveDays, setApproveDays] = useState("30");
	const [approveTrucks, setApproveTrucks] = useState("2");
	const [approveNotes, setApproveNotes] = useState("");
	const [approveBusy, setApproveBusy] = useState(false);

	const [rejecting, setRejecting] = useState<RegistrationRequestOut | null>(null);
	const [rejectNotes, setRejectNotes] = useState("");
	const [rejectBusy, setRejectBusy] = useState(false);

	const [approvedResult, setApprovedResult] = useState<{
		request: RegistrationRequestOut;
		created: CompanyCreatedOut;
	} | null>(null);

	const counts = useMemo(() => {
		let pending = 0;
		let approved = 0;
		let rejected = 0;
		for (const r of registrations) {
			if (r.status === "PENDING") pending += 1;
			else if (r.status === "APPROVED") approved += 1;
			else if (r.status === "REJECTED") rejected += 1;
		}
		return { pending, approved, rejected, all: registrations.length };
	}, [registrations]);

	const filtered = useMemo(() => {
		if (filter === "ALL") return registrations;
		return registrations.filter((r) => r.status === filter);
	}, [registrations, filter]);

	const registerLink =
		typeof window !== "undefined"
			? `${window.location.origin}/app/#/registro`
			: "/app/#/registro";

	async function copyRegisterLink() {
		try {
			await navigator.clipboard.writeText(registerLink);
			toast.success("Enlace de la planilla copiado al portapapeles.");
		} catch {
			toast.error("No se pudo copiar el enlace.");
		}
	}

	function openApprove(req: RegistrationRequestOut) {
		setApproving(req);
		setApproveDays("30");
		setApproveTrucks(String(req.max_trucks));
		setApproveNotes("");
	}

	async function confirmApprove() {
		if (!approving || approveBusy) return;
		const days = Number.parseInt(approveDays, 10);
		const maxTrucks = Number.parseInt(approveTrucks, 10);
		if (!Number.isFinite(days) || days < 1 || days > 3650) {
			toast.error("Los días de vigencia deben estar entre 1 y 3650.");
			return;
		}
		if (!Number.isFinite(maxTrucks) || maxTrucks < 1 || maxTrucks > 10000) {
			toast.error("La cantidad de camiones debe ser al menos 1.");
			return;
		}

		setApproveBusy(true);
		try {
			const created = await platformApi<CompanyCreatedOut>(
				`/api/v1/platform/registrations/${approving.id}/approve`,
				{
					method: "POST",
					body: {
						days,
						max_trucks: maxTrucks,
						review_notes: approveNotes.trim() || undefined,
					},
				},
			);
			toast.success(`Empresa ${created.name} creada y activada.`);
			const reqSnapshot = approving;
			setApproving(null);
			setApprovedResult({ request: reqSnapshot, created });
			onChanged();
		} catch (err) {
			toast.error(errorMessage(err));
		} finally {
			setApproveBusy(false);
		}
	}

	async function confirmReject() {
		if (!rejecting || rejectBusy) return;
		setRejectBusy(true);
		try {
			await platformApi(
				`/api/v1/platform/registrations/${rejecting.id}/reject`,
				{
					method: "POST",
					body: {
						review_notes: rejectNotes.trim() || undefined,
					},
				},
			);
			toast.success("Solicitud marcada como rechazada.");
			setRejecting(null);
			setRejectNotes("");
			onChanged();
		} catch (err) {
			toast.error(errorMessage(err));
		} finally {
			setRejectBusy(false);
		}
	}

	return (
		<div className="space-y-4">
			{/* Top banner with shareable planilla link */}
			<div className="flex flex-wrap items-center justify-between gap-3 rounded-xl border bg-card p-4">
				<div className="space-y-0.5">
					<div className="flex items-center gap-2 font-medium text-sm">
						<Link2Icon className="size-4 text-primary" />
						Enlace público de la planilla de registro
					</div>
					<p className="text-muted-foreground text-xs">
						Envíe este enlace a sus clientes para que llenen sus datos y reporten su pago.
						Luego apruébelos aquí en 1 clic.
					</p>
				</div>
				<div className="flex flex-wrap items-center gap-2">
					<code className="rounded-md border bg-muted/50 px-2.5 py-1 font-mono text-xs">
						{registerLink}
					</code>
					<Button onClick={copyRegisterLink} size="sm" variant="outline">
						<CopyIcon className="size-3.5" />
						Copiar enlace
					</Button>
					<a
						className="inline-flex h-8 items-center gap-1.5 rounded-md border px-2.5 font-medium text-xs hover:bg-muted/60"
						href="#/registro"
						rel="noreferrer"
						target="_blank"
					>
						<ExternalLinkIcon className="size-3.5" />
						Abrir
					</a>
				</div>
			</div>

			{/* Filter pills */}
			<div className="flex flex-wrap items-center gap-2">
				{(
					[
						{ id: "PENDING", label: "Pendientes", count: counts.pending },
						{ id: "APPROVED", label: "Aprobadas", count: counts.approved },
						{ id: "REJECTED", label: "Rechazadas", count: counts.rejected },
						{ id: "ALL", label: "Todas", count: counts.all },
					] as const
				).map((tab) => {
					const active = filter === tab.id;
					return (
						<button
							className={`inline-flex items-center gap-1.5 rounded-lg border px-3 py-1.5 text-xs font-medium transition-colors ${
								active
									? "border-primary bg-primary text-primary-foreground"
									: "bg-card text-muted-foreground hover:bg-muted/60 hover:text-foreground"
							}`}
							key={tab.id}
							onClick={() => setFilter(tab.id)}
							type="button"
						>
							{tab.label}
							<span
								className={`rounded-full px-1.5 py-0.5 font-mono text-[10px] ${
									active
										? "bg-primary-foreground/20 text-primary-foreground"
										: "bg-muted text-muted-foreground"
								}`}
							>
								{tab.count}
							</span>
						</button>
					);
				})}
			</div>

			{/* Requests list */}
			{filtered.length === 0 ? (
				<div className="flex flex-col items-center justify-center rounded-xl border border-dashed bg-card px-6 py-14 text-center">
					<InboxIcon className="size-9 text-muted-foreground/60" />
					<p className="mt-3 font-medium text-sm">
						{filter === "PENDING"
							? "No hay solicitudes pendientes por revisar"
							: "No hay solicitudes en esta categoría"}
					</p>
					<p className="mt-1 max-w-sm text-muted-foreground text-xs">
						Cuando un cliente llene la planilla en <code className="font-mono">#/registro</code>,
						aparecerá aquí lista para aprobar en 1 clic.
					</p>
				</div>
			) : (
				<div className="grid gap-3">
					{filtered.map((req) => {
						const isPaid = req.plan_type === "PAID";
						const isPending = req.status === "PENDING";
						const isApproved = req.status === "APPROVED";
						const waPhone = sanitizeWhatsAppPhone(req.contact_phone);

						return (
							<div
								className="rounded-xl border bg-card p-4 shadow-xs transition-colors"
								key={req.id}
							>
								<div className="flex flex-wrap items-start justify-between gap-3">
									<div className="space-y-1">
										<div className="flex flex-wrap items-center gap-2">
											<h3 className="font-heading font-semibold text-base">
												{req.company_name}
											</h3>
											<span className="font-mono text-muted-foreground text-xs">
												{req.tax_id}
											</span>
											{isPaid ? (
												<Badge variant="default">
													<CreditCardIcon className="mr-1 size-3" />
													Pago · ${req.payment_amount_usd}
												</Badge>
											) : (
												<Badge variant="secondary">
													<SparklesIcon className="mr-1 size-3" />
													Prueba 30d
												</Badge>
											)}
											{isPending ? (
												<Badge
													className="bg-amber-100 text-amber-800 hover:bg-amber-100 dark:bg-amber-950/60 dark:text-amber-300"
													variant="secondary"
												>
													Pendiente
												</Badge>
											) : isApproved ? (
												<Badge
													className="bg-emerald-100 text-emerald-800 hover:bg-emerald-100 dark:bg-emerald-950/60 dark:text-emerald-300"
													variant="secondary"
												>
													Aprobada
												</Badge>
											) : (
												<Badge variant="destructive">Rechazada</Badge>
											)}
										</div>
										<p className="text-muted-foreground text-xs">
											Enviada {formatRelative(req.created_at)} · Folio{" "}
											<code className="font-mono">#{req.id.slice(0, 8).toUpperCase()}</code>
										</p>
									</div>

									<div className="flex flex-wrap items-center gap-2">
										{isPending ? (
											<>
												<Button
													onClick={() => openApprove(req)}
													size="sm"
												>
													<CheckCircle2Icon className="size-4" />
													Aprobar y crear cuenta
												</Button>
												<Button
													onClick={() => {
														setRejecting(req);
														setRejectNotes("");
													}}
													size="sm"
													variant="outline"
												>
													<XCircleIcon className="size-4" />
													Rechazar
												</Button>
											</>
										) : isApproved && req.created_company_id ? (
											<Button
												onClick={() => {
													if (req.created_company_id) {
														onInspectCompany(req.created_company_id);
													}
												}}
												size="sm"
												variant="outline"
											>
												Ver empresa creada
											</Button>
										) : null}
									</div>
								</div>

								{/* Details grid */}
								<div className="mt-3 grid gap-2.5 rounded-lg border bg-muted/25 p-3 text-xs sm:grid-cols-2 lg:grid-cols-4">
									<div className="space-y-0.5">
										<div className="flex items-center gap-1 text-muted-foreground">
											<UserIcon className="size-3.5" />
											Administrador
										</div>
										<div className="font-medium">{req.contact_name}</div>
										<div className="font-mono text-muted-foreground">
											C.I. {req.admin_cedula}
										</div>
									</div>

									<div className="space-y-0.5">
										<div className="flex items-center gap-1 text-muted-foreground">
											<PhoneIcon className="size-3.5" />
											Contacto
										</div>
										<div className="flex items-center gap-2 font-medium">
											<span>{req.contact_phone}</span>
											{waPhone ? (
												<a
													className="text-emerald-600 underline-offset-4 hover:underline"
													href={`https://wa.me/${waPhone}`}
													rel="noreferrer"
													target="_blank"
												>
													WhatsApp
												</a>
											) : null}
										</div>
										<div className="flex items-center gap-1 text-muted-foreground">
											<MailIcon className="size-3" />
											{req.contact_email}
										</div>
									</div>

									<div className="space-y-0.5">
										<div className="flex items-center gap-1 text-muted-foreground">
											<TruckIcon className="size-3.5" />
											Flota solicitada
										</div>
										<div className="font-medium">
											{req.max_trucks} {req.max_trucks === 1 ? "camión" : "camiones"}
										</div>
										<div className="text-muted-foreground">
											{isPaid
												? `$${req.payment_amount_usd} USD / mes`
												: "Prueba sin costo"}
										</div>
									</div>

									<div className="space-y-0.5">
										<div className="flex items-center gap-1 text-muted-foreground">
											<CreditCardIcon className="size-3.5" />
											Pago / Referencia
										</div>
										{isPaid ? (
											<>
												<div className="font-medium">
													{PAYMENT_METHOD_LABEL[req.payment_method ?? ""] ??
														req.payment_method ??
														"—"}
												</div>
												<div className="font-mono text-foreground">
													Ref: {req.payment_reference ?? "—"}
												</div>
											</>
										) : (
											<div className="text-muted-foreground">
												No aplica (prueba gratuita)
											</div>
										)}
									</div>
								</div>

								{req.notes ? (
									<p className="mt-2.5 text-muted-foreground text-xs">
										<b className="text-foreground">Nota del cliente:</b> {req.notes}
									</p>
								) : null}

								{req.review_notes ? (
									<p className="mt-1.5 text-muted-foreground text-xs">
										<b className="text-foreground">Nota de revisión:</b> {req.review_notes}
									</p>
								) : null}
							</div>
						);
					})}
				</div>
			)}

			{/* Approve confirmation dialog */}
			<Dialog
				onOpenChange={(open) => {
					if (!open && !approveBusy) setApproving(null);
				}}
				open={Boolean(approving)}
			>
				<DialogContent className="sm:max-w-md">
					<DialogHeader>
						<DialogTitle>Aprobar y crear cuenta</DialogTitle>
						<DialogDescription>
							Se creará automáticamente la empresa{" "}
							<b className="text-foreground">{approving?.company_name}</b>, su licencia
							y el usuario administrador (C.I.{" "}
							<code className="font-mono">{approving?.admin_cedula}</code>) con el PIN que
							el cliente eligió.
						</DialogDescription>
					</DialogHeader>

					<div className="space-y-3 py-1">
						<div className="grid grid-cols-2 gap-3">
							<div className="space-y-1.5">
								<label className="font-medium text-xs" htmlFor="approve-days">
									Días de vigencia
								</label>
								<Input
									id="approve-days"
									max={3650}
									min={1}
									onChange={(e) => setApproveDays(e.target.value)}
									type="number"
									value={approveDays}
								/>
							</div>
							<div className="space-y-1.5">
								<label className="font-medium text-xs" htmlFor="approve-trucks">
									Cupo de camiones
								</label>
								<Input
									id="approve-trucks"
									max={10000}
									min={1}
									onChange={(e) => setApproveTrucks(e.target.value)}
									type="number"
									value={approveTrucks}
								/>
							</div>
						</div>
						<div className="space-y-1.5">
							<label className="font-medium text-xs" htmlFor="approve-notes">
								Nota interna (opcional)
							</label>
							<Input
								id="approve-notes"
								onChange={(e) => setApproveNotes(e.target.value)}
								placeholder="Ej. Pago verificado en Banesco / Binance"
								value={approveNotes}
							/>
						</div>
					</div>

					<DialogFooter>
						<Button
							disabled={approveBusy}
							onClick={() => setApproving(null)}
							variant="outline"
						>
							Cancelar
						</Button>
						<Button disabled={approveBusy} onClick={confirmApprove}>
							{approveBusy ? "Creando cuenta…" : "Confirmar y activar"}
						</Button>
					</DialogFooter>
				</DialogContent>
			</Dialog>

			{/* Reject confirmation dialog */}
			<Dialog
				onOpenChange={(open) => {
					if (!open && !rejectBusy) setRejecting(null);
				}}
				open={Boolean(rejecting)}
			>
				<DialogContent className="sm:max-w-md">
					<DialogHeader>
						<DialogTitle>Rechazar solicitud</DialogTitle>
						<DialogDescription>
							La solicitud de{" "}
							<b className="text-foreground">{rejecting?.company_name}</b> quedará
							marcada como rechazada y no se creará ninguna empresa.
						</DialogDescription>
					</DialogHeader>
					<div className="space-y-1.5 py-1">
						<label className="font-medium text-xs" htmlFor="reject-notes">
							Motivo (opcional)
						</label>
						<Textarea
							id="reject-notes"
							onChange={(e) => setRejectNotes(e.target.value)}
							placeholder="Ej. Referencia de pago no localizada o solicitud duplicada"
							rows={3}
							value={rejectNotes}
						/>
					</div>
					<DialogFooter>
						<Button
							disabled={rejectBusy}
							onClick={() => setRejecting(null)}
							variant="outline"
						>
							Cancelar
						</Button>
						<Button
							disabled={rejectBusy}
							onClick={confirmReject}
							variant="destructive"
						>
							{rejectBusy ? "Rechazando…" : "Rechazar solicitud"}
						</Button>
					</DialogFooter>
				</DialogContent>
			</Dialog>

			{/* Approved success dialog with WhatsApp & Copy */}
			<Dialog
				onOpenChange={(open) => {
					if (!open) setApprovedResult(null);
				}}
				open={Boolean(approvedResult)}
			>
				<DialogContent className="sm:max-w-lg">
					<DialogHeader>
						<DialogTitle className="flex items-center gap-2 text-emerald-700 dark:text-emerald-400">
							<ClipboardCheckIcon className="size-5" />
							¡Cuenta creada y activada!
						</DialogTitle>
						<DialogDescription>
							Ya puede avisarle al cliente por WhatsApp o copiar el mensaje con su clave
							de licencia.
						</DialogDescription>
					</DialogHeader>

					{approvedResult ? (
						<div className="space-y-3">
							<div className="space-y-1.5 rounded-lg border bg-muted/30 p-3 text-xs">
								<div className="flex justify-between">
									<span className="text-muted-foreground">Empresa</span>
									<span className="font-medium">{approvedResult.created.name}</span>
								</div>
								<div className="flex justify-between">
									<span className="text-muted-foreground">Licencia</span>
									<span className="font-mono font-semibold">
										{approvedResult.created.license_key}
									</span>
								</div>
								<div className="flex justify-between">
									<span className="text-muted-foreground">Cédula admin</span>
									<span className="font-mono">
										{approvedResult.request.admin_cedula}
									</span>
								</div>
								<div className="flex justify-between">
									<span className="text-muted-foreground">Vigencia</span>
									<span>
										{approvedResult.created.expiration_date} ({approvedResult.created.max_trucks}{" "}
										camiones)
									</span>
								</div>
							</div>

							<div className="flex flex-wrap gap-2">
								<a
									className="inline-flex flex-1 items-center justify-center gap-2 rounded-lg bg-emerald-600 px-3 py-2 font-medium text-sm text-white transition-colors hover:bg-emerald-700"
									href={`https://wa.me/${sanitizeWhatsAppPhone(
										approvedResult.request.contact_phone,
									)}?text=${encodeURIComponent(
										buildWelcomeMessage(
											approvedResult.request,
											approvedResult.created,
										),
									)}`}
									rel="noreferrer"
									target="_blank"
								>
									<MessageCircleIcon className="size-4" />
									Enviar bienvenida por WhatsApp
								</a>
								<Button
									onClick={async () => {
										try {
											await navigator.clipboard.writeText(
												buildWelcomeMessage(
													approvedResult.request,
													approvedResult.created,
												),
											);
											toast.success("Mensaje copiado al portapapeles.");
										} catch {
											toast.error("No se pudo copiar.");
										}
									}}
									variant="outline"
								>
									<CopyIcon className="size-4" />
									Copiar
								</Button>
							</div>
						</div>
					) : null}

					<DialogFooter>
						<Button onClick={() => setApprovedResult(null)} variant="secondary">
							Listo
						</Button>
					</DialogFooter>
				</DialogContent>
			</Dialog>
		</div>
	);
}
