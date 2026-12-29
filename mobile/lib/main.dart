import 'dart:async';

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:intl/date_symbol_data_local.dart';

import 'app.dart';
import 'core/theme_controller.dart';
import 'data/api_client.dart';
import 'data/local_db.dart';
import 'data/repository.dart';
import 'data/session_store.dart';
import 'data/sync_engine.dart';
import 'services/crash_reporter.dart';
import 'services/device_id.dart';
import 'services/feedback.dart';

Future<void> main() async {
  WidgetsFlutterBinding.ensureInitialized();
  CrashReporter.instance.install();
  try {
    final session = SessionStore.instance;
    await Future.wait([
      initializeDateFormatting('es'),
      session.load(),
    ]);
    ThemeController.instance.hydrate(session.themeMode);

    if (session.deviceUuid == null || session.deviceUuid!.length < 8) {
      final deviceUuid = await DeviceIdService.getOrCreate();
      await session.setDeviceUuid(deviceUuid);
    }

    final db = LocalDb.instance;
    final api = ApiClient(session);
    final repository = Repository(api: api, session: session, db: db);
    final sync = SyncEngine(api: api, db: db);

    // Defer audio/vibration setup and background sync startup so the first
    // Flutter frame renders immediately without blocking on disk/SQLite I/O.
    unawaited(FeedbackService.instance.init());
    unawaited(sync.start());

    runApp(
      RutivaApp(
        session: session,
        api: api,
        repository: repository,
        sync: sync,
      ),
    );
  } catch (error, stack) {
    unawaited(CrashReporter.instance.record(error, stack, source: 'boot'));
    runApp(
      const _BootErrorApp(
        message: 'No se pudo preparar el almacenamiento local de forma segura.',
      ),
    );
  }
}

/// Headless entrypoint invoked by Android WorkManager (`RutivaSyncWorker`)
/// when the device regains network connectivity while the app is closed.
@pragma('vm:entry-point')
Future<void> backgroundSyncMain() async {
  WidgetsFlutterBinding.ensureInitialized();
  CrashReporter.instance.install();
  const bgChannel = MethodChannel('com.rutiva.app/bg_sync');
  var drained = true;
  try {
    final session = SessionStore.instance;
    await session.load();
    if (session.isLoggedIn) {
      final db = LocalDb.instance;
      final api = ApiClient(session);
      final sync = SyncEngine(api: api, db: db);
      await sync.onSessionChanged();
      if (sync.hasPending) {
        await sync.flush();
      }
      drained = !sync.hasPending;
      sync.dispose();
    }
  } catch (error, stack) {
    drained = false;
    await CrashReporter.instance.record(error, stack, source: 'bg_sync');
  } finally {
    try {
      await bgChannel.invokeMethod<void>('done', <String, bool>{
        'drained': drained,
      });
    } catch (_) {
      // ignore if channel closed
    }
  }
}

/// Shown only when local initialization (secure storage / local DB) fails.
class _BootErrorApp extends StatelessWidget {
  const _BootErrorApp({required this.message});

  final String message;

  @override
  Widget build(BuildContext context) {
    return MaterialApp(
      debugShowCheckedModeBanner: false,
      home: Scaffold(
        body: Center(
          child: Padding(
            padding: const EdgeInsets.all(24),
            child: Column(
              mainAxisSize: MainAxisSize.min,
              children: [
                const Icon(Icons.error_outline, size: 64, color: Colors.red),
                const SizedBox(height: 16),
                const Text(
                  'No se pudo iniciar Rutiva',
                  style: TextStyle(fontSize: 20, fontWeight: FontWeight.bold),
                ),
                const SizedBox(height: 8),
                Text(message, textAlign: TextAlign.center),
                const SizedBox(height: 16),
                const Text(
                    'Reinicie la aplicación. Si persiste, contacte a soporte.'),
              ],
            ),
          ),
        ),
      ),
    );
  }
}
