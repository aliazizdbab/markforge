import 'dart:io';

import 'package:flutter/material.dart';
import 'package:provider/provider.dart';

import '../../core/ffi/markforge_bridge.dart';
import '../../core/services/settings_service.dart';
import '../../core/services/tray_service.dart';
import '../../core/services/updater_service.dart';
import '../../l10n/app_strings.dart';

class SettingsScreen extends StatelessWidget {
  const SettingsScreen({super.key});

  @override
  Widget build(BuildContext context) {
    final settings = context.watch<SettingsService>();
    final updater = context.watch<UpdaterService>();
    final s = AppStrings(settings.isArabic);

    return ListView(
      padding: const EdgeInsets.all(16),
      children: [
        Card(
          child: Padding(
            padding: const EdgeInsets.all(16),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Text(s.settingsTitle, style: Theme.of(context).textTheme.titleMedium),
                const SizedBox(height: 12),
                Row(
                  children: [
                    Expanded(child: Text(s.language)),
                    SegmentedButton<bool>(
                      segments: const [
                        ButtonSegment(value: true, label: Text('العربية')),
                        ButtonSegment(value: false, label: Text('English')),
                      ],
                      selected: {settings.isArabic},
                      onSelectionChanged: (v) async {
                        await settings.setLanguage(v.first);
                        await DesktopTrayService.instance
                            .updateMenu(isArabic: settings.isArabic);
                      },
                    ),
                  ],
                ),
                const SizedBox(height: 12),
                Row(
                  children: [
                    Expanded(child: Text(s.theme)),
                    SegmentedButton<ThemeMode>(
                      segments: [
                        ButtonSegment(value: ThemeMode.system, label: Text(s.themeSystem)),
                        ButtonSegment(value: ThemeMode.dark, label: Text(s.themeDark)),
                        ButtonSegment(value: ThemeMode.light, label: Text(s.themeLight)),
                      ],
                      selected: {settings.themeMode},
                      onSelectionChanged: (v) async {
                        await settings.setThemeMode(v.first);
                      },
                    ),
                  ],
                ),
                if (Platform.isWindows) ...[
                  const Divider(height: 22),
                  SwitchListTile(
                    contentPadding: EdgeInsets.zero,
                    title: Text(s.minimizeToTray),
                    value: settings.minimizeToTray,
                    onChanged: (v) async {
                      DesktopTrayService.instance.minimizeToTray = v;
                      await settings.setMinimizeToTray(v);
                    },
                  ),
                ],
                if (Platform.isAndroid) ...[
                  const Divider(height: 22),
                  FilledButton.tonalIcon(
                    onPressed: () =>
                        MarkForgeBridge.instance.requestAndroidManageStorage(),
                    icon: const Icon(Icons.security),
                    label: Text(s.storagePermission),
                  ),
                ],
              ],
            ),
          ),
        ),
        const SizedBox(height: 12),
        Card(
          child: Padding(
            padding: const EdgeInsets.all(16),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Row(
                  children: [
                    const Icon(Icons.system_update_alt_rounded),
                    const SizedBox(width: 10),
                    Expanded(
                      child: Text(s.updatesTitle,
                          style: Theme.of(context).textTheme.titleMedium),
                    ),
                    Text('${s.currentVersion}: v${updater.currentVersion}'),
                  ],
                ),
                const SizedBox(height: 12),
                if (updater.availableRelease != null) ...[
                  Container(
                    width: double.infinity,
                    padding: const EdgeInsets.all(12),
                    decoration: BoxDecoration(
                      color: Theme.of(context).colorScheme.primaryContainer,
                      borderRadius: BorderRadius.circular(12),
                    ),
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        Text(
                          '${s.updateAvailable}: ${updater.availableRelease!.tag}',
                          style: Theme.of(context).textTheme.titleSmall,
                        ),
                        if (updater.availableRelease!.releaseNotes.isNotEmpty) ...[
                          const SizedBox(height: 6),
                          Text(updater.availableRelease!.releaseNotes),
                        ],
                      ],
                    ),
                  ),
                  const SizedBox(height: 12),
                ] else if (updater.statusMessage == 'up_to_date') ...[
                  Text(s.upToDate, style: const TextStyle(color: Colors.green)),
                  const SizedBox(height: 8),
                ],
                if (updater.errorMessage != null) ...[
                  Text(
                    updater.errorMessage!,
                    style: TextStyle(color: Theme.of(context).colorScheme.error),
                  ),
                  const SizedBox(height: 8),
                ],
                if (updater.downloading) ...[
                  LinearProgressIndicator(value: updater.downloadProgress),
                  const SizedBox(height: 8),
                  Text('${(updater.downloadProgress * 100).toStringAsFixed(0)}%'),
                  const SizedBox(height: 8),
                ],
                Wrap(
                  spacing: 10,
                  children: [
                    OutlinedButton.icon(
                      onPressed: updater.checking || updater.downloading
                          ? null
                          : () => updater.checkForUpdates(),
                      icon: const Icon(Icons.refresh),
                      label: Text(s.checkUpdates),
                    ),
                    if (updater.availableRelease != null)
                      FilledButton.icon(
                        onPressed: updater.downloading
                            ? null
                            : () => updater.downloadAndInstall(),
                        icon: const Icon(Icons.download_for_offline_outlined),
                        label: Text(s.updateNow),
                      ),
                  ],
                ),
              ],
            ),
          ),
        ),
      ],
    );
  }
}
