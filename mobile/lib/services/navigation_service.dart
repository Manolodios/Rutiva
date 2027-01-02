import 'package:flutter/services.dart';

/// Opens external turn-by-turn navigation (Google Maps, Waze, etc.) using the
/// native Android `openUrl` channel without extra third-party plugins.
class NavigationService {
  NavigationService._();

  static const MethodChannel _systemChannel =
      MethodChannel('com.rutiva.app/system');

  /// Builds a `geo:` URI (handled natively by Google Maps / Waze on Android).
  static String? buildGeoUri({
    double? lat,
    double? lng,
    String? label,
  }) {
    final trimmed = label?.trim() ?? '';
    if (lat != null && lng != null) {
      final coords = '${lat.toStringAsFixed(6)},${lng.toStringAsFixed(6)}';
      if (trimmed.isNotEmpty) {
        final encoded = Uri.encodeComponent(trimmed);
        return 'geo:$coords?q=$coords($encoded)';
      }
      return 'geo:$coords?q=$coords';
    }
    if (trimmed.isNotEmpty) {
      final encoded = Uri.encodeComponent(trimmed);
      return 'geo:0,0?q=$encoded';
    }
    return null;
  }

  /// Builds a Google Maps web fallback URL when no `geo:` handler is available.
  static String? buildMapsFallbackUrl({
    double? lat,
    double? lng,
    String? label,
  }) {
    final trimmed = label?.trim() ?? '';
    if (lat != null && lng != null) {
      final coords = '${lat.toStringAsFixed(6)},${lng.toStringAsFixed(6)}';
      return 'https://www.google.com/maps/dir/?api=1&destination=$coords';
    }
    if (trimmed.isNotEmpty) {
      final encoded = Uri.encodeComponent(trimmed);
      return 'https://www.google.com/maps/search/?api=1&query=$encoded';
    }
    return null;
  }

  /// Launches an external navigation app to the destination pin or label.
  static Future<bool> openDirections({
    double? lat,
    double? lng,
    String? label,
  }) async {
    final geo = buildGeoUri(lat: lat, lng: lng, label: label);
    if (geo != null && await _openUri(geo)) {
      return true;
    }
    final fallback = buildMapsFallbackUrl(lat: lat, lng: lng, label: label);
    if (fallback != null) {
      return _openUri(fallback);
    }
    return false;
  }

  static Future<bool> _openUri(String uri) async {
    try {
      final ok = await _systemChannel.invokeMethod<bool>(
        'openUrl',
        <String, Object>{'url': uri},
      );
      return ok == true;
    } catch (_) {
      return false;
    }
  }
}
