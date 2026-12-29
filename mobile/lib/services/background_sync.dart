import 'package:flutter/services.dart';

/// Schedules or cancels Android WorkManager background queue draining so
/// offline scans upload automatically even after the app is closed.
class BackgroundSyncService {
  BackgroundSyncService._();

  static const MethodChannel _channel = MethodChannel('com.rutiva.app/system');

  static Future<void> schedule() async {
    try {
      await _channel.invokeMethod<bool>('scheduleBackgroundSync');
    } catch (_) {
      // No-op on unsupported platforms and in unit tests.
    }
  }

  static Future<void> cancel() async {
    try {
      await _channel.invokeMethod<bool>('cancelBackgroundSync');
    } catch (_) {
      // No-op on unsupported platforms and in unit tests.
    }
  }
}
