import { useEffect, useState } from "react";
import { toast } from "sonner";
import { CheckIcon, CopyIcon, KeyRoundIcon, RefreshCwIcon, ShieldAlertIcon } from "lucide-react";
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
import { Label } from "@/components/ui/label";
import {
	Select,
	SelectContent,
	SelectItem,
	SelectTrigger,
	SelectValue,
} from "@/components/ui/select";
import type { Role } from "@/lib/api";
import { todayISO } from "@/lib/format";
import { errorMessage } from "@/lib/mutate";
import {
	addDays,
	addMonths,
	platformApi,
	type CompanyCreatedOut,
	type CompanyOut,
} from "@/lib/platform";

export function CopyField({ label, value }: { label: string; value: string }) {
	const [copied, setCopied] = useState(false);

	useEffect(() => {
		if (!copied) return;
		const timer = setTimeout(() => setCopied(false), 1800);
		return () => clearTimeout(timer);
	}, [copied]);

	async function copy() {
		try {
			await navigator.clipboard.writeText(value);
			setCopied(true);
		} catch {
			toast.error("No se pudo copiar. Seleccione el texto manualmente.");
		}
	}

	return (
		<div className="grid gap-1">
			<Label className="text-muted-foreground text-xs uppercase">{label}</Label>
			<div className="flex items-center gap-2">
				<code className="flex-1 truncate rounded-md border bg-muted/40 px-2 py-1.5 font-mono text-sm">
					{value}
				</code>
				<Button onClick={() => void copy()} size="icon" type="button" variant="outline">
					{copied ? <CheckIcon /> : <CopyIcon />}
				</Button>
			</div>
		</div>
	);
}

