import 'dart:io';

import 'package:flutter/foundation.dart';
import 'package:tray_manager/tray_manager.dart';
import 'package:window_manager/window_manager.dart';

class DesktopTrayService with TrayListener, WindowListener {
  DesktopTrayService._();
  static final DesktopTrayService instance = DesktopTrayService._();

  bool minimizeToTray = true;
  bool _initialized = false;

  Future<void> init({required bool isArabic, required bool minimize}) async {
    minimizeToTray = minimize;
    if (kIsWeb || !Platform.isWindows || _initialized) return;
    _initialized = true;

    await windowManager.ensureInitialized();
    await windowManager.setPreventClose(true);
    windowManager.addListener(this);

    final exeDir = File(Platform.resolvedExecutable).parent.path;
    final ico = '$exeDir\\data\\flutter_assets\\assets\\app_icon.ico';
    if (File(ico).existsSync()) {
      await trayManager.setIcon(ico);
    }
    await updateMenu(isArabic: isArabic);
    trayManager.addListener(this);
  }

  Future<void> updateMenu({required bool isArabic}) async {
    if (kIsWeb || !Platform.isWindows) return;
    await trayManager.setContextMenu(
      Menu(
        items: [
          MenuItem(
            key: 'show',
            label: isArabic ? 'إظهار MarkForge' : 'Show MarkForge',
          ),
          MenuItem.separator(),
          MenuItem(
            key: 'quit',
            label: isArabic ? 'إنهاء التطبيق' : 'Quit',
          ),
        ],
      ),
    );
  }

  @override
  void onTrayIconMouseDown() {
    windowManager.show();
    windowManager.focus();
  }

  @override
  void onTrayIconRightMouseDown() {
    trayManager.popUpContextMenu();
  }

  @override
  void onTrayMenuItemClick(MenuItem menuItem) {
    if (menuItem.key == 'show') {
      windowManager.show();
      windowManager.focus();
    } else if (menuItem.key == 'quit') {
      windowManager.destroy();
    }
  }

  @override
  void onWindowClose() async {
    if (minimizeToTray) {
      await windowManager.hide();
    } else {
      await windowManager.destroy();
    }
  }
}
