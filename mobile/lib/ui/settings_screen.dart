import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:intl/intl.dart';

import '../core/config.dart';
import '../core/theme.dart';
import '../core/theme_controller.dart';
import '../data/api_client.dart';
import '../data/models.dart';
import '../data/repository.dart';
import '../data/session_store.dart';
import '../data/sync_engine.dart';
import '../services/crash_reporter.dart';
import '../services/update_checker.dart';
import 'login_screen.dart';
import 'server_url_dialog.dart';
import 'update_dialog.dart';
import 'widgets.dart';

/// Account, license, device and server information + logout.
class SettingsScreen extends StatefulWidget {
  const SettingsScreen({
    super.key,
    required this.session,
    required this.api,
    required this.repository,
    required this.sync,
  });

  final SessionStore session;
  final ApiClient api;
  final Repository repository;
  final SyncEngine sync;

  @override
  State<SettingsScreen> createState() => _SettingsScreenState();
}

class _SettingsScreenState extends State<SettingsScreen> {
  bool _checking = false;
  bool _checkingUpdate = false;

  Future<void> _showCrashLog() async {
    final text = await CrashReporter.instance.exportText();
    if (!mounted) return;
    await showDialog<void>(
      context: context,
      builder: (dialogContext) => AlertDialog(
        title: const Text('Registro de errores'),
        content: SizedBox(
          width: double.maxFinite,
          child: SingleChildScrollView(
            child: SelectableText(
              text,
              style: const TextStyle(fontFamily: 'monospace', fontSize: 11.5),
            ),
          ),
        ),
        actions: [
          TextButton(
            onPressed: () async {
              await CrashReporter.instance.clear();
              if (dialogContext.mounted) Navigator.of(dialogContext).pop();
              if (mounted) _snack('Registro de errores limpiado.', ok: true);
            },
            child: const Text('Limpiar'),
          ),
          TextButton(
            onPressed: () => Navigator.of(dialogContext).pop(),
            child: const Text('Cerrar'),
          ),
          FilledButton.icon(
            onPressed: () async {
              await Clipboard.setData(ClipboardData(text: text));
              if (dialogContext.mounted) Navigator.of(dialogContext).pop();
              if (mounted) {
                _snack('Registro copiado al portapapeles.', ok: true);
              }
            },
            icon: const Icon(Icons.copy, size: 16),
            label: const Text('Copiar'),
          ),
        ],
      ),
    );
  }

  Future<void> _checkForUpdate() async {
    setState(() => _checkingUpdate = true);
    try {
      final update = await UpdateChecker.checkForUpdate();
      if (!mounted) return;
      if (update != null) {
        await showUpdateDialog(context, update);
      } else {
        _snack(
          'Ya tienes la última versión disponible (v${AppConfig.appVersion}).',
          ok: true,
        );
      }
    } finally {
      if (mounted) setState(() => _checkingUpdate = false);
    }
  }

  Future<void> _refreshLicense() async {
    setState(() => _checking = true);
    try {
      final heartbeat = await widget.repository.sendHeartbeat();
      if (!mounted) return;
      _snack(
        'Licencia ${heartbeat.license.subscriptionStatus} · '
        '${heartbeat.license.daysRemaining} días restantes',
        ok: true,
      );
    } on ApiException catch (e) {
      if (!mounted) return;
      _snack(e.detail, ok: false);
    } finally {
      if (mounted) setState(() => _checking = false);
    }
  }

  void _snack(String message, {required bool ok}) {
    ScaffoldMessenger.of(context).showSnackBar(
      SnackBar(
        content: Text(message),
        backgroundColor: ok ? AppColors.success : AppColors.danger,
      ),
    );
  }

  Future<void> _editServer() async {
    final changed = await showServerUrlDialog(context, widget.session);
    if (!changed || !mounted) return;
    // A different backend closes the local session (see
    // SessionStore.setServerUrl): refresh the queue owner/counters and go
    // back to login instead of showing a session that no longer exists.
    await widget.sync.onSessionChanged();
    if (!mounted) return;
    if (widget.session.isLoggedIn) {
      setState(() {});
    } else {
      _goToLogin();
    }
  }

  void _goToLogin() {
    Navigator.of(context).pushAndRemoveUntil(
      MaterialPageRoute(
        builder: (_) => LoginScreen(
          session: widget.session,
          api: widget.api,
          repository: widget.repository,
          sync: widget.sync,
        ),
      ),
      (route) => false,
    );
  }