export function NewCompanyDialog({
	open,
	onOpenChange,
	onCreated,
}: {
	open: boolean;
	onOpenChange: (open: boolean) => void;
	onCreated: () => void;
}) {
	const [name, setName] = useState("");
	const [taxId, setTaxId] = useState("");
	const [maxTrucks, setMaxTrucks] = useState("5");
	const [expiration, setExpiration] = useState(() => addDays(30));
	const [adminName, setAdminName] = useState("");
	const [adminCedula, setAdminCedula] = useState("");
	const [adminPin, setAdminPin] = useState("");
	const [saving, setSaving] = useState(false);
	const [created, setCreated] = useState<CompanyCreatedOut | null>(null);

	useEffect(() => {
		if (!open) return;
		setName("");
		setTaxId("");
		setMaxTrucks("5");
		setExpiration(addDays(30));
		setAdminName("");
		setAdminCedula("");
		setAdminPin("");
		setCreated(null);
	}, [open]);

	async function submit() {
		const trucks = Number.parseInt(maxTrucks, 10);
		if (name.trim().length < 2) {
			toast.error("El nombre de la empresa es obligatorio");
			return;
		}
		if (taxId.trim().length < 3) {
			toast.error("El RIF es obligatorio");
			return;
		}
		if (!Number.isFinite(trucks) || trucks < 1) {
			toast.error("El tope de camiones debe ser 1 o más");
			return;
		}
		if (adminName.trim().length < 3) {
			toast.error("El nombre del administrador es obligatorio");
			return;
		}
		if (adminCedula.trim().length < 3) {
			toast.error("La cédula del administrador es obligatoria");
			return;
		}
		if (!/^\d{4}$/.test(adminPin)) {
			toast.error("El PIN del administrador debe tener 4 dígitos");
			return;
		}

		setSaving(true);
		try {
			const result = await platformApi<CompanyCreatedOut>("/api/v1/platform/companies", {
				method: "POST",
				body: {
					name: name.trim(),
					tax_id: taxId.trim(),
					max_trucks: trucks,
					expiration_date: expiration,
					admin_cedula: adminCedula.trim(),
					admin_full_name: adminName.trim(),
					admin_pin: adminPin,
				},
			});
			setCreated(result);
			onCreated();
		} catch (err) {
			toast.error(errorMessage(err));
		} finally {
			setSaving(false);
		}
	}

	if (created) {
		const appUrl =
			typeof window !== "undefined"
				? `${window.location.origin}/app`
				: "https://rutascan.onrender.com/app";
		const whatsappMsg = `Bienvenido a Rutiva. Tu cuenta de ${created.name} está activa.
Panel web: ${appUrl}
Usuario (Cédula): ${adminCedula} · PIN: ${adminPin}
License Key (para la app móvil): ${created.license_key}
Tope: ${created.max_trucks} camiones
Vence: ${created.expiration_date}`;

		return (
			<Dialog onOpenChange={onOpenChange} open={open}>
				<DialogContent className="sm:max-w-lg">
					<DialogHeader>
						<DialogTitle>Empresa creada</DialogTitle>
						<DialogDescription>
							Guarde esta clave de licencia: es la que se configura en el panel de
							la empresa y en la app del conductor.
						</DialogDescription>
					</DialogHeader>

					<div className="grid gap-3">
						<CopyField label="Empresa" value={created.name} />
						<CopyField label="Clave de licencia" value={created.license_key} />
						<CopyField label="Vence" value={created.expiration_date} />
						<CopyField label="Tope de camiones" value={String(created.max_trucks)} />
					</div>

					<div className="rounded-lg border border-amber-300/60 bg-amber-50 p-3 text-amber-900 text-xs dark:bg-amber-950/30 dark:text-amber-200">
						<strong>Envía esto por WhatsApp al cliente:</strong>
					</div>
					<div className="rounded-lg border bg-muted/40 p-3 font-mono text-xs whitespace-pre-wrap">
						{whatsappMsg}
					</div>
					<div className="flex justify-end gap-2">
						<Button
							onClick={async () => {
								try {
									await navigator.clipboard.writeText(whatsappMsg);
									toast.success("Mensaje copiado al portapapeles");
								} catch {
									toast.error("No se pudo copiar");
								}
							}}
							size="sm"
							variant="outline"
						>
							<CopyIcon />
							Copiar mensaje WhatsApp
						</Button>
						<Button onClick={() => onOpenChange(false)}>Listo</Button>
					</div>
				</DialogContent>
			</Dialog>
		);
	}

	return (
		<Dialog onOpenChange={onOpenChange} open={open}>
			<DialogContent className="max-h-[88vh] overflow-y-auto sm:max-w-2xl">
				<DialogHeader>
					<DialogTitle>Nueva empresa (cuenta)</DialogTitle>
					<DialogDescription>
						Crea la empresa, genera su licencia y registra su primer usuario administrador.
					</DialogDescription>
				</DialogHeader>

				<div className="grid gap-4 sm:grid-cols-2">
					<div className="grid gap-1.5">
						<Label htmlFor="nc-name">Empresa *</Label>
						<Input
							id="nc-name"
							onChange={(event) => setName(event.target.value)}
							placeholder="Transportes El Progreso S.A."
							value={name}
						/>
					</div>
					<div className="grid gap-1.5">
						<Label htmlFor="nc-tax">RIF *</Label>
						<Input
							id="nc-tax"
							onChange={(event) => setTaxId(event.target.value)}
							placeholder="J-30845672-1"
							value={taxId}
						/>
					</div>
					<div className="grid gap-1.5">
						<Label htmlFor="nc-trucks">Tope de camiones *</Label>
						<Input
							id="nc-trucks"
							min={1}
							onChange={(event) => setMaxTrucks(event.target.value)}
							type="number"
							value={maxTrucks}
						/>
						<span className="text-muted-foreground text-xs">
							Define también cuántos dispositivos móviles pueden operar.
						</span>
					</div>
					<div className="grid gap-1.5">
						<Label htmlFor="nc-exp">Vence *</Label>
						<Input
							id="nc-exp"
							onChange={(event) => setExpiration(event.target.value)}
							type="date"
							value={expiration}
						/>
						<div className="flex flex-wrap gap-1 pt-0.5">
							<Button
								className="h-6 px-2 text-[11px]"
								onClick={() => setExpiration(addDays(15))}
								size="sm"
								type="button"
								variant="secondary"
							>
								15 días
							</Button>
							<Button
								className="h-6 px-2 text-[11px]"
								onClick={() => setExpiration(addDays(30))}
								size="sm"
								type="button"
								variant="secondary"
							>
								30 días
							</Button>
							<Button
								className="h-6 px-2 text-[11px]"
								onClick={() => setExpiration(addMonths(3))}
								size="sm"
								type="button"
								variant="secondary"
							>
								3 meses
							</Button>
							<Button
								className="h-6 px-2 text-[11px]"
								onClick={() => setExpiration(addMonths(12))}
								size="sm"
								type="button"
								variant="secondary"
							>
								1 año
							</Button>
						</div>
					</div>

					<div className="grid gap-1.5 sm:col-span-2">
						<Label htmlFor="nc-admin">Nombre del administrador *</Label>
						<Input
							id="nc-admin"
							onChange={(event) => setAdminName(event.target.value)}
							placeholder="Ana Admin"
							value={adminName}
						/>
					</div>
					<div className="grid gap-1.5">
						<Label htmlFor="nc-cedula">Cédula del administrador *</Label>
						<Input
							id="nc-cedula"
							inputMode="numeric"
							onChange={(event) => setAdminCedula(event.target.value)}
							placeholder="Ej. 12345678"
							value={adminCedula}
						/>
					</div>
					<div className="grid gap-1.5">
						<Label htmlFor="nc-pin">PIN inicial (4 dígitos) *</Label>
						<Input
							className="text-center font-bold tracking-[0.5em]"
							id="nc-pin"
							inputMode="numeric"
							maxLength={4}
							onChange={(event) => setAdminPin(event.target.value)}
							placeholder="••••"
							value={adminPin}
						/>
					</div>
				</div>

				<DialogFooter>
					<Button onClick={() => onOpenChange(false)} variant="outline">
						Cancelar
					</Button>
					<Button disabled={saving} onClick={() => void submit()}>
						{saving ? "Creando…" : "Crear empresa"}
					</Button>
				</DialogFooter>
			</DialogContent>
		</Dialog>
	);
}

