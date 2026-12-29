import 'dart:async';

import 'package:geolocator/geolocator.dart';

/// One GPS fix captured at scan time (UTC timestamp, mock flag included).
class ScanLocation {
  ScanLocation({
    required this.latitude,
    required this.longitude,
    required this.accuracy,
    required this.isMocked,
    required this.capturedAtUtc,
  });

  final double latitude;
  final double longitude;
  final double? accuracy;
  final bool isMocked;
  final DateTime capturedAtUtc;
}

class LocationException implements Exception {
  LocationException(this.message);

  final String message;

  @override
  String toString() => message;
}

/// GPS capture with permission handling and mock-location detection.
class LocationService {
  LocationService._();

  /// Keeps only a usable accuracy radius. Unknown (`-1`, NaN, infinite) or
  /// out-of-contract values become `null` (omitted from the payload) instead
  /// of blocking an otherwise valid scan.
  static double? normalizeAccuracy(double? accuracy) {
    if (accuracy == null ||
        !accuracy.isFinite ||
        accuracy < 0 ||
        accuracy > 10000) {
      return null;
    }
    return accuracy;
  }

  static const Duration defaultMaxCacheAge = Duration(seconds: 12);

  static Position? _cachedPosition;
  static DateTime? _cachedAt;
  static Future<Position?>? _inFlightFix;

  /// Clears the in-memory GPS cache (e.g. on logout or in tests).
  static void clearCache() {
    _cachedPosition = null;
    _cachedAt = null;
  }

  /// Best-effort GPS pre-warm when the scanner opens so the first scan does
  /// not wait for a cold GPS fix. Never throws or requests permissions.
  static Future<void> warmUp() async {
    try {
      if (_freshCachedPosition(defaultMaxCacheAge) != null) return;
      final serviceEnabled = await Geolocator.isLocationServiceEnabled();
      if (!serviceEnabled) return;
      final permission = await Geolocator.checkPermission();
      if (permission != LocationPermission.always &&
          permission != LocationPermission.whileInUse) {
        return;
      }
      await _fetchPosition();
    } catch (_) {
      // Best-effort pre-warm; capture() will handle errors when scanning.
    }
  }

  static Position? _freshCachedPosition(Duration maxAge) {
    final pos = _cachedPosition;
    final at = _cachedAt;
    if (pos == null || at == null || pos.isMocked) return null;
    if (DateTime.now().difference(at) > maxAge) return null;
    return pos;
  }

  static Future<Position?> _fetchPosition() {
    final existing = _inFlightFix;
    if (existing != null) return existing;

    late final Future<Position?> future;
    future = () async {
      try {
        Position? position;
        try {
          position = await Geolocator.getCurrentPosition(
            desiredAccuracy: LocationAccuracy.high,
            timeLimit: const Duration(seconds: 25),
          );
        } on TimeoutException {
          position = await Geolocator.getLastKnownPosition();
        }
        if (position != null && !position.isMocked) {
          _cachedPosition = position;
          _cachedAt = DateTime.now();
        }
        return position;
      } finally {
        if (identical(_inFlightFix, future)) {
          _inFlightFix = null;
        }
      }
    }();

    _inFlightFix = future;
    return future;
  }

  /// High-accuracy fix; reuses a very recent non-mocked fix when scanning
  /// multiple packages in a row, and falls back to the last known position on
  /// timeout.
  static Future<ScanLocation> capture({
    Duration maxCacheAge = defaultMaxCacheAge,
  }) async {
    final cached = _freshCachedPosition(maxCacheAge);
    if (cached != null) {
      return ScanLocation(
        latitude: cached.latitude,
        longitude: cached.longitude,
        accuracy: normalizeAccuracy(cached.accuracy),
        isMocked: cached.isMocked,
        capturedAtUtc: DateTime.now().toUtc(),
      );
    }

    final serviceEnabled = await Geolocator.isLocationServiceEnabled();
    if (!serviceEnabled) {
      throw LocationException(
        'El GPS está desactivado. Actívelo para poder escanear.',
      );
    }

    var permission = await Geolocator.checkPermission();
    if (permission == LocationPermission.denied) {
      permission = await Geolocator.requestPermission();
    }
    if (permission == LocationPermission.denied) {
      throw LocationException('Permiso de ubicación denegado.');
    }
    if (permission == LocationPermission.deniedForever) {
      throw LocationException(
        'Permiso de ubicación bloqueado. Habilítelo en los ajustes del sistema.',
      );
    }

    final position = await _fetchPosition();
    if (position == null) {
      throw LocationException(
        'No se pudo obtener la ubicación. Intente de nuevo.',
      );
    }

    return ScanLocation(
      latitude: position.latitude,
      longitude: position.longitude,
      accuracy: normalizeAccuracy(position.accuracy),
      isMocked: position.isMocked,
      capturedAtUtc: DateTime.now().toUtc(),
    );
  }
}
