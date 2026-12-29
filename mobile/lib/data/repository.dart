import 'dart:convert';

import '../services/device_clock.dart';
import 'api_client.dart';
import 'local_db.dart';
import 'models.dart';
import 'queue_owner.dart';
import 'session_store.dart';

/// High-level operations used by the UI: login, manifest and heartbeat.
class Repository {
  Repository({
    required this.api,
    required this.session,
    required this.db,
    DeviceClock? clock,
  }) : clock = clock ?? DeviceClock.system();

  final ApiClient api;
  final SessionStore session;
  final LocalDb db;
  final DeviceClock clock;

  Future<void> login({
    required String licenseKey,
    required String cedula,
    required String pin,
  }) async {
    await session.setLicenseKey(licenseKey);
    final response = await api.login(cedula: cedula, pin: pin);
    await session.saveLogin(response);
    // Anchor the server clock right away so a later offline run cannot be
    // stretched by moving the device clock. Best effort: login already
    // succeeded and the periodic guard will retry.
    try {
      await sendHeartbeat();
    } catch (_) {
      // ignore
    }
  }

  Future<ManifestData>? _inFlightManifest;
  String? _inFlightManifestKey;

  static String? _ownerKey(QueueOwner? owner) => owner == null
      ? null
      : '${owner.userId}\u0000${owner.licenseKey}\u0000${owner.serverUrl}';

  /// Returns the owner-scoped locally cached manifest, if any, without hitting
  /// the network.
  Future<ManifestData?> cachedManifest() async {
    final owner = QueueOwner.fromSession(session);
    if (owner == null) return null;
    final cached = await db.cachedManifest(owner: owner);
    return ManifestData.tryParse(cached);
  }

  /// Today's manifest. Falls back to the last cached copy when offline.
  /// The cache is scoped to the current queue owner, so a profile switch can
  /// never surface the previous driver's manifest (or its route id).
  ///
  /// Concurrent calls for the same owner share a single in-flight request.
  Future<ManifestData> fetchManifest() {
    final owner = QueueOwner.fromSession(session);
    final key = _ownerKey(owner);
    final existing = _inFlightManifest;
    if (existing != null && _inFlightManifestKey == key) {
      return existing;
    }

    late final Future<ManifestData> future;
    future = _fetchManifestUncached(owner, () {
      if (identical(_inFlightManifest, future)) {
        _inFlightManifest = null;
        _inFlightManifestKey = null;
      }
    });
    _inFlightManifest = future;
    _inFlightManifestKey = key;
    return future;
  }

  Future<ManifestData> _fetchManifestUncached(
    QueueOwner? owner,
    void Function() onDone,
  ) async {
    try {
      final response = await api.getJson('/api/v1/mobile/routes/today');
      if (owner != null) {
        await db.cacheManifest(jsonEncode(response), owner: owner);
      }
      return ManifestData.fromJson(response);
    } on ApiException catch (e) {
      if (e.isNetwork && owner != null) {
        final cached = await db.cachedManifest(owner: owner);
        final data = ManifestData.tryParse(cached);
        if (data != null) return data;
      }
      rethrow;
    } finally {
      onDone();
    }
  }

  /// Online heartbeat: renews the 3-day offline grace permit, refreshes the
  /// cached license snapshot and anchors the server clock.
  Future<HeartbeatResult> sendHeartbeat() async {
    final response = await api.postJson('/api/v1/mobile/heartbeat');
    MonotonicReading? reading;
    try {
      reading = await clock.read();
    } catch (_) {
      reading = null;
    }
    await session.saveHeartbeat(
      response,
      reading: reading,
      deviceNow: DateTime.now().toUtc(),
    );
    return HeartbeatResult.fromJson(response);
  }
}