export function LicenseDialog({
	company,
	onClose,
	onSaved,
}: {
	company: CompanyOut | null;
	onClose: () => void;
	onSaved: () => void;
}) {
	const [name, setName] = useState("");
	const [taxId, setTaxId] = useState("");
	const [status, setStatus] = useState("ACTIVE");
	const [expiration, setExpiration] = useState(todayISO());
	const [maxTrucks, setMaxTrucks] = useState("5");
	const [active, setActive] = useState(true);
	const [licenseKey, setLicenseKey] = useState("");
	const [saving, setSaving] = useState(false);
	const [rotating, setRotating] = useState(false);
	const [confirmRotate, setConfirmRotate] = useState(false);

	useEffect(() => {
		if (!company) return;
		setName(company.name);
		setTaxId(company.tax_id);
		setStatus(company.subscription_status);
		setExpiration(company.expiration_date);
		setMaxTrucks(String(company.max_trucks));
		setActive(company.is_active);
		setLicenseKey(company.license_key);
		setConfirmRotate(false);
	}, [company]);

	async function save(override?: Record<string, unknown>) {
		if (!company) return;
		const trucks = Number.parseInt(maxTrucks, 10);
		if (!override) {
			if (name.trim().length < 2) {
				toast.error("El nombre de la empresa debe tener al menos 2 caracteres");
				return;
			}
			if (taxId.trim().length < 3) {
				toast.error("El RIF debe tener al menos 3 caracteres");
				return;
			}
			if (!Number.isFinite(trucks) || trucks < 1) {
				toast.error("El tope de camiones debe ser 1 o más");
				return;
			}
		}
		setSaving(true);
		try {
			await platformApi(`/api/v1/platform/companies/${company.id}`, {
				method: "PATCH",
				body: override ?? {
					name: name.trim(),
					tax_id: taxId.trim(),
					subscription_status: status,
					expiration_date: expiration,
					max_trucks: trucks,
					is_active: active,
				},
			});
			toast.success("Empresa y licencia actualizadas");
			onClose();
			onSaved();
		} catch (err) {
			toast.error(errorMessage(err));
		} finally {
			setSaving(false);
		}
	}

	async function rotateKey() {
		if (!company || rotating) return;
		setRotating(true);
		try {
			const updated = await platformApi<CompanyOut>(
				`/api/v1/platform/companies/${company.id}/rotate-license`,
				{ method: "POST" },
			);
			setLicenseKey(updated.license_key);
			setConfirmRotate(false);
			toast.success("Nueva clave de licencia generada");
			onSaved();
		} catch (err) {
			toast.error(errorMessage(err));
		} finally {
			setRotating(false);
		}
	}

	return (
		<Dialog onOpenChange={(next) => (next ? undefined : onClose())} open={company !== null}>
			<DialogContent className="max-h-[90vh] overflow-y-auto sm:max-w-xl">
				<DialogHeader>
					<DialogTitle>Editar cuenta · {company?.name ?? ""}</DialogTitle>
					<DialogDescription>
						Modifique datos fiscales, vigencia, estado de suscripción, tope de flota o rote la clave de licencia.
					</DialogDescription>
				</DialogHeader>

				<div className="grid gap-3">
					<CopyField label="Clave de licencia" value={licenseKey} />
					<div className="flex flex-wrap items-center justify-between gap-2 rounded-lg border border-dashed bg-muted/30 px-3 py-2">
						<div className="text-muted-foreground text-xs">
							¿Clave comprometida o filtrada? Puede generar una nueva clave única.
						</div>
						{confirmRotate ? (
							<div className="flex items-center gap-1.5">
								<Button
									disabled={rotating}
									onClick={() => void rotateKey()}
									size="sm"
									variant="destructive"
								>
									<ShieldAlertIcon />
									{rotating ? "Rotando…" : "Confirmar rotación"}
								</Button>
								<Button
									onClick={() => setConfirmRotate(false)}
									size="sm"
									variant="ghost"
								>
									Cancelar
								</Button>
							</div>
						) : (
							<Button
								onClick={() => setConfirmRotate(true)}
								size="sm"
								variant="outline"
							>
								<RefreshCwIcon />
								Rotar licencia
							</Button>
						)}
					</div>
				</div>

				<div className="flex flex-wrap items-center gap-2">
					<span className="text-muted-foreground text-xs">Renovación rápida:</span>
					<Button
						disabled={saving}
						onClick={() => void save({ expiration_date: addMonths(12, expiration) })}
						size="sm"
						variant="secondary"
					>
						+12 meses
					</Button>
					<Button
						disabled={saving}
						onClick={() => void save({ expiration_date: addMonths(3, expiration) })}
						size="sm"
						variant="secondary"
					>
						+3 meses
					</Button>
					<Button
						disabled={saving}
						onClick={() => void save({ expiration_date: addMonths(1, expiration) })}
						size="sm"
						variant="secondary"
					>
						+1 mes
					</Button>
				</div>

				<div className="grid gap-4 border-t pt-4 sm:grid-cols-2">
					<div className="grid gap-1.5">
						<Label htmlFor="lc-name">Nombre de la empresa</Label>
						<Input
							id="lc-name"
							onChange={(event) => setName(event.target.value)}
							value={name}
						/>
					</div>
					<div className="grid gap-1.5">
						<Label htmlFor="lc-tax">RIF</Label>
						<Input
							id="lc-tax"
							onChange={(event) => setTaxId(event.target.value)}
							value={taxId}
						/>
					</div>
					<div className="grid gap-1.5">
						<Label htmlFor="lc-status">Estado de la suscripción</Label>
						<Select onValueChange={setStatus} value={status}>
							<SelectTrigger className="w-full" id="lc-status">
								<SelectValue />
							</SelectTrigger>
							<SelectContent>
								<SelectItem value="ACTIVE">Activa</SelectItem>
								<SelectItem value="SUSPENDED">Suspendida</SelectItem>
							</SelectContent>
						</Select>
					</div>
					<div className="grid gap-1.5">
						<Label htmlFor="lc-exp">Vence</Label>
						<Input
							id="lc-exp"
							onChange={(event) => setExpiration(event.target.value)}
							type="date"
							value={expiration}
						/>
					</div>
					<div className="grid gap-1.5">
						<Label htmlFor="lc-trucks">Tope de camiones</Label>
						<Input
							id="lc-trucks"
							min={1}
							onChange={(event) => setMaxTrucks(event.target.value)}
							type="number"
							value={maxTrucks}
						/>
						<span className="text-muted-foreground text-xs">
							En uso: {company?.trucks_count ?? 0} camiones ·{" "}
							{company?.active_devices ?? 0} dispositivos
						</span>
					</div>
					<div className="grid gap-1.5">
						<Label htmlFor="lc-active">Cuenta</Label>
						<Select
							onValueChange={(value) => setActive(value === "true")}
							value={active ? "true" : "false"}
						>
							<SelectTrigger className="w-full" id="lc-active">
								<SelectValue />
							</SelectTrigger>
							<SelectContent>
								<SelectItem value="true">Habilitada</SelectItem>
								<SelectItem value="false">Deshabilitada</SelectItem>
							</SelectContent>
						</Select>
					</div>
				</div>

				<DialogFooter>
					<Button onClick={onClose} variant="outline">
						Cancelar
					</Button>
					<Button disabled={saving} onClick={() => void save()}>
						{saving ? "Guardando…" : "Guardar cambios"}
					</Button>
				</DialogFooter>
			</DialogContent>
		</Dialog>
	);
}

