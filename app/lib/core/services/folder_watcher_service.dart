import 'dart:async';
import 'dart:io';

import 'package:flutter/foundation.dart';
import 'package:path/path.dart' as p;
import 'package:watcher/watcher.dart';

import '../ffi/markforge_bridge.dart';
import '../models/models.dart';
import 'settings_service.dart';

class WatchEventLog {
  final DateTime time;
  final String filePath;
  final String status;

  WatchEventLog({
    required this.time,
    required this.filePath,
    required this.status,
  });
}

class FolderWatcherService extends ChangeNotifier {
  final SettingsService settings;
  final Map<String, StreamSubscription<WatchEvent>> _subs = {};
  final Map<String, Timer> _debounce = {};
  final List<WatchEventLog> eventLogs = [];

  static const Set<String> _supportedExts = {
    '.docx',
    '.xlsx',
    '.xls',
    '.csv',
    '.pdf',
    '.png',
    '.jpg',
    '.jpeg',
    '.webp',
    '.tiff',
    '.tif',
    '.bmp',
    '.txt',
    '.rtf',
    '.html',
    '.htm',
  };

  FolderWatcherService(this.settings);

  Future<void> syncWithSettings() async {
    for (final sub in _subs.values) {
      await sub.cancel();
    }
    _subs.clear();

    for (final rule in settings.watchRules) {
      if (!rule.active) continue;
      final dir = Directory(rule.folderPath);
      if (!dir.existsSync()) continue;

      final watcher = DirectoryWatcher(rule.folderPath);
      final sub = watcher.events.listen((event) {
        if (event.type == ChangeType.REMOVE) return;
        final ext = p.extension(event.path).toLowerCase();
        if (!_supportedExts.contains(ext)) return;
        if (event.path.contains('${Platform.pathSeparator}assets${Platform.pathSeparator}')) {
          return;
        }
        _scheduleConvert(event.path, rule);
      });
      _subs[rule.folderPath] = sub;
    }
  }

  void _scheduleConvert(String filePath, WatchRuleModel rule) {
    _debounce[filePath]?.cancel();
    _debounce[filePath] = Timer(const Duration(milliseconds: 900), () async {
      _debounce.remove(filePath);
      try {
        final opts = settings.buildConversionOptions(
          overrideOutputDir: rule.outputDir.isEmpty ? null : rule.outputDir,
        );
        opts.outputMode =
            rule.outputDir.isEmpty ? OutputMode.sideBySide : OutputMode.mirrored;
        await MarkForgeBridge.instance.convertFile(
          inputPath: filePath,
          rootInputDir: rule.folderPath,
          options: opts,
        );
        _addLog(filePath, 'Converted');
      } catch (e) {
        _addLog(filePath, 'Error: $e');
      }
    });
  }

  void _addLog(String path, String status) {
    eventLogs.insert(
      0,
      WatchEventLog(time: DateTime.now(), filePath: path, status: status),
    );
    if (eventLogs.length > 100) {
      eventLogs.removeLast();
    }
    notifyListeners();
  }

  @override
  void dispose() {
    for (final s in _subs.values) {
      s.cancel();
    }
    for (final t in _debounce.values) {
      t.cancel();
    }
    super.dispose();
  }
}
