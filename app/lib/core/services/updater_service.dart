import 'dart:convert';
import 'dart:io';

import 'package:crypto/crypto.dart';
import 'package:flutter/foundation.dart';
import 'package:http/http.dart' as http;
import 'package:package_info_plus/package_info_plus.dart';
import 'package:path/path.dart' as p;
import 'package:path_provider/path_provider.dart';

import '../ffi/markforge_bridge.dart';

class ReleaseAssetInfo {
  final String filename;
  final String url;
  final int size;
  final String sha256;

  ReleaseAssetInfo({
    required this.filename,
    required this.url,
    required this.size,
    required this.sha256,
  });

  factory ReleaseAssetInfo.fromJson(Map<String, dynamic> j) => ReleaseAssetInfo(
        filename: (j['filename'] as String?) ?? '',
        url: (j['url'] as String?) ?? '',
        size: (j['size'] as num?)?.toInt() ?? 0,
        sha256: (j['sha256'] as String?) ?? '',
      );
}

class ReleaseInfo {
  final String version;
  final String tag;
  final String releaseNotes;
  final ReleaseAssetInfo? windowsInstaller;
  final ReleaseAssetInfo? androidApk;

  ReleaseInfo({
    required this.version,
    required this.tag,
    required this.releaseNotes,
    this.windowsInstaller,
    this.androidApk,
  });

  ReleaseAssetInfo? get currentPlatformAsset {
    if (Platform.isWindows) return windowsInstaller;
    if (Platform.isAndroid) return androidApk;
    return null;
  }
}

class UpdaterService extends ChangeNotifier {
  static const String _manifestUrl =
      'https://github.com/aliazizdbab/markforge/releases/latest/download/latest.json';

  String currentVersion = '1.0.0';
  bool checking = false;
  bool downloading = false;
  double downloadProgress = 0.0;
  ReleaseInfo? availableRelease;
  String? statusMessage;
  String? errorMessage;

  Future<void> init() async {
    try {
      final info = await PackageInfo.fromPlatform();
      if (info.version.isNotEmpty) {
        currentVersion = info.version;
        notifyListeners();
      }
    } catch (_) {}
  }

  bool _isNewer(String remote, String local) {
    final r = remote.replaceFirst('v', '').split('.').map((e) => int.tryParse(e) ?? 0).toList();
    final l = local.replaceFirst('v', '').split('.').map((e) => int.tryParse(e) ?? 0).toList();
    for (var i = 0; i < 3; i++) {
      final rv = i < r.length ? r[i] : 0;
      final lv = i < l.length ? l[i] : 0;
      if (rv > lv) return true;
      if (rv < lv) return false;
    }
    return false;
  }

  Future<void> checkForUpdates({bool silent = false}) async {
    checking = true;
    errorMessage = null;
    if (!silent) statusMessage = null;
    notifyListeners();

    try {
      final resp = await http
          .get(Uri.parse(_manifestUrl))
          .timeout(const Duration(seconds: 12));

      if (resp.statusCode == 200) {
        final data = jsonDecode(resp.body) as Map<String, dynamic>;
        final remoteVer = (data['version'] as String?) ?? '0.0.0';
        final assets = (data['assets'] as Map<String, dynamic>?) ?? {};

        ReleaseAssetInfo? parseAsset(String key) {
          final raw = assets[key];
          if (raw is Map<String, dynamic>) {
            return ReleaseAssetInfo.fromJson(raw);
          }
          return null;
        }

        if (_isNewer(remoteVer, currentVersion)) {
          availableRelease = ReleaseInfo(
            version: remoteVer,
            tag: (data['tag'] as String?) ?? 'v$remoteVer',
            releaseNotes: (data['release_notes'] as String?) ?? '',
            windowsInstaller: parseAsset('windows_installer'),
            androidApk:
                parseAsset('android_apk_arm64') ?? parseAsset('android_apk_universal'),
          );
          statusMessage = 'v$remoteVer';
        } else {
          availableRelease = null;
          if (!silent) statusMessage = 'up_to_date';
        }
      } else if (!silent) {
        errorMessage = 'HTTP ${resp.statusCode}';
      }
    } catch (e) {
      if (!silent) {
        errorMessage = e.toString();
      }
    } finally {
      checking = false;
      notifyListeners();
    }
  }

  Future<void> downloadAndInstall() async {
    final asset = availableRelease?.currentPlatformAsset;
    if (asset == null || asset.url.isEmpty) {
      errorMessage = 'No installer asset found for this platform';
      notifyListeners();
      return;
    }

    downloading = true;
    downloadProgress = 0.0;
    errorMessage = null;
    notifyListeners();

    try {
      final tmpDir = await getTemporaryDirectory();
      final targetPath = p.join(tmpDir.path, asset.filename);
      final req = http.Request('GET', Uri.parse(asset.url));
      final client = http.Client();
      final streamed = await client.send(req);

      if (streamed.statusCode != 200) {
        throw Exception('Download failed: HTTP ${streamed.statusCode}');
      }

      final total = streamed.contentLength ?? asset.size;
      int received = 0;
      final outFile = File(targetPath);
      final sink = outFile.openWrite();

      await for (final chunk in streamed.stream) {
        sink.add(chunk);
        received += chunk.length;
        if (total > 0) {
          downloadProgress = (received / total).clamp(0.0, 1.0);
          notifyListeners();
        }
      }
      await sink.flush();
      await sink.close();
      client.close();

      // Verify SHA-256 checksum
      if (asset.sha256.isNotEmpty) {
        final bytes = await outFile.readAsBytes();
        final digest = sha256.convert(bytes).toString().toLowerCase();
        if (digest != asset.sha256.toLowerCase()) {
          await outFile.delete();
          throw Exception('SHA-256 verification failed! Expected ${asset.sha256}, got $digest');
        }
      }

      if (Platform.isWindows) {
        await Process.start(
          targetPath,
          [
            '/VERYSILENT',
            '/SUPPRESSMSGBOXES',
            '/NORESTART',
            '/CLOSEAPPLICATIONS',
            '/RESTARTAPPLICATIONS',
          ],
          mode: ProcessStartMode.detached,
        );
        exit(0);
      } else if (Platform.isAndroid) {
        await MarkForgeBridge.instance.installAndroidApk(targetPath);
      }
    } catch (e) {
      errorMessage = e.toString();
    } finally {
      downloading = false;
      notifyListeners();
    }
  }
}