export function ResetPinDialog({
	user,
	onClose,
	onReset,
}: {
	user: { id: string; full_name: string; user_cedula: string } | null;
	onClose: () => void;
	onReset?: () => void;
}) {
	const [pin, setPin] = useState("");
	const [saving, setSaving] = useState(false);

	useEffect(() => {
		if (user) setPin("");
	}, [user]);

	async function submit() {
		if (!user) return;
		if (!/^\d{4}$/.test(pin)) {
			toast.error("El PIN debe tener exactamente 4 dígitos numéricos");
			return;
		}
		setSaving(true);
		try {
			await platformApi(`/api/v1/platform/users/${user.id}/reset-pin`, {
				method: "POST",
				body: { pin },
			});
			toast.success(`PIN de ${user.full_name} actualizado y desbloqueado`);
			onClose();
			onReset?.();
		} catch (err) {
			toast.error(errorMessage(err));
		} finally {
			setSaving(false);
		}
	}

	return (
		<Dialog onOpenChange={(next) => (next ? undefined : onClose())} open={user !== null}>
			<DialogContent className="sm:max-w-sm">
				<DialogHeader>
					<DialogTitle className="flex items-center gap-2">
						<KeyRoundIcon className="size-4 text-primary" />
						Resetear PIN
					</DialogTitle>
					<DialogDescription>
						{user
							? `${user.full_name} (Cédula ${user.user_cedula}). También limpia cualquier bloqueo temporal por intentos fallidos.`
							: ""}
					</DialogDescription>
				</DialogHeader>

				<div className="grid gap-2 py-2">
					<Label htmlFor="reset-pin-input">Nuevo PIN (4 dígitos)</Label>
					<Input
						autoFocus
						className="text-center font-bold text-lg tracking-[0.6em]"
						id="reset-pin-input"
						inputMode="numeric"
						maxLength={4}
						onChange={(e) => setPin(e.target.value.replace(/\D/g, "").slice(0, 4))}
						placeholder="••••"
						value={pin}
					/>
				</div>

				<DialogFooter>
					<Button onClick={onClose} variant="outline">
						Cancelar
					</Button>
					<Button disabled={saving || pin.length !== 4} onClick={() => void submit()}>
						{saving ? "Guardando…" : "Actualizar PIN"}
					</Button>
				</DialogFooter>
			</DialogContent>
		</Dialog>
	);
}

