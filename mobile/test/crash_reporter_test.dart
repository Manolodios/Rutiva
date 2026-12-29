import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:rutiva/services/crash_reporter.dart';

void main() {
  late Directory tempDir;

  setUp(() async {
    tempDir = await Directory.systemTemp.createTemp('rutiva_crash_test_');
    CrashReporter.instance.setStorageDirectoryForTesting(tempDir);
  });

  tearDown(() async {
    CrashReporter.instance.setStorageDirectoryForTesting(null);
    if (await tempDir.exists()) {
      await tempDir.delete(recursive: true);
    }
  });

  test('sanitiza tokens Bearer y JWT antes de guardar', () {
    const raw = 'Error con Bearer abc.123-xyz y eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxIn0.sig';
    final clean = CrashReporter.sanitize(raw);
    expect(clean, isNot(contains('abc.123-xyz')));
    expect(clean, isNot(contains('eyJhbGciOiJIUzI1NiJ9')));
    expect(clean, contains('Bearer [REDACTED]'));
    expect(clean, contains('[REDACTED_JWT]'));
  });

  test('persiste, limita el historial a 20 entradas y limpia el registro',
      () async {
    for (var i = 0; i < 25; i++) {
      await CrashReporter.instance.record(
        StateError('fallo $i'),
        StackTrace.current,
        source: 'test',
      );
    }

    final entries = await CrashReporter.instance.list();
    expect(entries.length, CrashReporter.maxEntries);
    expect(entries.first.error, contains('fallo 24'));

    final exported = await CrashReporter.instance.exportText();
    expect(exported, contains('fallo 24'));

    await CrashReporter.instance.clear();
    expect(await CrashReporter.instance.list(), isEmpty);
  });
}
