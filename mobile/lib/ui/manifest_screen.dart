import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:intl/intl.dart';

import '../core/theme.dart';
import '../data/models.dart';
import '../data/repository.dart';
import '../data/session_store.dart';
import '../data/sync_engine.dart';
import '../services/navigation_service.dart';
import 'scan_screen.dart';
import 'widgets.dart';

enum _ManifestFilter { all, pending, delivered, rejected }

/// Today's route: per-item delivery status, cached for offline use.
class ManifestScreen extends StatefulWidget {
  const ManifestScreen({
    super.key,
    required this.session,
    required this.repository,
    this.sync,
  });

  final SessionStore session;
  final Repository repository;
  final SyncEngine? sync;

  @override
  State<ManifestScreen> createState() => _ManifestScreenState();
}

class _ManifestScreenState extends State<ManifestScreen> {
  Future<ManifestData>? _future;
  final TextEditingController _searchCtrl = TextEditingController();
  String _query = '';
  _ManifestFilter _filter = _ManifestFilter.all;

  @override
  void initState() {
    super.initState();
    _future = widget.repository.fetchManifest();
  }

  @override
  void dispose() {
    _searchCtrl.dispose();
    super.dispose();
  }

  void _load() {
    setState(() => _future = widget.repository.fetchManifest());
  }

  Future<void> _openScan(
    String action, {
    required String? routeId,
    required String code,
    String? handlingTag,
  }) async {
    final sync = widget.sync;
    if (sync == null) return;
    await Navigator.of(context).push(
      MaterialPageRoute(
        builder: (_) => ScanScreen(
          action: action,
          repository: widget.repository,
          sync: sync,
          routeId: routeId,
          initialCode: code,
          handlingTag: handlingTag,
        ),
      ),
    );
    if (mounted) _load();
  }

  Future<void> _openNavigation(ManifestItem item) async {
    final opened = await NavigationService.openDirections(
      lat: item.destinationLat,
      lng: item.destinationLng,
      label: item.destinationLabel ?? item.product.description,
    );
    if (!opened && mounted) {
      ScaffoldMessenger.of(context).showSnackBar(
        const SnackBar(
          content: Text('No se encontró Google Maps ni Waze en este dispositivo.'),
        ),
      );
    }
  }