  Future<void> _changePin() async {
    final currentCtrl = TextEditingController();
    final newCtrl = TextEditingController();
    final confirmCtrl = TextEditingController();
    String? errorText;
    var submitting = false;

    final updated = await showDialog<bool>(
      context: context,
      builder: (dialogContext) => StatefulBuilder(
        builder: (context, setDialogState) {
          Future<void> submit() async {
            final current = currentCtrl.text.trim();
            final next = newCtrl.text.trim();
            final confirm = confirmCtrl.text.trim();
            final digits = RegExp(r'^\d{4}$');

            if (!digits.hasMatch(current) || !digits.hasMatch(next)) {
              setDialogState(
                () => errorText = 'El PIN debe tener exactamente 4 dígitos.',
              );
              return;
            }
            if (current == next) {
              setDialogState(
                () => errorText = 'El PIN nuevo debe ser distinto al actual.',
              );
              return;
            }
            if (next != confirm) {
              setDialogState(
                () => errorText = 'La confirmación del PIN nuevo no coincide.',
              );
              return;
            }

            setDialogState(() {
              submitting = true;
              errorText = null;
            });
            try {
              await widget.api.changePin(currentPin: current, newPin: next);
              if (dialogContext.mounted) {
                Navigator.of(dialogContext).pop(true);
              }
            } on ApiException catch (e) {
              setDialogState(() {
                submitting = false;
                errorText = e.detail;
              });
            } catch (_) {
              setDialogState(() {
                submitting = false;
                errorText = 'No se pudo cambiar el PIN. Intente de nuevo.';
              });
            }
          }

          return AlertDialog(
            title: const Text('Cambiar PIN'),
            content: SingleChildScrollView(
              child: Column(
                mainAxisSize: MainAxisSize.min,
                children: [
                  TextField(
                    controller: currentCtrl,
                    keyboardType: TextInputType.number,
                    obscureText: true,
                    maxLength: 4,
                    decoration: const InputDecoration(
                      labelText: 'PIN actual',
                      border: OutlineInputBorder(),
                    ),
                  ),
                  const SizedBox(height: 10),
                  TextField(
                    controller: newCtrl,
                    keyboardType: TextInputType.number,
                    obscureText: true,
                    maxLength: 4,
                    decoration: const InputDecoration(
                      labelText: 'PIN nuevo (4 dígitos)',
                      border: OutlineInputBorder(),
                    ),
                  ),
                  const SizedBox(height: 10),
                  TextField(
                    controller: confirmCtrl,
                    keyboardType: TextInputType.number,
                    obscureText: true,
                    maxLength: 4,
                    decoration: const InputDecoration(
                      labelText: 'Confirmar PIN nuevo',
                      border: OutlineInputBorder(),
                    ),
                    onSubmitted: (_) => submitting ? null : submit(),
                  ),
                  if (errorText != null) ...[
                    const SizedBox(height: 8),
                    Text(
                      errorText!,
                      style: const TextStyle(
                        color: AppColors.danger,
                        fontSize: 13,
                      ),
                    ),
                  ],
                ],
              ),
            ),
            actions: [
              TextButton(
                onPressed:
                    submitting ? null : () => Navigator.of(dialogContext).pop(),
                child: const Text('Cancelar'),
              ),
              FilledButton(
                onPressed: submitting ? null : submit,
                child: Text(submitting ? 'Guardando…' : 'Guardar PIN'),
              ),
            ],
          );
        },
      ),
    );

    currentCtrl.dispose();
    newCtrl.dispose();
    confirmCtrl.dispose();

    if (updated == true && mounted) {
      _snack('PIN actualizado correctamente.', ok: true);
    }
  }

  Future<void> _logout() async {
    final confirmed = await showDialog<bool>(
      context: context,
      builder: (dialogContext) => AlertDialog(
        title: const Text('Cerrar sesión'),
        content: const Text(
          '¿Cerrar sesión en este dispositivo? Los escaneos sin sincronizar '
          'quedan guardados y se sincronizarán cuando este mismo usuario '
          'vuelva a iniciar sesión.',
        ),
        actions: [
          TextButton(
            onPressed: () => Navigator.of(dialogContext).pop(false),
            child: const Text('Cancelar'),
          ),
          FilledButton(
            onPressed: () => Navigator.of(dialogContext).pop(true),
            child: const Text('Cerrar sesión'),
          ),
        ],
      ),
    );
    if (confirmed != true) return;
    // Revoca la sesión en el servidor (best-effort) y limpia la copia local.
    await widget.api.logout();
    await widget.session.logout();
    await widget.sync.onSessionChanged();
    if (!mounted) return;
    _goToLogin();
  }

