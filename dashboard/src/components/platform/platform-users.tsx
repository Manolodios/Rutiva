import { useState } from "react";
import {
	KeyRoundIcon,
	SearchIcon,
	UserRoundCheckIcon,
	UserRoundXIcon,
	UsersIcon,
} from "lucide-react";
import { toast } from "sonner";
import { DataCard } from "@/components/page-header";
import { ResetPinDialog } from "@/components/platform/company-dialogs";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import {
	Select,
	SelectContent,
	SelectItem,
	SelectTrigger,
	SelectValue,
} from "@/components/ui/select";
import { Skeleton } from "@/components/ui/skeleton";
import {
	Table,
	TableBody,
	TableCell,
	TableHead,
	TableHeader,
	TableRow,
} from "@/components/ui/table";
import type { Role } from "@/lib/api";
import { ROLE_LABEL, formatDateTime, formatInteger } from "@/lib/format";
import { errorMessage } from "@/lib/mutate";
import {
	platformApi,
	type CompanyOut,
	type PlatformUserItem,
} from "@/lib/platform";
import { useAsyncData } from "@/lib/use-async";

const ALL = "__all__";

export function PlatformUsers({
	companies,
	onInspectCompany,
	onGlobalReload,
}: {
	companies: CompanyOut[];
	onInspectCompany: (companyId: string) => void;
	onGlobalReload: () => void;
}) {
	const [companyFilter, setCompanyFilter] = useState(ALL);
	const [roleFilter, setRoleFilter] = useState(ALL);
	const [search, setSearch] = useState("");
	const [busyId, setBusyId] = useState<string | null>(null);
	const [resetTarget, setResetTarget] = useState<{
		id: string;
		full_name: string;
		user_cedula: string;
	} | null>(null);

	const query = new URLSearchParams();
	query.set("limit", "200");
	if (companyFilter !== ALL) query.set("company_id", companyFilter);
	if (roleFilter !== ALL) query.set("role", roleFilter);
	if (search.trim()) query.set("search", search.trim());

	const state = useAsyncData<PlatformUserItem[]>(
		() => platformApi<PlatformUserItem[]>(`/api/v1/platform/users?${query.toString()}`),
		[companyFilter, roleFilter, search],
	);

	const users = state.data ?? [];

	async function toggleActive(user: PlatformUserItem) {
		setBusyId(user.id);
		try {
			await platformApi(`/api/v1/platform/users/${user.id}`, {
				method: "PATCH",
				body: { is_active: !user.is_active },
			});
			toast.success(
				user.is_active
					? `Usuario ${user.full_name} desactivado`
					: `Usuario ${user.full_name} activado`,
			);
			state.reload();
			onGlobalReload();
		} catch (err) {
			toast.error(errorMessage(err));
		} finally {
			setBusyId(null);
		}
	}

	async function changeRole(user: PlatformUserItem, nextRole: Role) {
		if (nextRole === user.role) return;
		setBusyId(user.id);
		try {
			await platformApi(`/api/v1/platform/users/${user.id}`, {
				method: "PATCH",
				body: { role: nextRole },
			});
			toast.success(`Rol de ${user.full_name} actualizado a ${ROLE_LABEL[nextRole]}`);
			state.reload();
		} catch (err) {
			toast.error(errorMessage(err));
		} finally {
			setBusyId(null);
		}
	}

	return (
		<div className="space-y-3">
			<DataCard
				actions={
					<div className="flex flex-wrap items-center gap-2">
						<div className="relative">
							<Input
								className="h-8 w-56 ps-8"
								onChange={(e) => setSearch(e.target.value)}
								placeholder="Buscar nombre, cédula o empresa"
								value={search}
							/>
							<SearchIcon className="absolute start-2.5 top-2 size-3.5 text-muted-foreground" />
						</div>
						<Select onValueChange={setCompanyFilter} value={companyFilter}>
							<SelectTrigger className="h-8 w-48">
								<SelectValue />
							</SelectTrigger>
							<SelectContent>
								<SelectItem value={ALL}>Todas las empresas</SelectItem>
								{companies.map((c) => (
									<SelectItem key={c.id} value={c.id}>
										{c.name}
									</SelectItem>
								))}
							</SelectContent>
						</Select>
						<Select onValueChange={setRoleFilter} value={roleFilter}>
							<SelectTrigger className="h-8 w-36">
								<SelectValue />
							</SelectTrigger>
							<SelectContent>
								<SelectItem value={ALL}>Todos los roles</SelectItem>
								<SelectItem value="ADMIN">Administrador</SelectItem>
								<SelectItem value="WAREHOUSE">Bodega</SelectItem>
								<SelectItem value="DRIVER">Conductor</SelectItem>
							</SelectContent>
						</Select>
						<span className="text-muted-foreground text-xs">
							{formatInteger(users.length)} usuario(s)
						</span>
					</div>
				}
				title="Directorio global de usuarios"
			>
				{state.error ? (
					<div className="p-4 text-destructive text-sm">{state.error}</div>
				) : (
					<div className="overflow-x-auto">
						<Table>
							<TableHeader>
								<TableRow>
									<TableHead className="ps-4">Usuario</TableHead>
									<TableHead>Empresa</TableHead>
									<TableHead>Rol</TableHead>
									<TableHead>Último ingreso</TableHead>
									<TableHead>Estado</TableHead>
									<TableHead className="pe-4 text-right">Soporte</TableHead>
								</TableRow>
							</TableHeader>
							<TableBody>
								{state.loading && !state.data ? (
									Array.from({ length: 5 }, (_, i) => (
										<TableRow key={i}>
											<TableCell colSpan={6}>
												<Skeleton className="h-7 w-full" />
											</TableCell>
										</TableRow>
									))
								) : users.length === 0 ? (
									<TableRow>
										<TableCell
											className="py-10 text-center text-muted-foreground"
											colSpan={6}
										>
											<div className="flex flex-col items-center gap-2">
												<UsersIcon className="size-6 opacity-40" />
												<span>No se encontraron usuarios con esos filtros.</span>
											</div>
										</TableCell>
									</TableRow>
								) : (
									users.map((u) => (
										<TableRow
											className={u.is_active ? undefined : "opacity-65"}
											key={u.id}
										>
											<TableCell className="ps-4">
												<div className="font-medium">{u.full_name}</div>
												<div className="font-mono text-muted-foreground text-xs">
													Cédula {u.user_cedula}
												</div>
											</TableCell>
											<TableCell>
												<button
													className="text-left text-sm hover:text-primary hover:underline"
													onClick={() => onInspectCompany(u.company_id)}
													type="button"
												>
													{u.company_name}
												</button>
											</TableCell>
											<TableCell>
												<Select
													disabled={busyId === u.id}
													onValueChange={(val) => void changeRole(u, val as Role)}
													value={u.role}
												>
													<SelectTrigger className="h-7 w-32 text-xs">
														<SelectValue />
													</SelectTrigger>
													<SelectContent>
														<SelectItem value="ADMIN">Administrador</SelectItem>
														<SelectItem value="WAREHOUSE">Bodega</SelectItem>
														<SelectItem value="DRIVER">Conductor</SelectItem>
													</SelectContent>
												</Select>
											</TableCell>
											<TableCell className="whitespace-nowrap text-muted-foreground text-xs">
												{formatDateTime(u.last_login_at)}
											</TableCell>
											<TableCell>
												<Badge variant={u.is_active ? "secondary" : "destructive"}>
													{u.is_active ? "Activo" : "Inactivo"}
												</Badge>
											</TableCell>
											<TableCell className="pe-4 text-right">
												<div className="flex justify-end gap-1">
													<Button
														onClick={() =>
															setResetTarget({
																id: u.id,
																full_name: u.full_name,
																user_cedula: u.user_cedula,
															})
														}
														size="sm"
														variant="outline"
													>
														<KeyRoundIcon />
														Reset PIN
													</Button>
													<Button
														disabled={busyId === u.id}
														onClick={() => void toggleActive(u)}
														size="sm"
														variant="ghost"
													>
														{u.is_active ? (
															<>
																<UserRoundXIcon />
																Desactivar
															</>
														) : (
															<>
																<UserRoundCheckIcon />
																Activar
															</>
														)}
													</Button>
												</div>
											</TableCell>
										</TableRow>
									))
								)}
							</TableBody>
						</Table>
					</div>
				)}
			</DataCard>

			<ResetPinDialog
				onClose={() => setResetTarget(null)}
				onReset={state.reload}
				user={resetTarget}
			/>
		</div>
	);
}
