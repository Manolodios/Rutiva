import 'dart:async';
import 'dart:convert';

import 'package:flutter/services.dart';
import 'package:http/http.dart' as http;

import '../core/config.dart';

/// Metadata for a newer APK release published on GitHub Releases.
class UpdateInfo {
  const UpdateInfo({
    required this.currentVersion,
    required this.latestVersion,
    required this.downloadUrl,
    required this.releasePageUrl,
    this.notes,
  });

  final String currentVersion;
  final String latestVersion;
  final String downloadUrl;
  final String releasePageUrl;
  final String? notes;
}

/// Checks GitHub Releases for a newer mobile APK version and opens the
/// matching download link (arm64 vs 32-bit) in the system browser.
class UpdateChecker {
  UpdateChecker._();

  static const MethodChannel _systemChannel =
      MethodChannel('com.rutiva.app/system');

  static const String _apk64Name = 'Rutiva-Celular.apk';
  static const String _apk32Name = 'Rutiva-Celular-32bits.apk';
  static const Duration _timeout = Duration(seconds: 8);

  /// Parses `v1.2.3` / `1.2.3+5` / `1.2.3-beta` into numeric `[major, minor, patch]`.
  static List<int>? parseVersion(String raw) {
    var cleaned = raw.trim();
    if (cleaned.startsWith('v') || cleaned.startsWith('V')) {
      cleaned = cleaned.substring(1);
    }
    final cut = cleaned.indexOf(RegExp(r'[-+]'));
    if (cut != -1) cleaned = cleaned.substring(0, cut);
    if (cleaned.isEmpty) return null;

    final parts = cleaned.split('.');
    if (parts.isEmpty) return null;
    final nums = <int>[];
    for (final part in parts) {
      final n = int.tryParse(part);
      if (n == null || n < 0) return null;
      nums.add(n);
    }
    while (nums.length < 3) {
      nums.add(0);
    }
    return nums;
  }

  /// Returns true when [candidate] is strictly greater than [current].
  static bool isNewerVersion(String candidate, String current) {
    final a = parseVersion(candidate);
    final b = parseVersion(current);
    if (a == null || b == null) return false;
    final len = a.length > b.length ? a.length : b.length;
    for (var i = 0; i < len; i++) {
      final av = i < a.length ? a[i] : 0;
      final bv = i < b.length ? b[i] : 0;
      if (av != bv) return av > bv;
    }
    return false;
  }

  /// Best-effort check against the latest GitHub Release.
  /// Returns `null` if already up to date, offline, or the endpoint fails.
  static Future<UpdateInfo?> checkForUpdate({
    http.Client? client,
    String? currentVersion,
    String? releasesApiUrl,
    bool? prefer64Bit,
  }) async {
    final current = currentVersion ?? AppConfig.appVersion;
    final url = releasesApiUrl ?? AppConfig.releasesApiUrl;
    final ownedClient = client == null;
    final httpClient = client ?? http.Client();

    try {
      final response = await httpClient.get(
        Uri.parse(url),
        headers: const {
          'Accept': 'application/vnd.github+json',
          'User-Agent': 'Rutiva-Mobile',
        },
      ).timeout(_timeout);

      if (response.statusCode != 200 || response.body.isEmpty) return null;
      final decoded = jsonDecode(response.body);
      if (decoded is! Map<String, dynamic>) return null;
      if (decoded['draft'] == true || decoded['prerelease'] == true) {
        return null;
      }

      final tagName = (decoded['tag_name'] as String?)?.trim() ?? '';
      if (!isNewerVersion(tagName, current)) return null;

      final latestVersion =
          tagName.startsWith('v') || tagName.startsWith('V')
              ? tagName.substring(1)
              : tagName;
      final releasePageUrl = (decoded['html_url'] as String?)?.trim() ?? '';
      if (releasePageUrl.isEmpty) return null;

      final is64 = prefer64Bit ?? await _is64BitDevice();
      final downloadUrl =
          _pickAssetUrl(decoded['assets'], prefer64Bit: is64) ?? releasePageUrl;
      final rawNotes = (decoded['body'] as String?)?.trim();

      return UpdateInfo(
        currentVersion: current,
        latestVersion: latestVersion,
        downloadUrl: downloadUrl,
        releasePageUrl: releasePageUrl,
        notes: (rawNotes != null && rawNotes.isNotEmpty) ? rawNotes : null,
      );
    } catch (_) {
      return null;
    } finally {
      if (ownedClient) httpClient.close();
    }
  }

  static String? _pickAssetUrl(Object? rawAssets, {required bool prefer64Bit}) {
    if (rawAssets is! List) return null;
    final preferredName = prefer64Bit ? _apk64Name : _apk32Name;
    String? fallbackApk;
    for (final item in rawAssets) {
      if (item is! Map<String, dynamic>) continue;
      final name = (item['name'] as String?)?.trim() ?? '';
      final url = (item['browser_download_url'] as String?)?.trim() ?? '';
      if (url.isEmpty) continue;
      if (name == preferredName) return url;
      if (fallbackApk == null && name.toLowerCase().endsWith('.apk')) {
        fallbackApk = url;
      }
    }
    return fallbackApk;
  }

  static Future<bool> _is64BitDevice() async {
    try {
      final result = await _systemChannel.invokeMethod<bool>('is64Bit');
      return result ?? true;
    } catch (_) {
      return true;
    }
  }

  /// Opens [url] in the system browser/downloader via the native Android channel.
  static Future<bool> openDownloadUrl(String url) async {
    try {
      final ok = await _systemChannel.invokeMethod<bool>(
        'openUrl',
        <String, String>{'url': url},
      );
      return ok ?? false;
    } catch (_) {
      return false;
    }
  }
}