  @override
  Widget build(BuildContext context) {
    final session = widget.session;
    final license = session.cachedLicense;
    final fmt = DateFormat('dd/MM/yyyy HH:mm');

    return ListView(
      children: [
        SectionCard(
          title: 'Apariencia',
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Text(
                'Elige cómo se ve Rutiva en este dispositivo.',
                style: TextStyle(
                  fontSize: 12.5,
                  color: AppColors.muted(context),
                ),
              ),
              const SizedBox(height: 12),
              SizedBox(
                width: double.infinity,
                child: SegmentedButton<ThemeMode>(
                  segments: const [
                    ButtonSegment(
                      value: ThemeMode.system,
                      icon: Icon(Icons.brightness_auto_rounded, size: 18),
                      label: Text('Auto'),
                    ),
                    ButtonSegment(
                      value: ThemeMode.light,
                      icon: Icon(Icons.light_mode_rounded, size: 18),
                      label: Text('Claro'),
                    ),
                    ButtonSegment(
                      value: ThemeMode.dark,
                      icon: Icon(Icons.dark_mode_rounded, size: 18),
                      label: Text('Oscuro'),
                    ),
                  ],
                  selected: {ThemeController.instance.mode},
                  showSelectedIcon: false,
                  expandedInsets: EdgeInsets.zero,
                  onSelectionChanged: (selection) {
                    final mode = selection.first;
                    ThemeController.instance.setMode(mode);
                    widget.session.setThemeMode(
                      ThemeController.serialize(mode),
                    );
                    setState(() {});
                  },
                ),
              ),
            ],
          ),
        ),
        SectionCard(
          title: 'Usuario',
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              _row('Nombre', session.user?.fullName ?? '—'),
              _row('Cédula', session.user?.cedula ?? '—'),
              _row('Rol', session.user?.role ?? '—'),
              _row('Empresa', session.companyName ?? '—'),
              const SizedBox(height: 8),
              SizedBox(
                width: double.infinity,
                child: OutlinedButton.icon(
                  onPressed: _changePin,
                  icon: const Icon(Icons.lock_reset_rounded, size: 18),
                  label: const Text('Cambiar PIN'),
                ),
              ),
            ],
          ),
        ),
        SectionCard(
          title: 'Licencia',
          trailing: _checking
              ? const SizedBox(
                  width: 16,
                  height: 16,
                  child: CircularProgressIndicator(strokeWidth: 2),
                )
              : null,
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              _row('Clave', session.licenseKey ?? '—'),
              if (license != null) ...[
                _row('Estado', license.subscriptionStatus, highlight: true),
                _row('Vence', license.expirationDate),
                _row('Días restantes', '${license.daysRemaining}'),
                _row('Dispositivos',
                    '${license.activeDevices} de ${license.maxTrucks}'),
              ] else
                Text(
                  'Sin datos de licencia en caché.',
                  style: TextStyle(color: AppColors.muted(context)),
                ),
              _row(
                'Última validación',
                session.lastLicenseCheckAt != null
                    ? fmt.format(session.lastLicenseCheckAt!.toLocal())
                    : '—',
              ),
              const SizedBox(height: 8),
              SizedBox(
                width: double.infinity,
                child: OutlinedButton.icon(
                  onPressed: _checking ? null : _refreshLicense,
                  icon: const Icon(Icons.refresh),
                  label: const Text('Validar licencia ahora'),
                ),
              ),
            ],
          ),
        ),
        SectionCard(
          title: 'Dispositivo',
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              _row('ID de dispositivo', session.deviceUuid ?? '—'),
              _row('Versión de app', AppConfig.appVersion),
              _row('Servidor', session.effectiveServerUrl),
              const SizedBox(height: 8),
              Row(
                children: [
                  Expanded(
                    child: OutlinedButton.icon(
                      onPressed: _checkingUpdate ? null : _checkForUpdate,
                      icon: const Icon(Icons.system_update_rounded, size: 17),
                      label: Text(
                        _checkingUpdate ? 'Buscando…' : 'Buscar versión',
                      ),
                    ),
                  ),
                  const SizedBox(width: 8),
                  TextButton.icon(
                    onPressed: _editServer,
                    icon: const Icon(Icons.edit, size: 16),
                    label: const Text('Servidor'),
                  ),
                ],
              ),
              Align(
                alignment: Alignment.centerRight,
                child: TextButton.icon(
                  onPressed: _showCrashLog,
                  icon: const Icon(Icons.bug_report_outlined, size: 16),
                  label: const Text('Registro de errores'),
                ),
              ),
            ],
          ),
        ),
        SectionCard(
          title: 'Sincronización',
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              _row('Estado', widget.sync.online ? 'En línea' : 'Offline'),
              _row('Pendientes', '${widget.sync.pendingCount}'),
              _row('Rechazados', '${widget.sync.failedCount}'),
              _row('Evidencias por subir', '${widget.sync.podPendingCount}'),
            ],
          ),
        ),
        Padding(
          padding: const EdgeInsets.all(16),
          child: OutlinedButton.icon(
            style: OutlinedButton.styleFrom(
              minimumSize: const Size.fromHeight(52),
              foregroundColor: AppColors.danger,
              side: const BorderSide(color: AppColors.danger),
            ),
            onPressed: _logout,
            icon: const Icon(Icons.logout),
            label: const Text('CERRAR SESIÓN'),
          ),
        ),
        const SizedBox(height: 16),
      ],
    );
  }

  Widget _row(String label, String value, {bool highlight = false}) {
    return Padding(
      padding: const EdgeInsets.symmetric(vertical: 3),
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          SizedBox(
            width: 150,
            child: Text(
              label,
              style: TextStyle(fontSize: 13, color: AppColors.muted(context)),
            ),
          ),
          Expanded(
            child: Text(
              value,
              style: TextStyle(
                fontSize: 13.5,
                fontWeight: highlight ? FontWeight.w700 : FontWeight.w500,
                color: highlight
                    ? AppColors.brand
                    : Theme.of(context).colorScheme.onSurface,
              ),
            ),
          ),
        ],
      ),
    );
  }
}