export function CreateCompanyUserDialog({
	companyId,
	companyName,
	open,
	onOpenChange,
	onCreated,
}: {
	companyId: string;
	companyName: string;
	open: boolean;
	onOpenChange: (open: boolean) => void;
	onCreated: () => void;
}) {
	const [fullName, setFullName] = useState("");
	const [cedula, setCedula] = useState("");
	const [role, setRole] = useState<Role>("ADMIN");
	const [pin, setPin] = useState("");
	const [saving, setSaving] = useState(false);

	useEffect(() => {
		if (!open) return;
		setFullName("");
		setCedula("");
		setRole("ADMIN");
		setPin("");
	}, [open]);

	async function submit() {
		if (fullName.trim().length < 3) {
			toast.error("El nombre completo debe tener al menos 3 caracteres");
			return;
		}
		if (cedula.trim().length < 3) {
			toast.error("La cédula es obligatoria");
			return;
		}
		if (!/^\d{4}$/.test(pin)) {
			toast.error("El PIN debe tener 4 dígitos");
			return;
		}
		setSaving(true);
		try {
			await platformApi(`/api/v1/platform/companies/${companyId}/users`, {
				method: "POST",
				body: {
					user_cedula: cedula.trim(),
					full_name: fullName.trim(),
					role,
					pin,
				},
			});
			toast.success(`Usuario creado en ${companyName}`);
			onOpenChange(false);
			onCreated();
		} catch (err) {
			toast.error(errorMessage(err));
		} finally {
			setSaving(false);
		}
	}

	return (
		<Dialog onOpenChange={onOpenChange} open={open}>
			<DialogContent className="sm:max-w-md">
				<DialogHeader>
					<DialogTitle>Nuevo usuario en {companyName}</DialogTitle>
					<DialogDescription>
						Crea un acceso directo de administrador, bodega o conductor para esta cuenta.
					</DialogDescription>
				</DialogHeader>

				<div className="grid gap-3 py-1">
					<div className="grid gap-1.5">
						<Label htmlFor="cu-name">Nombre completo *</Label>
						<Input
							id="cu-name"
							onChange={(e) => setFullName(e.target.value)}
							placeholder="Carlos Pérez"
							value={fullName}
						/>
					</div>
					<div className="grid gap-3 sm:grid-cols-2">
						<div className="grid gap-1.5">
							<Label htmlFor="cu-cedula">Cédula *</Label>
							<Input
								id="cu-cedula"
								inputMode="numeric"
								onChange={(e) => setCedula(e.target.value)}
								placeholder="19283746"
								value={cedula}
							/>
						</div>
						<div className="grid gap-1.5">
							<Label htmlFor="cu-role">Rol *</Label>
							<Select onValueChange={(v) => setRole(v as Role)} value={role}>
								<SelectTrigger className="w-full" id="cu-role">
									<SelectValue />
								</SelectTrigger>
								<SelectContent>
									<SelectItem value="ADMIN">Administrador</SelectItem>
									<SelectItem value="WAREHOUSE">Bodega</SelectItem>
									<SelectItem value="DRIVER">Conductor</SelectItem>
								</SelectContent>
							</Select>
						</div>
					</div>
					<div className="grid gap-1.5">
						<Label htmlFor="cu-pin">PIN inicial (4 dígitos) *</Label>
						<Input
							className="text-center font-bold tracking-[0.5em]"
							id="cu-pin"
							inputMode="numeric"
							maxLength={4}
							onChange={(e) => setPin(e.target.value.replace(/\D/g, "").slice(0, 4))}
							placeholder="••••"
							value={pin}
						/>
					</div>
				</div>

				<DialogFooter>
					<Button onClick={() => onOpenChange(false)} variant="outline">
						Cancelar
					</Button>
					<Button disabled={saving} onClick={() => void submit()}>
						{saving ? "Creando…" : "Crear usuario"}
					</Button>
				</DialogFooter>
			</DialogContent>
		</Dialog>
	);
}