  Future<void> _showItemActions(ManifestData manifest, ManifestItem item) async {
    final code = item.product.barcodeQr;
    final canScan = widget.sync != null;
    await showModalBottomSheet<void>(
      context: context,
      builder: (sheetContext) => SafeArea(
        child: Padding(
          padding: const EdgeInsets.fromLTRB(16, 16, 16, 12),
          child: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              if (item.product.handlingTag != null) ...[
                HandlingTagBanner(tag: item.product.handlingTag),
                const SizedBox(height: 12),
              ],
              Text(
                item.product.description,
                style:
                    const TextStyle(fontSize: 16, fontWeight: FontWeight.w700),
              ),
              const SizedBox(height: 4),
              Text(
                '$code · ${item.product.unit} · '
                'Entregado ${item.deliveredQuantity}/${item.assignedQuantity}',
                style: TextStyle(fontSize: 13, color: AppColors.muted(context)),
              ),
              if (item.destinationLabel != null) ...[
                const SizedBox(height: 4),
                Row(
                  children: [
                    const Icon(Icons.location_on_outlined,
                        size: 16, color: AppColors.deliverBlue),
                    const SizedBox(width: 4),
                    Expanded(
                      child: Text(
                        item.destinationLabel!,
                        style: const TextStyle(
                          fontSize: 13,
                          fontWeight: FontWeight.w600,
                        ),
                      ),
                    ),
                  ],
                ),
              ],
              const Divider(height: 20),
              if (item.hasDestination) ...[
                SizedBox(
                  width: double.infinity,
                  child: FilledButton.tonalIcon(
                    style: FilledButton.styleFrom(
                      minimumSize: const Size.fromHeight(48),
                    ),
                    onPressed: () {
                      Navigator.of(sheetContext).pop();
                      _openNavigation(item);
                    },
                    icon: const Icon(Icons.navigation_rounded),
                    label: const Text(
                      'CÓMO LLEGAR (MAPS / WAZE)',
                      style: TextStyle(fontWeight: FontWeight.w800),
                    ),
                  ),
                ),
                const SizedBox(height: 10),
              ],
              if (canScan && !item.isDelivered) ...[
                Row(
                  children: [
                    Expanded(
                      child: FilledButton.icon(
                        style: FilledButton.styleFrom(
                          backgroundColor: AppColors.loadGreen,
                          minimumSize: const Size.fromHeight(54),
                        ),
                        onPressed: () {
                          Navigator.of(sheetContext).pop();
                          _openScan(
                            'DELIVER',
                            routeId: manifest.routeId,
                            code: code,
                            handlingTag: item.product.handlingTag,
                          );
                        },
                        icon: const Icon(Icons.check_circle_outline),
                        label: const Text(
                          'ENTREGAR',
                          style: TextStyle(fontWeight: FontWeight.w800),
                        ),
                      ),
                    ),
                    const SizedBox(width: 10),
                    Expanded(
                      child: FilledButton.icon(
                        style: FilledButton.styleFrom(
                          backgroundColor: AppColors.danger,
                          minimumSize: const Size.fromHeight(54),
                        ),
                        onPressed: () {
                          Navigator.of(sheetContext).pop();
                          _openScan(
                            'REJECT',
                            routeId: manifest.routeId,
                            code: code,
                            handlingTag: item.product.handlingTag,
                          );
                        },
                        icon: const Icon(Icons.report_problem_outlined),
                        label: const Text(
                          'PROBLEMA',
                          style: TextStyle(fontWeight: FontWeight.w800),
                        ),
                      ),
                    ),
                  ],
                ),
                const SizedBox(height: 6),
                ListTile(
                  leading: const Icon(Icons.local_shipping_outlined,
                      color: AppColors.loadGreen),
                  title: const Text('Cargar en camión'),
                  onTap: () {
                    Navigator.of(sheetContext).pop();
                    _openScan(
                      'LOAD',
                      routeId: manifest.routeId,
                      code: code,
                      handlingTag: item.product.handlingTag,
                    );
                  },
                ),
              ],
              ListTile(
                leading: const Icon(Icons.copy_rounded),
                title: const Text('Copiar código'),
                subtitle: Text(code),
                onTap: () async {
                  final messenger = ScaffoldMessenger.of(context);
                  Navigator.of(sheetContext).pop();
                  await Clipboard.setData(ClipboardData(text: code));
                  messenger.showSnackBar(
                    SnackBar(content: Text('Código copiado: $code')),
                  );
                },
              ),
            ],
          ),
        ),
      ),
    );
  }

  List<ManifestItem> _applyFilters(List<ManifestItem> raw) {
    final q = _query.trim().toLowerCase();
    final filtered = raw.where((item) {
      final matchesFilter = switch (_filter) {
        _ManifestFilter.all => true,
        _ManifestFilter.pending => item.isPending,
        _ManifestFilter.delivered => item.isDelivered,
        _ManifestFilter.rejected => !item.isPending && !item.isDelivered,
      };
      if (!matchesFilter) return false;
      if (q.isEmpty) return true;
      return item.product.description.toLowerCase().contains(q) ||
          item.product.barcodeQr.toLowerCase().contains(q);
    }).toList();

    filtered.sort((a, b) {
      if (a.isPending == b.isPending) return 0;
      return a.isPending ? -1 : 1;
    });
    return filtered;
  }

  @override
  Widget build(BuildContext context) {
    return FutureBuilder<ManifestData>(
      future: _future,
      builder: (context, snapshot) {
        if (snapshot.connectionState == ConnectionState.waiting) {
          return const Center(child: CircularProgressIndicator());
        }
        final manifest = snapshot.data;
        if (manifest == null) {
          return _ErrorState(onRetry: _load);
        }
        if (!manifest.hasRoute) {
          return RefreshIndicator(
            onRefresh: () async => _load(),
            child: ListView(
              physics: const AlwaysScrollableScrollPhysics(),
              children: [
                const SizedBox(height: 80),
                Icon(
                  Icons.inbox_outlined,
                  size: 64,
                  color: AppColors.faint(context),
                ),
                const SizedBox(height: 12),
                Center(
                  child: Text(
                    manifest.message ?? 'No tiene ruta asignada para hoy.',
                    textAlign: TextAlign.center,
                    style: TextStyle(
                      fontSize: 16,
                      color: Theme.of(context).colorScheme.onSurface,
                    ),
                  ),
                ),
              ],
            ),
          );
        }

        final items = _applyFilters(manifest.items);

        return RefreshIndicator(
          onRefresh: () async => _load(),
          child: ListView(
            physics: const AlwaysScrollableScrollPhysics(),
            children: [
              SectionCard(
                title: 'Ruta de hoy · ${manifest.truckPlate ?? ''}',
                trailing: manifest.fromCache
                    ? const StatusChip(
                        label: 'SIN CONEXIÓN', color: AppColors.warning)
                    : null,
                child: Text(
                  '${manifest.deliveredUnits}/${manifest.assignedUnits} unidades · '
                  '${manifest.pendingUnits} pendientes · ${manifest.rejectedLines} rechazos',
                  style: TextStyle(
                    fontSize: 13,
                    color: AppColors.muted(context),
                  ),
                ),
              ),
              Padding(
                padding: const EdgeInsets.fromLTRB(16, 4, 16, 6),
                child: TextField(
                  controller: _searchCtrl,
                  onChanged: (value) => setState(() => _query = value),
                  decoration: InputDecoration(
                    hintText: 'Buscar producto o código…',
                    prefixIcon: const Icon(Icons.search, size: 20),
                    suffixIcon: _query.isNotEmpty
                        ? IconButton(
                            icon: const Icon(Icons.clear, size: 18),
                            onPressed: () {
                              _searchCtrl.clear();
                              setState(() => _query = '');
                            },
                          )
                        : null,
                    isDense: true,
                    border: OutlineInputBorder(
                      borderRadius: BorderRadius.circular(12),
                    ),
                  ),
                ),
              ),
              SingleChildScrollView(
                scrollDirection: Axis.horizontal,
                padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 4),
                child: Row(
                  children: [
                    for (final entry in const [
                      (_ManifestFilter.all, 'Todos'),
                      (_ManifestFilter.pending, 'Pendientes'),
                      (_ManifestFilter.delivered, 'Entregados'),
                      (_ManifestFilter.rejected, 'Rechazados'),
                    ])
                      Padding(
                        padding: const EdgeInsets.only(right: 8),
                        child: ChoiceChip(
                          label: Text(entry.$2),
                          selected: _filter == entry.$1,
                          onSelected: (_) => setState(() => _filter = entry.$1),
                        ),
                      ),
                  ],
                ),
              ),
              const SizedBox(height: 4),
              if (items.isEmpty)
                Padding(
                  padding: const EdgeInsets.all(32),
                  child: Center(
                    child: Text(
                      'No hay productos que coincidan con el filtro.',
                      style: TextStyle(color: AppColors.muted(context)),
                    ),
                  ),
                )
              else
                for (final item in items)
                  _ManifestTile(
                    item: item,
                    onTap: () => _showItemActions(manifest, item),
                    onNavigate: item.hasDestination
                        ? () => _openNavigation(item)
                        : null,
                  ),
              const SizedBox(height: 24),
            ],
          ),
        );
      },
    );
  }
}

