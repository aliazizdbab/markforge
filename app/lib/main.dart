import 'package:flutter/material.dart';
import 'package:provider/provider.dart';

import 'app.dart';
import 'core/ffi/markforge_bridge.dart';
import 'core/services/folder_watcher_service.dart';
import 'core/services/settings_service.dart';
import 'core/services/tray_service.dart';
import 'core/services/updater_service.dart';

Future<void> main() async {
  WidgetsFlutterBinding.ensureInitialized();

  await MarkForgeBridge.instance.ensureInitialized();

  final settings = SettingsService();
  await settings.load();

  final updater = UpdaterService();
  await updater.init();
  // Fire-and-forget silent check for instant GitHub updates
  updater.checkForUpdates(silent: true);

  final watcher = FolderWatcherService(settings);
  await watcher.syncWithSettings();

  await DesktopTrayService.instance.init(
    isArabic: settings.isArabic,
    minimize: settings.minimizeToTray,
  );

  runApp(
    MultiProvider(
      providers: [
        ChangeNotifierProvider.value(value: settings),
        ChangeNotifierProvider.value(value: updater),
        ChangeNotifierProvider.value(value: watcher),
      ],
      child: const MarkForgeApp(),
    ),
  );
}
