import { useEffect, useMemo, useState, type FormEvent } from "react";
import {
	ArrowLeftIcon,
	Building2Icon,
	CheckCircle2Icon,
	CheckIcon,
	CopyIcon,
	CreditCardIcon,
	MessageCircleIcon,
	SparklesIcon,
	TruckIcon,
	UserIcon,
} from "lucide-react";
import { toast } from "sonner";
import { Logo } from "@/components/logo";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Textarea } from "@/components/ui/textarea";

const WHATSAPP_NUMBER = "584121640277";

type PlanType = "TRIAL" | "PAID";
type PaymentMethod = "PAGO_MOVIL" | "TRANSFERENCIA" | "BINANCE";

type PaymentInfoOut = {
	pago_movil: {
		bank?: string;
		phone?: string;
		id?: string;
		holder?: string;
	} | null;
	transferencia: {
		bank?: string;
		account?: string;
		id?: string;
		holder?: string;
	} | null;
	binance: {
		pay_id?: string;
		email?: string;
		wallet?: string;
		network?: string;
	} | null;
};

type PaymentFieldRow = {
	key: string;
	label: string;
	value: string;
};

type RegistrationSubmittedOut = {
	id: string;
	company_name: string;
	tax_id: string;
	max_trucks: number;
	plan_type: string;
	payment_amount_usd: number;
	status: string;
	created_at: string;
};

function calculateMonthlyUsd(trucks: number): number {
	const n = Math.max(1, Math.min(500, Math.floor(trucks || 1)));
	if (n >= 10) return n * 12;
	return Math.max(30, n * 15);
}

const PAYMENT_LABELS: Record<PaymentMethod, string> = {
	PAGO_MOVIL: "Pago Móvil",
	TRANSFERENCIA: "Transferencia",
	BINANCE: "Binance",
};

function buildPaymentRows(
	method: PaymentMethod,
	info: PaymentInfoOut | null,
): PaymentFieldRow[] {
	if (!info) return [];
	if (method === "PAGO_MOVIL" && info.pago_movil) {
		const rows: PaymentFieldRow[] = [];
		if (info.pago_movil.bank) rows.push({ key: "pm-bank", label: "Banco", value: info.pago_movil.bank });
		if (info.pago_movil.phone) rows.push({ key: "pm-phone", label: "Teléfono", value: info.pago_movil.phone });
		if (info.pago_movil.id) rows.push({ key: "pm-id", label: "Cédula / RIF", value: info.pago_movil.id });
		if (info.pago_movil.holder) rows.push({ key: "pm-holder", label: "Titular", value: info.pago_movil.holder });
		return rows;
	}
	if (method === "TRANSFERENCIA" && info.transferencia) {
		const rows: PaymentFieldRow[] = [];
		if (info.transferencia.bank) rows.push({ key: "tr-bank", label: "Banco", value: info.transferencia.bank });
		if (info.transferencia.account) rows.push({ key: "tr-account", label: "N.º de cuenta", value: info.transferencia.account });
		if (info.transferencia.id) rows.push({ key: "tr-id", label: "Cédula / RIF", value: info.transferencia.id });
		if (info.transferencia.holder) rows.push({ key: "tr-holder", label: "Titular", value: info.transferencia.holder });
		return rows;
	}
	if (method === "BINANCE" && info.binance) {
		const rows: PaymentFieldRow[] = [];
		if (info.binance.pay_id) rows.push({ key: "bn-payid", label: "Binance Pay ID", value: info.binance.pay_id });
		if (info.binance.email) rows.push({ key: "bn-email", label: "Correo Binance", value: info.binance.email });
		if (info.binance.wallet) {
			const net = info.binance.network ? ` (${info.binance.network})` : "";
			rows.push({ key: "bn-wallet", label: `Wallet USDT${net}`, value: info.binance.wallet });
		}
		return rows;
	}
	return [];
}

