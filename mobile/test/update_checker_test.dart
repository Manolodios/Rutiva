import 'dart:convert';

import 'package:flutter_test/flutter_test.dart';
import 'package:http/http.dart' as http;
import 'package:http/testing.dart';
import 'package:rutiva/services/update_checker.dart';

void main() {
  group('comparación de versiones', () {
    test('detecta correctamente versiones más nuevas', () {
      expect(UpdateChecker.isNewerVersion('v1.2.0', '1.1.1'), isTrue);
      expect(UpdateChecker.isNewerVersion('1.1.2', '1.1.1'), isTrue);
      expect(UpdateChecker.isNewerVersion('v1.10.0', '1.2.0'), isTrue);
      expect(UpdateChecker.isNewerVersion('2.0.0', '1.9.9'), isTrue);
    });

    test('ignora versiones iguales, menores o inválidas', () {
      expect(UpdateChecker.isNewerVersion('v1.1.1', '1.1.1'), isFalse);
      expect(UpdateChecker.isNewerVersion('1.1.0', '1.1.1'), isFalse);
      expect(UpdateChecker.isNewerVersion('v0.9.9', '1.1.1'), isFalse);
      expect(UpdateChecker.isNewerVersion('larptok-v1', '1.1.1'), isFalse);
      expect(UpdateChecker.isNewerVersion('', '1.1.1'), isFalse);
    });
  });

  group('checkForUpdate', () {
    Map<String, dynamic> releaseJson({
      String tag = 'v1.2.0',
      bool prerelease = false,
      bool draft = false,
    }) =>
        {
          'tag_name': tag,
          'html_url': 'https://github.com/Manolodios/Rutiva/releases/tag/$tag',
          'body': 'Mejoras de rendimiento y correcciones.',
          'draft': draft,
          'prerelease': prerelease,
          'assets': [
            {
              'name': 'Rutiva-Celular.apk',
              'browser_download_url':
                  'https://github.com/Manolodios/Rutiva/releases/download/$tag/Rutiva-Celular.apk',
            },
            {
              'name': 'Rutiva-Celular-32bits.apk',
              'browser_download_url':
                  'https://github.com/Manolodios/Rutiva/releases/download/$tag/Rutiva-Celular-32bits.apk',
            },
          ],
        };

    test('devuelve el APK de 64 bits en dispositivos de 64 bits', () async {
      final client = MockClient(
        (_) async => http.Response(jsonEncode(releaseJson()), 200),
      );

      final info = await UpdateChecker.checkForUpdate(
        client: client,
        currentVersion: '1.1.1',
        prefer64Bit: true,
      );

      expect(info, isNotNull);
      expect(info!.latestVersion, '1.2.0');
      expect(info.downloadUrl, endsWith('Rutiva-Celular.apk'));
      expect(info.notes, contains('rendimiento'));
    });

    test('devuelve el APK de 32 bits en dispositivos de 32 bits', () async {
      final client = MockClient(
        (_) async => http.Response(jsonEncode(releaseJson()), 200),
      );

      final info = await UpdateChecker.checkForUpdate(
        client: client,
        currentVersion: '1.1.1',
        prefer64Bit: false,
      );

      expect(info, isNotNull);
      expect(info!.downloadUrl, endsWith('Rutiva-Celular-32bits.apk'));
    });

    test('devuelve null si ya está en la última versión o es prerelease',
        () async {
      final sameClient = MockClient(
        (_) async => http.Response(jsonEncode(releaseJson(tag: 'v1.1.1')), 200),
      );
      expect(
        await UpdateChecker.checkForUpdate(
          client: sameClient,
          currentVersion: '1.1.1',
          prefer64Bit: true,
        ),
        isNull,
      );

      final preClient = MockClient(
        (_) async => http.Response(
          jsonEncode(releaseJson(tag: 'v2.0.0', prerelease: true)),
          200,
        ),
      );
      expect(
        await UpdateChecker.checkForUpdate(
          client: preClient,
          currentVersion: '1.1.1',
          prefer64Bit: true,
        ),
        isNull,
      );
    });

    test('devuelve null sin lanzar error cuando falla la red', () async {
      final offlineClient = MockClient(
        (_) async => throw http.ClientException('offline'),
      );

      final info = await UpdateChecker.checkForUpdate(
        client: offlineClient,
        currentVersion: '1.1.1',
        prefer64Bit: true,
      );

      expect(info, isNull);
    });
  });
}
