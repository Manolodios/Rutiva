import 'dart:async';
import 'dart:convert';
import 'dart:io';
import 'dart:ui';

import 'package:flutter/foundation.dart';
import 'package:http/http.dart' as http;
import 'package:path/path.dart' as p;
import 'package:path_provider/path_provider.dart';

import '../core/config.dart';

/// One sanitized crash/error entry stored locally for support diagnostics.
class CrashEntry {
  const CrashEntry({
    required this.timestampUtc,
    required this.appVersion,
    required this.source,
    required this.error,
    required this.stack,
  });

  final String timestampUtc;
  final String appVersion;
  final String source;
  final String error;
  final String stack;

  Map<String, dynamic> toJson() => {
        'timestamp_utc': timestampUtc,
        'app_version': appVersion,
        'source': source,
        'error': error,
        'stack': stack,
      };

  static CrashEntry? fromJson(Object? raw) {
    if (raw is! Map<String, dynamic>) return null;
    final ts = raw['timestamp_utc'] as String?;
    final ver = raw['app_version'] as String?;
    final src = raw['source'] as String?;
    final err = raw['error'] as String?;
    final stk = raw['stack'] as String?;
    if (ts == null || ver == null || src == null || err == null || stk == null) {
      return null;
    }
    return CrashEntry(
      timestampUtc: ts,
      appVersion: ver,
      source: src,
      error: err,
      stack: stk,
    );
  }
}

/// Captures uncaught Flutter & Dart errors, redacts sensitive tokens, persists
/// a bounded ring buffer on disk, and optionally forwards reports to a webhook
/// configured via `--dart-define=CRASH_REPORT_URL=...`.
class CrashReporter {
  CrashReporter._();

  static final CrashReporter instance = CrashReporter._();

  static const int maxEntries = 20;
  static const int _maxStackChars = 2500;

  static final RegExp _bearerRe =
      RegExp(r'Bearer\s+[A-Za-z0-9\-._~+/]+=*', caseSensitive: false);
  static final RegExp _jwtRe =
      RegExp(r'\beyJ[A-Za-z0-9_\-]+\.[A-Za-z0-9_\-]+\.[A-Za-z0-9_\-]+\b');

  bool _installed = false;
  Directory? _overrideDir;

  /// Installs global Flutter and Dart uncaught-error handlers once.
  void install() {
    if (_installed) return;
    _installed = true;

    final previousFlutterHandler = FlutterError.onError;
    FlutterError.onError = (FlutterErrorDetails details) {
      unawaited(
        record(
          details.exception,
          details.stack ?? StackTrace.current,
          source: 'flutter',
        ),
      );
      if (previousFlutterHandler != null) {
        previousFlutterHandler(details);
      } else {
        FlutterError.presentError(details);
      }
    };

    PlatformDispatcher.instance.onError = (Object error, StackTrace stack) {
      unawaited(record(error, stack, source: 'platform'));
      return true;
    };
  }

  /// Strips JWTs and Bearer headers before persisting or exporting a report.
  static String sanitize(String raw) {
    return raw
        .replaceAll(_bearerRe, 'Bearer [REDACTED]')
        .replaceAll(_jwtRe, '[REDACTED_JWT]');
  }

  Future<File> _logFile() async {
    final dir = _overrideDir ?? await getApplicationSupportDirectory();
    return File(p.join(dir.path, 'crash_reports.json'));
  }

  /// Test-only hook to redirect crash log storage into a temp directory.
  @visibleForTesting
  void setStorageDirectoryForTesting(Directory? dir) {
    _overrideDir = dir;
  }

  Future<void> record(
    Object error,
    StackTrace stack, {
    String source = 'dart',
    http.Client? client,
  }) async {
    final rawStack = sanitize(stack.toString());
    final trimmedStack = rawStack.length > _maxStackChars
        ? '${rawStack.substring(0, _maxStackChars)}…'
        : rawStack;
    final entry = CrashEntry(
      timestampUtc: DateTime.now().toUtc().toIso8601String(),
      appVersion: AppConfig.appVersion,
      source: source,
      error: sanitize(error.toString()),
      stack: trimmedStack,
    );

    try {
      final existing = await list();
      final updated = <CrashEntry>[entry, ...existing];
      if (updated.length > maxEntries) {
        updated.removeRange(maxEntries, updated.length);
      }
      final file = await _logFile();
      await file.parent.create(recursive: true);
      await file.writeAsString(
        jsonEncode(updated.map((e) => e.toJson()).toList()),
        flush: true,
      );
    } catch (_) {
      // Never throw from the crash reporter itself.
    }

    final webhook = AppConfig.crashReportUrl.trim();
    if (webhook.isNotEmpty) {
      final owned = client == null;
      final httpClient = client ?? http.Client();
      try {
        await httpClient
            .post(
              Uri.parse(webhook),
              headers: const {'Content-Type': 'application/json'},
              body: jsonEncode(entry.toJson()),
            )
            .timeout(const Duration(seconds: 6));
      } catch (_) {
        // Best-effort remote reporting.
      } finally {
        if (owned) httpClient.close();
      }
    }
  }

  Future<List<CrashEntry>> list() async {
    try {
      final file = await _logFile();
      if (!await file.exists()) return const [];
      final decoded = jsonDecode(await file.readAsString());
      if (decoded is! List) return const [];
      return decoded
          .map(CrashEntry.fromJson)
          .whereType<CrashEntry>()
          .toList(growable: false);
    } catch (_) {
      return const [];
    }
  }

  Future<void> clear() async {
    try {
      final file = await _logFile();
      if (await file.exists()) await file.delete();
    } catch (_) {
      // ignore
    }
  }

  /// Formats all stored crash entries as plain text ready to paste into
  /// `flutter symbolize` or send to support.
  Future<String> exportText() async {
    final entries = await list();
    if (entries.isEmpty) return 'Sin errores registrados.';
    final buffer = StringBuffer();
    for (final e in entries) {
      buffer
        ..writeln('=== ${e.timestampUtc} · v${e.appVersion} (${e.source}) ===')
        ..writeln(e.error)
        ..writeln(e.stack)
        ..writeln();
    }
    return buffer.toString().trimRight();
  }
}