export function RegisterForm() {
	const [planType, setPlanType] = useState<PlanType>("TRIAL");
	const [companyName, setCompanyName] = useState("");
	const [taxId, setTaxId] = useState("");
	const [maxTrucks, setMaxTrucks] = useState("2");

	const [contactName, setContactName] = useState("");
	const [adminCedula, setAdminCedula] = useState("");
	const [adminPin, setAdminPin] = useState("");
	const [confirmPin, setConfirmPin] = useState("");
	const [contactEmail, setContactEmail] = useState("");
	const [contactPhone, setContactPhone] = useState("");

	const [paymentMethod, setPaymentMethod] = useState<PaymentMethod>("PAGO_MOVIL");
	const [paymentReference, setPaymentReference] = useState("");
	const [notes, setNotes] = useState("");
	const [acceptedTerms, setAcceptedTerms] = useState(false);

	const [paymentInfo, setPaymentInfo] = useState<PaymentInfoOut | null>(null);
	const [copiedKey, setCopiedKey] = useState<string | null>(null);

	const [busy, setBusy] = useState(false);
	const [error, setError] = useState<string | null>(null);

	useEffect(() => {
		let cancelled = false;
		fetch("/api/v1/public/payment-info")
			.then((res) => (res.ok ? res.json() : null))
			.then((data: PaymentInfoOut | null) => {
				if (!cancelled && data) setPaymentInfo(data);
			})
			.catch(() => {
				/* optional info, ignore network errors */
			});
		return () => {
			cancelled = true;
		};
	}, []);

	async function copyValue(key: string, value: string, label: string) {
		try {
			await navigator.clipboard.writeText(value);
			setCopiedKey(key);
			toast.success(`${label} copiado.`);
			window.setTimeout(() => {
				setCopiedKey((current) => (current === key ? null : current));
			}, 1500);
		} catch {
			toast.error("No se pudo copiar al portapapeles.");
		}
	}
	const [submitted, setSubmitted] = useState<RegistrationSubmittedOut | null>(null);

	const parsedTrucks = useMemo(() => {
		const n = Number.parseInt(maxTrucks, 10);
		return Number.isFinite(n) && n >= 1 ? Math.min(500, n) : 1;
	}, [maxTrucks]);

	const monthlyUsd = useMemo(
		() => calculateMonthlyUsd(parsedTrucks),
		[parsedTrucks],
	);

	async function onSubmit(event: FormEvent<HTMLFormElement>) {
		event.preventDefault();
		if (busy) return;
		setError(null);

		const cleanPin = adminPin.trim();
		if (!/^\d{4}$/.test(cleanPin)) {
			setError("El PIN debe tener exactamente 4 dígitos numéricos.");
			return;
		}
		if (cleanPin !== confirmPin.trim()) {
			setError("Los dos PIN no coinciden. Revíselos e intente de nuevo.");
			return;
		}
		if (!acceptedTerms) {
			setError("Debe aceptar los Términos de servicio y la Política de privacidad.");
			return;
		}
		if (planType === "PAID" && paymentReference.trim().length < 4) {
			setError("Ingrese el número de referencia del pago (mínimo 4 caracteres).");
			return;
		}

		setBusy(true);
		try {
			const res = await fetch("/api/v1/public/register", {
				method: "POST",
				headers: { "Content-Type": "application/json" },
				body: JSON.stringify({
					company_name: companyName.trim(),
					tax_id: taxId.trim(),
					contact_name: contactName.trim(),
					contact_email: contactEmail.trim(),
					contact_phone: contactPhone.trim(),
					admin_cedula: adminCedula.trim(),
					admin_pin: cleanPin,
					max_trucks: parsedTrucks,
					plan_type: planType,
					payment_method: planType === "PAID" ? paymentMethod : null,
					payment_reference:
						planType === "PAID" ? paymentReference.trim() : null,
					notes: notes.trim() || null,
					accepted_terms: acceptedTerms,
				}),
			});

			const data = await res.json().catch(() => ({}));
			if (!res.ok) {
				const detail =
					typeof data?.detail === "string"
						? data.detail
						: "No se pudo enviar la solicitud. Revise los datos.";
				setError(detail);
				return;
			}
			setSubmitted(data as RegistrationSubmittedOut);
		} catch {
			setError("Error de conexión con el servidor. Intente de nuevo.");
		} finally {
			setBusy(false);
		}
	}

	if (submitted) {
		const shortId = submitted.id.slice(0, 8).toUpperCase();
		const whatsappMsg =
			submitted.plan_type === "PAID"
				? `Hola, acabo de enviar mi planilla de registro en Rutiva (#${shortId}) para ${submitted.company_name} (${submitted.tax_id}) por ${submitted.max_trucks} camiones ($${submitted.payment_amount_usd}). Ref: ${paymentReference.trim()}. Adjunto mi comprobante.`
				: `Hola, acabo de enviar mi solicitud de prueba de 30 días en Rutiva (#${shortId}) para ${submitted.company_name} (${submitted.tax_id}) con ${submitted.max_trucks} camiones.`;
		const whatsappUrl = `https://wa.me/${WHATSAPP_NUMBER}?text=${encodeURIComponent(whatsappMsg)}`;

		return (
			<div className="flex min-h-svh items-center justify-center bg-muted/30 p-4">
				<div className="w-full max-w-md space-y-6 rounded-xl border bg-card p-8 text-center shadow-sm">
					<div className="mx-auto flex size-12 items-center justify-center rounded-full bg-emerald-100 text-emerald-700 dark:bg-emerald-950/60 dark:text-emerald-300">
						<CheckCircle2Icon className="size-6" />
					</div>
					<div className="space-y-1.5">
						<h1 className="font-heading font-semibold text-xl">
							¡Solicitud enviada!
						</h1>
						<p className="text-muted-foreground text-sm">
							Recibimos los datos de <b className="text-foreground">{submitted.company_name}</b>.
							{submitted.plan_type === "PAID"
								? " Verificaremos tu pago y activaremos tu cuenta en breve."
								: " Revisaremos tu solicitud y activaremos tu prueba de 30 días en breve."}
						</p>
					</div>

					<div className="space-y-2 rounded-lg border bg-muted/30 p-4 text-left text-xs">
						<div className="flex justify-between">
							<span className="text-muted-foreground">Folio</span>
							<span className="font-mono font-semibold">#{shortId}</span>
						</div>
						<div className="flex justify-between">
							<span className="text-muted-foreground">Empresa / RIF</span>
							<span className="font-medium">
								{submitted.company_name} ({submitted.tax_id})
							</span>
						</div>
						<div className="flex justify-between">
							<span className="text-muted-foreground">Plan</span>
							<span className="font-medium">
								{submitted.plan_type === "PAID"
									? `Mensual · $${submitted.payment_amount_usd}/mes`
									: "Prueba gratis 30 días"}
							</span>
						</div>
						<div className="flex justify-between">
							<span className="text-muted-foreground">Camiones</span>
							<span className="font-medium">{submitted.max_trucks}</span>
						</div>
						<div className="flex justify-between">
							<span className="text-muted-foreground">Tu cédula de acceso</span>
							<span className="font-mono font-medium">{adminCedula.trim()}</span>
						</div>
					</div>

					<div className="space-y-2.5">
						<a
							className="inline-flex w-full items-center justify-center gap-2 rounded-lg bg-emerald-600 px-4 py-2.5 font-medium text-sm text-white transition-colors hover:bg-emerald-700"
							href={whatsappUrl}
							rel="noreferrer"
							target="_blank"
						>
							<MessageCircleIcon className="size-4" />
							{submitted.plan_type === "PAID"
								? "Enviar comprobante por WhatsApp"
								: "Avisar por WhatsApp para activar más rápido"}
						</a>
						<a
							className="inline-flex w-full items-center justify-center gap-1.5 rounded-lg border px-4 py-2 text-muted-foreground text-sm hover:bg-muted/60 hover:text-foreground"
							href="#/"
						>
							<ArrowLeftIcon className="size-4" />
							Volver al inicio de sesión
						</a>
					</div>
				</div>
			</div>
		);
	}

	return (
		<div className="flex min-h-svh items-center justify-center bg-muted/30 px-4 py-8">
			<div className="w-full max-w-2xl space-y-6 rounded-xl border bg-card p-6 shadow-sm sm:p-8">
				<div className="flex flex-wrap items-center justify-between gap-3 border-b pb-4">
					<div className="space-y-1">
						<Logo className="text-2xl text-foreground" />
						<p className="text-muted-foreground text-sm">
							Planilla de registro de empresa y solicitud de licencia
						</p>
					</div>
					<a
						className="inline-flex items-center gap-1.5 text-muted-foreground text-xs underline-offset-4 hover:text-foreground hover:underline"
						href="#/"
					>
						<ArrowLeftIcon className="size-3.5" />
						Ya tengo cuenta
					</a>
				</div>

				<form className="space-y-6" onSubmit={onSubmit}>
					{/* Plan selector */}
					<div className="space-y-2">
						<label className="font-medium text-sm">
							1. ¿Cómo desea comenzar?
						</label>
						<div className="grid gap-3 sm:grid-cols-2">
							<button
								className={`flex flex-col items-start gap-1 rounded-lg border p-3.5 text-left transition-colors ${
									planType === "TRIAL"
										? "border-primary bg-primary/5 ring-1 ring-primary"
										: "hover:bg-muted/50"
								}`}
								onClick={() => setPlanType("TRIAL")}
								type="button"
							>
								<div className="flex w-full items-center justify-between">
									<span className="flex items-center gap-1.5 font-medium text-sm">
										<SparklesIcon className="size-4 text-primary" />
										Prueba gratis 30 días
									</span>
									<Badge variant="secondary">$0</Badge>
								</div>
								<span className="text-muted-foreground text-xs">
									Sin permanencia ni tarjeta. Pruebe Rutiva con su flota real.
								</span>
							</button>

							<button
								className={`flex flex-col items-start gap-1 rounded-lg border p-3.5 text-left transition-colors ${
									planType === "PAID"
										? "border-primary bg-primary/5 ring-1 ring-primary"
										: "hover:bg-muted/50"
								}`}
								onClick={() => setPlanType("PAID")}
								type="button"
							>
								<div className="flex w-full items-center justify-between">
									<span className="flex items-center gap-1.5 font-medium text-sm">
										<CreditCardIcon className="size-4 text-primary" />
										Plan mensual (ya pagué)
									</span>
									<Badge variant="default">${monthlyUsd}/mes</Badge>
								</div>
								<span className="text-muted-foreground text-xs">
									Pago Móvil, transferencia o Binance. Reporte su referencia.
								</span>
							</button>
						</div>
					</div>

					{/* Company details */}
					<div className="space-y-3">
						<div className="flex items-center gap-1.5 font-medium text-sm">
							<Building2Icon className="size-4 text-primary" />
							2. Datos de la empresa
						</div>
						<div className="grid gap-3 sm:grid-cols-3">
							<div className="space-y-1.5 sm:col-span-2">
								<label className="text-xs font-medium" htmlFor="reg-company">
									Razón social o nombre comercial *
								</label>
								<Input
									id="reg-company"
									onChange={(e) => setCompanyName(e.target.value)}
									placeholder="Ej. Distribuidora El Llano C.A."
									required
									value={companyName}
								/>
							</div>
							<div className="space-y-1.5">
								<label className="text-xs font-medium" htmlFor="reg-rif">
									RIF *
								</label>
								<Input
									id="reg-rif"
									onChange={(e) => setTaxId(e.target.value)}
									placeholder="J-12345678-9"
									required
									value={taxId}
								/>
							</div>
						</div>

						<div className="flex flex-wrap items-center justify-between gap-3 rounded-lg border bg-muted/25 px-3.5 py-2.5">
							<div className="flex items-center gap-2">
								<TruckIcon className="size-4 text-muted-foreground" />
								<div>
									<label className="block font-medium text-xs" htmlFor="reg-trucks">
										Cantidad de camiones *
									</label>
									<span className="text-[11px] text-muted-foreground">
										$15/camión (mín. $30/mes) · Desde 10 camiones: $12/camión
									</span>
								</div>
							</div>
							<div className="flex items-center gap-3">
								<Input
									className="w-20 text-center font-mono"
									id="reg-trucks"
									max={500}
									min={1}
									onChange={(e) => setMaxTrucks(e.target.value)}
									required
									type="number"
									value={maxTrucks}
								/>
								<div className="text-right">
									<div className="font-mono font-semibold text-sm">
										{planType === "TRIAL" ? "$0" : `$${monthlyUsd}`}
									</div>
									<div className="text-[11px] text-muted-foreground">
										{planType === "TRIAL"
											? `luego $${monthlyUsd}/mes`
											: "total mensual"}
									</div>
								</div>
							</div>
						</div>
					</div>

					{/* Admin user & contact */}
					<div className="space-y-3">
						<div className="flex items-center gap-1.5 font-medium text-sm">
							<UserIcon className="size-4 text-primary" />
							3. Usuario administrador y contacto
						</div>
						<p className="text-muted-foreground text-xs">
							Con esta cédula y PIN entrará al panel apenas aprobemos su solicitud.
						</p>
						<div className="grid gap-3 sm:grid-cols-2">
							<div className="space-y-1.5">
								<label className="text-xs font-medium" htmlFor="reg-name">
									Nombre completo *
								</label>
								<Input
									id="reg-name"
									onChange={(e) => setContactName(e.target.value)}
									placeholder="Ej. Carlos Pérez"
									required
									value={contactName}
								/>
							</div>
							<div className="space-y-1.5">
								<label className="text-xs font-medium" htmlFor="reg-cedula">
									Cédula (usuario de acceso) *
								</label>
								<Input
									id="reg-cedula"
									inputMode="numeric"
									onChange={(e) => setAdminCedula(e.target.value)}
									placeholder="Ej. 18456789"
									required
									value={adminCedula}
								/>
							</div>
							<div className="space-y-1.5">
								<label className="text-xs font-medium" htmlFor="reg-pin">
									PIN de acceso (4 dígitos) *
								</label>
								<Input
									id="reg-pin"
									inputMode="numeric"
									maxLength={4}
									onChange={(e) =>
										setAdminPin(e.target.value.replace(/\D/g, "").slice(0, 4))
									}
									placeholder="••••"
									required
									type="password"
									value={adminPin}
								/>
							</div>
							<div className="space-y-1.5">
								<label className="text-xs font-medium" htmlFor="reg-pin2">
									Confirmar PIN *
								</label>
								<Input
									id="reg-pin2"
									inputMode="numeric"
									maxLength={4}
									onChange={(e) =>
										setConfirmPin(e.target.value.replace(/\D/g, "").slice(0, 4))
									}
									placeholder="••••"
									required
									type="password"
									value={confirmPin}
								/>
							</div>
							<div className="space-y-1.5">
								<label className="text-xs font-medium" htmlFor="reg-email">
									Correo electrónico *
								</label>
								<Input
									id="reg-email"
									onChange={(e) => setContactEmail(e.target.value)}
									placeholder="admin@empresa.com"
									required
									type="email"
									value={contactEmail}
								/>
							</div>
							<div className="space-y-1.5">
								<label className="text-xs font-medium" htmlFor="reg-phone">
									WhatsApp / Teléfono *
								</label>
								<Input
									id="reg-phone"
									onChange={(e) => setContactPhone(e.target.value)}
									placeholder="Ej. 0412-1234567"
									required
									type="tel"
									value={contactPhone}
								/>
							</div>
						</div>
					</div>

					{/* Payment details (only for PAID) */}
					{planType === "PAID" ? (() => {
						const paymentRows = buildPaymentRows(paymentMethod, paymentInfo);
						const methodLabel = PAYMENT_LABELS[paymentMethod];
						const askPaymentWaUrl = `https://wa.me/${WHATSAPP_NUMBER}?text=${encodeURIComponent(
							`Hola, quiero los datos de ${methodLabel} para pagar $${monthlyUsd} USD de Rutiva (${parsedTrucks} camiones).`,
						)}`;
						return (
							<div className="space-y-4 rounded-lg border bg-muted/20 p-4">
								<div className="flex flex-wrap items-center justify-between gap-2">
									<div className="flex items-center gap-1.5 font-medium text-sm">
										<CreditCardIcon className="size-4 text-primary" />
										4. Datos del pago (${monthlyUsd} USD)
									</div>
									<span className="text-[11px] text-muted-foreground">
										Elige tu método y reporta la referencia
									</span>
								</div>

								{/* Method selector pills */}
								<div className="grid grid-cols-3 gap-2">
									{(Object.keys(PAYMENT_LABELS) as PaymentMethod[]).map((m) => {
										const active = paymentMethod === m;
										return (
											<button
												className={`rounded-lg border px-3 py-2 text-center text-xs font-medium transition-colors ${
													active
														? "border-primary bg-primary text-primary-foreground shadow-xs"
														: "bg-background text-foreground hover:bg-muted/70"
												}`}
												key={m}
												onClick={() => setPaymentMethod(m)}
												type="button"
											>
												{PAYMENT_LABELS[m]}
											</button>
										);
									})}
								</div>

								{/* Copyable account details card */}
								{paymentRows.length > 0 ? (
									<div className="space-y-2 rounded-lg border bg-background p-3.5">
										<div className="flex items-center justify-between gap-2 border-b pb-2">
											<span className="font-medium text-xs text-foreground">
												Datos para {methodLabel} · <b className="text-primary">${monthlyUsd} USD</b>
											</span>
											<button
												className="inline-flex items-center gap-1 rounded-md px-2 py-1 text-[11px] font-medium text-muted-foreground transition-colors hover:bg-muted hover:text-foreground"
												onClick={() => {
													const allText = paymentRows
														.map((r) => `${r.label}: ${r.value}`)
														.join("\n");
													void copyValue(`all-${paymentMethod}`, allText, "Datos de pago");
												}}
												type="button"
											>
												{copiedKey === `all-${paymentMethod}` ? (
													<CheckIcon className="size-3.5 text-emerald-600" />
												) : (
													<CopyIcon className="size-3.5" />
												)}
												Copiar todo
											</button>
										</div>

										<div className="divide-y">
											{paymentRows.map((row) => (
												<div
													className="flex items-center justify-between gap-2 py-1.5 text-xs"
													key={row.key}
												>
													<div className="min-w-0">
														<span className="block text-[11px] text-muted-foreground">
															{row.label}
														</span>
														<span className="block break-all font-mono font-medium text-foreground">
															{row.value}
														</span>
													</div>
													<button
														aria-label={`Copiar ${row.label}`}
														className="inline-flex shrink-0 items-center gap-1 rounded-md border px-2 py-1 text-[11px] font-medium text-muted-foreground transition-colors hover:bg-muted hover:text-foreground"
														onClick={() => void copyValue(row.key, row.value, row.label)}
														type="button"
													>
														{copiedKey === row.key ? (
															<>
																<CheckIcon className="size-3 text-emerald-600" />
																Copiado
															</>
														) : (
															<>
																<CopyIcon className="size-3" />
																Copiar
															</>
														)}
													</button>
												</div>
											))}
										</div>
									</div>
								) : (
									<div className="flex flex-wrap items-center justify-between gap-2 rounded-lg border border-dashed bg-background/70 px-3.5 py-2.5 text-xs">
										<span className="text-muted-foreground">
											¿Aún no tienes los datos de <b className="text-foreground">{methodLabel}</b>?
										</span>
										<a
											className="inline-flex items-center gap-1.5 font-medium text-primary underline-offset-4 hover:underline"
											href={askPaymentWaUrl}
											rel="noreferrer"
											target="_blank"
										>
											<MessageCircleIcon className="size-3.5" />
											Solicitar datos por WhatsApp
										</a>
									</div>
								)}

								<div className="space-y-1.5">
									<label className="text-xs font-medium" htmlFor="reg-ref">
										Número de referencia / TxID *
									</label>
									<Input
										id="reg-ref"
										onChange={(e) => setPaymentReference(e.target.value)}
										placeholder={
											paymentMethod === "BINANCE"
												? "Ej. Order ID o TxID de Binance"
												: "Ej. 00482910 (últimos dígitos o referencia)"
										}
										required
										value={paymentReference}
									/>
								</div>

								<div className="space-y-1.5">
									<label className="text-xs font-medium" htmlFor="reg-notes">
										Notas adicionales (opcional)
									</label>
									<Textarea
										id="reg-notes"
										onChange={(e) => setNotes(e.target.value)}
										placeholder="Banco emisor, titular de la cuenta o cualquier observación…"
										rows={2}
										value={notes}
									/>
								</div>
							</div>
						);
					})() : null}

					{/* Terms checkbox */}
					<label className="flex cursor-pointer items-start gap-2.5 text-xs text-muted-foreground">
						<input
							checked={acceptedTerms}
							className="mt-0.5 size-4 rounded border-input accent-primary"
							onChange={(e) => setAcceptedTerms(e.target.checked)}
							type="checkbox"
						/>
						<span>
							Acepto los{" "}
							<a
								className="font-medium text-foreground underline underline-offset-4"
								href="/terminos.html"
								rel="noreferrer"
								target="_blank"
							>
								Términos de servicio
							</a>{" "}
							y la{" "}
							<a
								className="font-medium text-foreground underline underline-offset-4"
								href="/privacidad.html"
								rel="noreferrer"
								target="_blank"
							>
								Política de privacidad
							</a>{" "}
							de Rutiva.
						</span>
					</label>

					{error ? (
						<p className="rounded-md bg-destructive/10 px-3 py-2 text-destructive text-sm">
							{error}
						</p>
					) : null}

					<Button className="w-full" disabled={busy} size="lg" type="submit">
						{busy
							? "Enviando solicitud…"
							: planType === "PAID"
								? `Enviar planilla y reporte de pago ($${monthlyUsd})`
								: "Enviar solicitud de prueba gratis (30 días)"}
					</Button>
				</form>
			</div>
		</div>
	);
}
