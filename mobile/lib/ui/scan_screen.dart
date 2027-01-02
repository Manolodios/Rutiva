import 'dart:async';
import 'dart:typed_data';

import 'package:flutter/material.dart';
import 'package:image_picker/image_picker.dart';
import 'package:mobile_scanner/mobile_scanner.dart';

import '../core/theme.dart';
import '../data/models.dart';
import '../data/repository.dart';
import '../data/sync_engine.dart';
import '../services/feedback.dart';
import '../services/location_service.dart';
import 'signature_screen.dart';
import 'widgets.dart';

class _PrimaryIncident {
  const _PrimaryIncident({
    required this.code,
    required this.label,
    required this.subtitle,
    required this.icon,
    required this.color,
  });

  final String code;
  final String label;
  final String subtitle;
  final IconData icon;
  final Color color;
}

const _primaryIncidents = <_PrimaryIncident>[
  _PrimaryIncident(
    code: 'NO_ONE_HOME',
    label: 'Local cerrado',
    subtitle: 'Nadie recibe en el destino',
    icon: Icons.store_mall_directory_outlined,
    color: Color(0xFFD97706),
  ),
  _PrimaryIncident(
    code: 'DAMAGED',
    label: 'Dañado / Roto',
    subtitle: 'Golpe, vidrio roto o avería',
    icon: Icons.broken_image_outlined,
    color: Color(0xFFDC2626),
  ),
  _PrimaryIncident(
    code: 'CLIENT_REJECTED',
    label: 'Rechazado',
    subtitle: 'El cliente no quiso recibir',
    icon: Icons.pan_tool_outlined,
    color: Color(0xFFEA580C),
  ),
];

const _secondaryIncidents = <List<String>>[
  ['WRONG_ITEM', 'Producto equivocado'],
  ['ADDRESS_NOT_FOUND', 'Dirección no encontrada'],
  ['OTHER', 'Otro motivo'],
];

class _RejectionChoice {
  _RejectionChoice(this.code, this.notes, this.photoBytes);

  final String code;
  final String? notes;
  final Uint8List photoBytes;
}

/// Universal scanning screen for LOAD / DELIVER / REJECT actions.
///
/// UX contract: success = green flash + short vibration + high beep;
/// error = red flash + long vibration + low buzz.
class ScanScreen extends StatefulWidget {
  const ScanScreen({
    super.key,
    required this.action,
    required this.repository,
    required this.sync,
    this.routeId,
    this.initialCode,
    this.handlingTag,
  });

  final String action; // LOAD | DELIVER | REJECT
  final Repository repository;
  final SyncEngine sync;

  /// Route loaded when the manifest was shown; persisted with each scan so a
  /// night shift that syncs after midnight still resolves the right route.
  final String? routeId;

  /// Optional barcode/QR code pre-selected from the manifest list.
  final String? initialCode;

  /// Optional special handling tag (`FRAGILE`, `HEAVY`, `COLD`, `DELICATE`)
  /// shown as a high-contrast visual band without requiring driver interaction.
  final String? handlingTag;

  @override
  State<ScanScreen> createState() => _ScanScreenState();
}

class _ScanScreenState extends State<ScanScreen> {
  final MobileScannerController _controller = MobileScannerController(
    formats: const [
      BarcodeFormat.qrCode,
      BarcodeFormat.ean13,
      BarcodeFormat.ean8,
      BarcodeFormat.code128,
      BarcodeFormat.code39,
      BarcodeFormat.upcA,
      BarcodeFormat.upcE,
    ],
    detectionSpeed: DetectionSpeed.noDuplicates,
  );
  final ImagePicker _picker = ImagePicker();

  bool _busy = false;
  bool _torchOn = false;
  bool _zoomed = false;
  Color? _flash;
  String? _banner;
  bool _bannerOk = true;
  String? _activeHandlingTag;
  ScanOutcome? _deliveryOutcome;
  String? _lastQr;
  DateTime _lastQrAt = DateTime.fromMillisecondsSinceEpoch(0);
  Timer? _flashTimer;
  Timer? _bannerTimer;