class _ManifestTile extends StatelessWidget {
  const _ManifestTile({required this.item, this.onTap, this.onNavigate});

  final ManifestItem item;
  final VoidCallback? onTap;
  final VoidCallback? onNavigate;

  @override
  Widget build(BuildContext context) {
    final fmt = DateFormat('dd/MM HH:mm');
    String? lastScan;
    final raw = item.lastScanAt;
    if (raw != null) {
      final parsed = DateTime.tryParse(raw);
      if (parsed != null) lastScan = fmt.format(parsed.toLocal());
    }

    return Card(
      margin: const EdgeInsets.symmetric(horizontal: 16, vertical: 4),
      child: InkWell(
        borderRadius: BorderRadius.circular(12),
        onTap: onTap,
        child: Padding(
          padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 12),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Row(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  CircleAvatar(
                    backgroundColor: item.isPending
                        ? AppColors.warning.withAlpha(30)
                        : item.isDelivered
                            ? AppColors.success.withAlpha(30)
                            : AppColors.danger.withAlpha(30),
                    child: Icon(
                      item.isPending
                          ? Icons.inventory_2_outlined
                          : item.isDelivered
                              ? Icons.check
                              : Icons.close,
                      color: item.isPending
                          ? AppColors.warning
                          : item.isDelivered
                              ? AppColors.success
                              : AppColors.danger,
                    ),
                  ),
                  const SizedBox(width: 12),
                  Expanded(
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        if (item.product.handlingTag != null) ...[
                          HandlingTagBanner(
                            tag: item.product.handlingTag,
                            compact: true,
                          ),
                          const SizedBox(height: 4),
                        ],
                        Text(
                          item.product.description,
                          style: const TextStyle(
                            fontSize: 15,
                            fontWeight: FontWeight.w700,
                          ),
                        ),
                        const SizedBox(height: 2),
                        Text(
                          '${item.product.barcodeQr} · ${item.product.unit}',
                          style: TextStyle(
                            fontSize: 12.5,
                            color: AppColors.muted(context),
                          ),
                        ),
                        if (item.destinationLabel != null) ...[
                          const SizedBox(height: 3),
                          Row(
                            children: [
                              const Icon(
                                Icons.location_on_outlined,
                                size: 14,
                                color: AppColors.deliverBlue,
                              ),
                              const SizedBox(width: 3),
                              Expanded(
                                child: Text(
                                  item.destinationLabel!,
                                  maxLines: 1,
                                  overflow: TextOverflow.ellipsis,
                                  style: const TextStyle(
                                    fontSize: 12.5,
                                    fontWeight: FontWeight.w600,
                                  ),
                                ),
                              ),
                            ],
                          ),
                        ],
                        const SizedBox(height: 3),
                        Text(
                          'Entregado ${item.deliveredQuantity} de ${item.assignedQuantity}'
                          '${item.returnRequired ? ' · requiere devolución' : ''}'
                          '${lastScan != null ? ' · último: $lastScan' : ''}',
                          style: TextStyle(
                            fontSize: 12,
                            color: AppColors.muted(context),
                          ),
                        ),
                      ],
                    ),
                  ),
                  const SizedBox(width: 8),
                  Column(
                    crossAxisAlignment: CrossAxisAlignment.end,
                    children: [
                      StatusChip.itemStatus(item.status),
                      if (onNavigate != null) ...[
                        const SizedBox(height: 8),
                        FilledButton.tonalIcon(
                          style: FilledButton.styleFrom(
                            padding: const EdgeInsets.symmetric(
                              horizontal: 10,
                              vertical: 4,
                            ),
                            minimumSize: const Size(0, 32),
                            tapTargetSize: MaterialTapTargetSize.shrinkWrap,
                          ),
                          onPressed: onNavigate,
                          icon: const Icon(Icons.navigation_rounded, size: 15),
                          label: const Text(
                            'Ir',
                            style: TextStyle(
                              fontSize: 12,
                              fontWeight: FontWeight.w800,
                            ),
                          ),
                        ),
                      ],
                    ],
                  ),
                ],
              ),
            ],
          ),
        ),
      ),
    );
  }
}

class _ErrorState extends StatelessWidget {
  const _ErrorState({required this.onRetry});

  final VoidCallback onRetry;

  @override
  Widget build(BuildContext context) {
    return Center(
      child: Column(
        mainAxisSize: MainAxisSize.min,
        children: [
          const Icon(Icons.wifi_off, size: 56, color: AppColors.warning),
          const SizedBox(height: 12),
          Text(
            'No hay ruta disponible sin conexión.',
            style: TextStyle(color: Theme.of(context).colorScheme.onSurface),
          ),
          const SizedBox(height: 12),
          FilledButton.icon(
            onPressed: onRetry,
            icon: const Icon(Icons.refresh),
            label: const Text('Reintentar'),
          ),
        ],
      ),
    );
  }
}
