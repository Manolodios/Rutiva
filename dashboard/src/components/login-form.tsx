import { useEffect, useState, type FormEvent } from "react";
import { Logo } from "@/components/logo";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { ApiError, SESSION_EXPIRED_FLAG } from "@/lib/api";
import { useAuth } from "@/lib/auth";

/** Alta de clientes: el prospecto escribe por WhatsApp y se le crea su empresa. */
const WHATSAPP_NUMBER = "584121640277";
const WHATSAPP_URL = `https://wa.me/${WHATSAPP_NUMBER}?text=${encodeURIComponent(
	"Hola, vi Rutiva y quiero probar 30 días con mis camiones.",
)}`;

export function LoginForm() {
	const { signIn } = useAuth();
	const [cedula, setCedula] = useState("");
	const [pin, setPin] = useState("");
	const [error, setError] = useState<string | null>(null);
	const [busy, setBusy] = useState(false);
	const [notice, setNotice] = useState<string | null>(null);

	useEffect(() => {
		try {
			if (sessionStorage.getItem(SESSION_EXPIRED_FLAG)) {
				sessionStorage.removeItem(SESSION_EXPIRED_FLAG);
				setNotice("Su sesión expiró por seguridad. Vuelva a iniciar sesión.");
			}
		} catch {
			/* storage no disponible */
		}
	}, []);

	async function onSubmit(event: FormEvent<HTMLFormElement>) {
		event.preventDefault();
		if (busy) return;
		setBusy(true);
		setError(null);
		try {
			await signIn(cedula.trim(), pin.trim());
			// Reset hash to dashboard on successful login
			window.location.hash = "#/";
		} catch (err) {
			setError(
				err instanceof ApiError
					? err.message
					: "No se pudo iniciar sesión. Intente de nuevo.",
			);
		} finally {
			setBusy(false);
		}
	}

	return (
		<div className="grid min-h-svh bg-background lg:grid-cols-[minmax(0,1.05fr)_minmax(420px,0.95fr)]">
			<aside className="relative hidden overflow-hidden bg-[#b91c1c] text-white lg:flex lg:flex-col lg:justify-between lg:p-12 xl:p-16">
				<div className="absolute -right-28 -bottom-28 size-96 rounded-full border-[48px] border-white/5" />
				<Logo className="relative z-10 text-3xl text-white" variant="inverse" />
				<div className="relative z-10 max-w-xl">
					<p className="text-sm font-semibold uppercase tracking-[0.18em] text-white/70">
						Control de operaciones
					</p>
					<h1 className="mt-5 max-w-[12ch] text-5xl font-semibold leading-[0.95] tracking-tight xl:text-6xl">
						Su operación, bajo control.
					</h1>
					<p className="mt-6 max-w-lg text-lg leading-relaxed text-white/80">
						Rutas, entregas y actividad de la flota en una sola vista.
					</p>
				</div>
				<p className="relative z-10 text-sm text-white/60">
					© {new Date().getFullYear()} Rutiva
				</p>
			</aside>

			<main className="flex min-h-svh items-center justify-center px-5 py-10 sm:px-10">
				<div className="w-full max-w-[410px]">
					<div className="mb-8 lg:hidden">
						<Logo className="justify-center text-2xl" />
					</div>
					<div className="mb-7">
						<h2 className="text-2xl font-semibold tracking-tight">Iniciar sesión</h2>
						<p className="mt-1 text-sm text-muted-foreground">
							Ingrese sus datos de acceso.
						</p>
					</div>

					<form className="space-y-5" onSubmit={onSubmit}>
						<div className="space-y-2">
							<label className="text-sm font-medium" htmlFor="cedula">
								Cédula
							</label>
							<Input
								autoComplete="username"
								autoFocus
								className="h-11"
								id="cedula"
								inputMode="numeric"
								onChange={(e) => setCedula(e.target.value)}
								placeholder="Ej. 12345678"
								value={cedula}
							/>
						</div>

						<div className="space-y-2">
							<label className="text-sm font-medium" htmlFor="pin">
								PIN
							</label>
							<Input
								autoComplete="current-password"
								className="h-11"
								id="pin"
								inputMode="numeric"
								maxLength={8}
								onChange={(e) => setPin(e.target.value)}
								placeholder="Ingrese su PIN"
								type="password"
								value={pin}
							/>
						</div>

						{notice ? (
							<p className="rounded-lg border border-amber-300/60 bg-amber-50 px-3 py-2 text-amber-900 text-sm dark:bg-amber-950/30 dark:text-amber-200">
								{notice}
							</p>
						) : null}

						{error ? (
							<p className="rounded-lg bg-destructive/10 px-3 py-2 text-destructive text-sm">
								{error}
							</p>
						) : null}

						<Button className="h-11 w-full" disabled={busy} type="submit">
							{busy ? "Ingresando…" : "Ingresar"}
						</Button>
					</form>

					<div className="mt-8 border-t pt-6 text-sm">
						<p className="text-muted-foreground">
							¿Necesita una cuenta?{" "}
							<a
								className="font-medium text-foreground underline underline-offset-4"
								href={WHATSAPP_URL}
								rel="noreferrer"
								target="_blank"
							>
								Solicitar acceso
							</a>
						</p>
					</div>
				</div>
			</main>
		</div>
	);
}