  @override
  void initState() {
    super.initState();
    _activeHandlingTag = widget.handlingTag;
    unawaited(LocationService.warmUp());
    final initial = widget.initialCode?.trim();
    if (initial != null && initial.isNotEmpty) {
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (mounted) _processQr(initial);
      });
    }
  }

  @override
  void dispose() {
    _flashTimer?.cancel();
    _bannerTimer?.cancel();
    _controller.dispose();
    super.dispose();
  }

  String get _title {
    switch (widget.action) {
      case 'LOAD':
        return 'CARGAR CAMIÓN';
      case 'REJECT':
        return 'PROBLEMA / NO ENTREGADO';
      default:
        return 'ENTREGAR CLIENTE';
    }
  }

  Color get _accent {
    switch (widget.action) {
      case 'LOAD':
        return AppColors.loadGreen;
      case 'REJECT':
        return AppColors.rejectOrange;
      default:
        return AppColors.deliverBlue;
    }
  }

  Future<void> _onDetect(BarcodeCapture capture) async {
    if (_busy) return;
    String? qr;
    for (final barcode in capture.barcodes) {
      final value = barcode.rawValue?.trim();
      if (value != null && value.isNotEmpty) {
        qr = value;
        break;
      }
    }
    if (qr == null) return;

    final now = DateTime.now();
    if (qr == _lastQr &&
        now.difference(_lastQrAt) < const Duration(seconds: 4)) {
      return; // debounce repeated frames of the same code
    }
    _lastQr = qr;
    _lastQrAt = now;
    await _processQr(qr);
  }

  Future<void> _resolveHandlingTagForQr(String qr) async {
    final cached = await widget.repository.cachedManifest();
    if (cached == null || !mounted) return;
    for (final item in cached.items) {
      if (item.product.barcodeQr == qr) {
        setState(() => _activeHandlingTag = item.product.handlingTag);
        return;
      }
    }
  }

  Future<void> _processQr(String qr) async {
    if (_busy) return;
    setState(() {
      _busy = true;
      _banner = null;
      _deliveryOutcome = null;
    });
    unawaited(_resolveHandlingTagForQr(qr));
    try {
      final location = await LocationService.capture();

      if (location.isMocked) {
        await _fail(
            'GPS FALSO DETECTADO. El escaneo fue bloqueado y reportado.');
        return;
      }

      if (widget.action == 'REJECT') {
        final choice = await _askRejection();
        if (choice == null) {
          _lastQr = null; // allow immediate rescan when cancelled
          return;
        }
        await _submit(
          qr,
          location,
          reasonCode: choice.code,
          notes: choice.notes,
          incidentPhotoBytes: choice.photoBytes,
        );
      } else {
        await _submit(qr, location);
      }
    } on LocationException catch (e) {
      await _fail(e.message);
    } catch (e) {
      await _fail(
        'Error inesperado al procesar el escaneo. Intente de nuevo.',
      );
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  Future<void> _submit(
    String qr,
    ScanLocation location, {
    String? reasonCode,
    String? notes,
    Uint8List? incidentPhotoBytes,
  }) async {
    try {
      final outcome = await widget.sync.submitScan(
        qrCode: qr,
        action: widget.action,
        location: location,
        routeId: widget.routeId,
        rejectionReason: reasonCode,
        rejectionNotes: notes,
      );
      if (incidentPhotoBytes != null && incidentPhotoBytes.isNotEmpty) {
        await widget.sync.attachPod(
          scanUuid: outcome.scanUuid,
          kind: 'photo',
          bytes: incidentPhotoBytes,
        );
      }
      unawaited(FeedbackService.instance.success());
      if (!mounted) return;

      final label = switch (widget.action) {
        'LOAD' => 'CARGA CONFIRMADA',
        'REJECT' => 'PROBLEMA REGISTRADO CON FOTO',
        _ => 'ENTREGA CONFIRMADA',
      };
      final product = outcome.productDescription != null
          ? ' · ${outcome.productDescription}'
          : '';
      final queued = outcome.queued ? ' (sin conexión, en cola)' : '';
      final duplicate = outcome.duplicate ? ' (ya registrado)' : '';

      setState(() {
        _flash = AppColors.success;
        _bannerOk = true;
        _banner = '$label$product$duplicate$queued';
        _deliveryOutcome = widget.action == 'DELIVER' ? outcome : null;
      });
      _scheduleClear();
      _refreshManifestSilently();
    } on ApiException catch (e) {
      await _fail(_humanize(e));
    }
  }

  Future<void> _fail(String message) async {
    unawaited(FeedbackService.instance.error());
    if (!mounted) return;
    setState(() {
      _flash = AppColors.danger;
      _bannerOk = false;
      _banner = message;
      _deliveryOutcome = null;
    });
    _scheduleClear();
  }

  void _scheduleClear() {
    _flashTimer?.cancel();
    _flashTimer = Timer(const Duration(milliseconds: 550), () {
      if (mounted) setState(() => _flash = null);
    });
    _bannerTimer?.cancel();
    _bannerTimer = Timer(const Duration(seconds: 6), () {
      if (mounted) setState(() => _banner = null);
    });
  }

  String _humanize(ApiException e) {
    switch (e.code) {
      case 'ALREADY_DELIVERED':
        return 'Este producto ya fue marcado como entregado.';
      case 'ITEM_NOT_IN_MANIFEST':
        return 'El producto no está en la ruta de hoy.';
      case 'ITEM_NOT_FOUND':
        return 'Código QR no reconocido en el catálogo.';
      case 'MOCK_LOCATION_DETECTED':
        return 'GPS falso detectado. Escaneo bloqueado.';
      case 'DEVICE_LIMIT_REACHED':
        return 'Límite de dispositivos de la licencia alcanzado.';
      case 'SUBSCRIPTION_EXPIRED':
        return 'La licencia venció. Contacte al administrador.';
      case 'SUBSCRIPTION_SUSPENDED':
        return 'Licencia suspendida. Contacte al administrador.';
      case 'REJECTION_REASON_REQUIRED':
        return 'Debe indicar el motivo del rechazo.';
      default:
        return e.detail;
    }
  }

  void _refreshManifestSilently() {
    // Keep the cached manifest fresh after every accepted scan.
    unawaited(
      widget.repository.fetchManifest().then<void>(
            (_) {},
            onError: (Object _) {},
          ),
    );
  }

  Future<Uint8List?> _takeIncidentPhoto() async {
    try {
      final photo = await _picker.pickImage(
        source: ImageSource.camera,
        imageQuality: 55,
        maxWidth: 1280,
        maxHeight: 1280,
      );
      if (photo == null) return null;
      final bytes = await photo.readAsBytes();
      return bytes.isEmpty ? null : bytes;
    } catch (_) {
      return null;
    }
  }

  Future<_RejectionChoice?> _askRejection() async {
    final notesCtrl = TextEditingController();
    String? selectedCode;
    bool showMore = false;

    selectedCode = await showModalBottomSheet<String>(
      context: context,
      isScrollControlled: true,
      builder: (sheetContext) => StatefulBuilder(
        builder: (context, setSheetState) => SafeArea(
          child: Padding(
            padding: EdgeInsets.fromLTRB(
              16,
              16,
              16,
              MediaQuery.of(sheetContext).viewInsets.bottom + 16,
            ),
            child: SingleChildScrollView(
              child: Column(
                mainAxisSize: MainAxisSize.min,
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: [
                  const Text(
                    '¿Cuál fue el problema?',
                    textAlign: TextAlign.center,
                    style: TextStyle(fontSize: 19, fontWeight: FontWeight.w800),
                  ),
                  const SizedBox(height: 4),
                  Text(
                    'Toca una opción. Luego se abrirá la cámara para la foto obligatoria.',
                    textAlign: TextAlign.center,
                    style: TextStyle(
                      fontSize: 12.5,
                      color: AppColors.muted(context),
                    ),
                  ),
                  const SizedBox(height: 14),
                  for (final inc in _primaryIncidents)
                    Padding(
                      padding: const EdgeInsets.only(bottom: 10),
                      child: Material(
                        color: inc.color.withAlpha(22),
                        borderRadius: BorderRadius.circular(16),
                        child: InkWell(
                          borderRadius: BorderRadius.circular(16),
                          onTap: () =>
                              Navigator.of(sheetContext).pop(inc.code),
                          child: Container(
                            padding: const EdgeInsets.symmetric(
                              horizontal: 16,
                              vertical: 14,
                            ),
                            decoration: BoxDecoration(
                              borderRadius: BorderRadius.circular(16),
                              border: Border.all(
                                color: inc.color.withAlpha(110),
                                width: 1.5,
                              ),
                            ),
                            child: Row(
                              children: [
                                Container(
                                  width: 48,
                                  height: 48,
                                  decoration: BoxDecoration(
                                    color: inc.color,
                                    borderRadius: BorderRadius.circular(12),
                                  ),
                                  child: Icon(
                                    inc.icon,
                                    color: Colors.white,
                                    size: 28,
                                  ),
                                ),
                                const SizedBox(width: 14),
                                Expanded(
                                  child: Column(
                                    crossAxisAlignment:
                                        CrossAxisAlignment.start,
                                    children: [
                                      Text(
                                        inc.label,
                                        style: TextStyle(
                                          fontSize: 16,
                                          fontWeight: FontWeight.w800,
                                          color: inc.color,
                                        ),
                                      ),
                                      const SizedBox(height: 2),
                                      Text(
                                        inc.subtitle,
                                        style: TextStyle(
                                          fontSize: 12.5,
                                          color: AppColors.muted(context),
                                        ),
                                      ),
                                    ],
                                  ),
                                ),
                                Icon(
                                  Icons.camera_alt_rounded,
                                  color: inc.color,
                                ),
                              ],
                            ),
                          ),
                        ),
                      ),
                    ),
                  TextButton.icon(
                    onPressed: () =>
                        setSheetState(() => showMore = !showMore),
                    icon: Icon(
                      showMore ? Icons.expand_less : Icons.expand_more,
                    ),
                    label: const Text('Otros motivos o nota opcional'),
                  ),
                  if (showMore) ...[
                    const SizedBox(height: 4),
                    TextField(
                      controller: notesCtrl,
                      maxLength: 500,
                      decoration: const InputDecoration(
                        labelText: 'Nota (opcional)',
                        border: OutlineInputBorder(),
                        isDense: true,
                      ),
                    ),
                    for (final reason in _secondaryIncidents)
                      ListTile(
                        dense: true,
                        leading: const Icon(
                          Icons.report_outlined,
                          color: AppColors.rejectOrange,
                        ),
                        title: Text(reason[1]),
                        onTap: () => Navigator.of(sheetContext).pop(reason[0]),
                      ),
                  ],
                ],
              ),
            ),
          ),
        ),
      ),
    );

    if (selectedCode == null || !mounted) {
      notesCtrl.dispose();
      return null;
    }

    final notes = notesCtrl.text.trim();
    notesCtrl.dispose();

    // Mandatory evidence photo for incidents (closed storefront, broken item, etc.).
    while (mounted) {
      final bytes = await _takeIncidentPhoto();
      if (bytes != null) {
        return _RejectionChoice(
          selectedCode,
          notes.isEmpty ? null : notes,
          bytes,
        );
      }
      if (!mounted) return null;
      final retry = await showDialog<bool>(
        context: context,
        builder: (dialogContext) => AlertDialog(
          title: const Text('Foto obligatoria'),
          content: const Text(
            'Para registrar un problema o entrega fallida debe tomar una foto '
            'de evidencia (local cerrado, producto dañado, etc.).',
          ),
          actions: [
            TextButton(
              onPressed: () => Navigator.of(dialogContext).pop(false),
              child: const Text('Cancelar'),
            ),
            FilledButton.icon(
              onPressed: () => Navigator.of(dialogContext).pop(true),
              icon: const Icon(Icons.camera_alt_rounded),
              label: const Text('Tomar foto'),
            ),
          ],
        ),
      );
      if (retry != true) return null;
    }
    return null;
  }

  Future<void> _openManualEntry() async {
    final controller = TextEditingController();
    final code = await showDialog<String>(
      context: context,
      builder: (dialogContext) => AlertDialog(
        title: const Text('Ingresar código manualmente'),
        content: TextField(
          controller: controller,
          autofocus: true,
          decoration: const InputDecoration(labelText: 'Código QR / barras'),
          onSubmitted: (value) => Navigator.of(dialogContext).pop(value),
        ),
        actions: [
          TextButton(
            onPressed: () => Navigator.of(dialogContext).pop(),
            child: const Text('Cancelar'),
          ),
          FilledButton(
            onPressed: () => Navigator.of(dialogContext).pop(controller.text),
            child: const Text('Aceptar'),
          ),
        ],
      ),
    );
    controller.dispose();
    final trimmed = code?.trim();
    if (trimmed != null && trimmed.isNotEmpty) {
      await _processQr(trimmed);
    }
  }

  Future<void> _toggleTorch() async {
    try {
      await _controller.toggleTorch();
      if (mounted) setState(() => _torchOn = !_torchOn);
    } catch (_) {
      // camera may not support torch
    }
  }

  Future<void> _toggleZoom() async {
    final next = !_zoomed;
    try {
      await _controller.setZoomScale(next ? 0.5 : 0.0);
      if (mounted) setState(() => _zoomed = next);
    } catch (_) {
      // camera may not support zoom
    }
  }

  Future<void> _openSignature() async {
    final outcome = _deliveryOutcome;
    if (outcome == null) return;
    await Navigator.of(context).push(
      MaterialPageRoute(
        builder: (_) => SignatureScreen(
          scanUuid: outcome.scanUuid,
          sync: widget.sync,
        ),
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      backgroundColor: Colors.black,
      appBar: AppBar(
        backgroundColor: _accent,
        title: Text(_title),
        actions: [
          IconButton(
            onPressed: _toggleZoom,
            icon: Icon(_zoomed ? Icons.zoom_out : Icons.zoom_in),
            tooltip: _zoomed ? 'Zoom 1x' : 'Zoom 2x',
          ),
          IconButton(
            onPressed: _toggleTorch,
            icon: Icon(_torchOn ? Icons.flash_on : Icons.flash_off),
            tooltip: 'Linterna',
          ),
        ],
      ),
      body: Stack(
        children: [
          Positioned.fill(
            child: MobileScanner(
              controller: _controller,
              fit: BoxFit.cover,
              onDetect: _onDetect,
              errorBuilder: (context, error) => _CameraError(
                message:
                    'No se pudo abrir la cámara (${error.errorCode.name}). '
                    'Verifique los permisos de la aplicación.',
              ),
            ),
          ),
          // Scan window frame
          Center(
            child: Container(
              width: 260,
              height: 260,
              decoration: BoxDecoration(
                border: Border.all(color: _accent, width: 4),
                borderRadius: BorderRadius.circular(20),
              ),
            ),
          ),
          // Success/error flash
          if (_flash != null)
            Positioned.fill(
              child: IgnorePointer(
                child: Container(color: _flash!.withAlpha(150)),
              ),
            ),
          // Top alerts (handling band + scan status banner)
          if (_activeHandlingTag != null || _banner != null)
            Positioned(
              top: 12,
              left: 12,
              right: 12,
              child: Column(
                mainAxisSize: MainAxisSize.min,
                children: [
                  if (_activeHandlingTag != null) ...[
                    HandlingTagBanner(tag: _activeHandlingTag),
                    if (_banner != null) const SizedBox(height: 8),
                  ],
                  if (_banner != null)
                    Material(
                      color: _bannerOk ? AppColors.success : AppColors.danger,
                      borderRadius: BorderRadius.circular(12),
                      elevation: 4,
                      child: Padding(
                        padding: const EdgeInsets.all(14),
                        child: Row(
                          children: [
                            Icon(
                              _bannerOk
                                  ? Icons.check_circle_outline
                                  : Icons.error_outline,
                              color: Colors.white,
                            ),
                            const SizedBox(width: 10),
                            Expanded(
                              child: Text(
                                _banner!,
                                style: const TextStyle(
                                  color: Colors.white,
                                  fontWeight: FontWeight.w600,
                                ),
                              ),
                            ),
                          ],
                        ),
                      ),
                    ),
                ],
              ),
            ),
          if (_busy && _banner == null)
            const Positioned(
              bottom: 130,
              left: 0,
              right: 0,
              child: Center(
                child: Chip(
                  avatar: SizedBox(
                    width: 16,
                    height: 16,
                    child: CircularProgressIndicator(strokeWidth: 2),
                  ),
                  label: Text('Procesando…'),
                ),
              ),
            ),
          // Bottom controls
          Positioned(
            left: 16,
            right: 16,
            bottom: 16,
            child: Column(
              mainAxisSize: MainAxisSize.min,
              children: [
                if (_deliveryOutcome != null)
                  Padding(
                    padding: const EdgeInsets.only(bottom: 10),
                    child: FilledButton.icon(
                      style: FilledButton.styleFrom(
                        backgroundColor: widget.action == 'REJECT'
                            ? AppColors.rejectOrange
                            : AppColors.loadGreen,
                        minimumSize: const Size.fromHeight(54),
                      ),
                      onPressed: _busy ? null : _openSignature,
                      icon: Icon(
                        widget.action == 'REJECT'
                            ? Icons.camera_alt_outlined
                            : Icons.draw,
                      ),
                      label: Text(
                        widget.action == 'REJECT'
                            ? 'FOTO / EVIDENCIA DE RECHAZO'
                            : 'FIRMA / FOTO DE ENTREGA',
                      ),
                    ),
                  ),
                Row(
                  children: [
                    Expanded(
                      child: OutlinedButton.icon(
                        style: OutlinedButton.styleFrom(
                          backgroundColor: Colors.white,
                          foregroundColor: AppColors.brandDeep,
                          side: const BorderSide(color: Colors.white),
                          minimumSize: const Size.fromHeight(48),
                        ),
                        onPressed: _busy ? null : _openManualEntry,
                        icon: const Icon(Icons.keyboard),
                        label: const Text('Código manual'),
                      ),
                    ),
                  ],
                ),
              ],
            ),
          ),
        ],
      ),
    );
  }
}

class _CameraError extends StatelessWidget {
  const _CameraError({required this.message});

  final String message;

  @override
  Widget build(BuildContext context) {
    return Container(
      color: Colors.black87,
      child: Center(
        child: Padding(
          padding: const EdgeInsets.all(24),
          child: Column(
            mainAxisSize: MainAxisSize.min,
            children: [
              const Icon(Icons.no_photography_outlined,
                  size: 56, color: Colors.white54),
              const SizedBox(height: 12),
              Text(
                message,
                textAlign: TextAlign.center,
                style: const TextStyle(color: Colors.white70),
              ),
            ],
          ),
        ),
      ),
    );
  }
}
