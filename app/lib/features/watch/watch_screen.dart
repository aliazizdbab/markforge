import 'package:file_picker/file_picker.dart';
import 'package:flutter/material.dart';
import 'package:path/path.dart' as p;
import 'package:provider/provider.dart';

import '../../core/models/models.dart';
import '../../core/services/folder_watcher_service.dart';
import '../../core/services/settings_service.dart';
import '../../l10n/app_strings.dart';

class WatchScreen extends StatelessWidget {
  const WatchScreen({super.key});

  Future<void> _addRule(
    BuildContext context,
    SettingsService settings,
    FolderWatcherService watcher,
  ) async {
    final folder = await FilePicker.platform.getDirectoryPath();
    if (folder == null) return;
    if (!context.mounted) return;
    final outDir = await FilePicker.platform.getDirectoryPath();
    settings.watchRules.add(
      WatchRuleModel(
        folderPath: folder,
        outputDir: outDir ?? '',
        recursive: true,
        active: true,
      ),
    );
    await settings.save();
    await watcher.syncWithSettings();
  }

  @override
  Widget build(BuildContext context) {
    final settings = context.watch<SettingsService>();
    final watcher = context.watch<FolderWatcherService>();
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
                Text(s.watchTitle, style: Theme.of(context).textTheme.titleMedium),
                const SizedBox(height: 6),
                Text(s.watchDesc),
                const SizedBox(height: 12),
                FilledButton.icon(
                  onPressed: () => _addRule(context, settings, watcher),
                  icon: const Icon(Icons.add_circle_outline),
                  label: Text(s.addWatchFolder),
                ),
              ],
            ),
          ),
        ),
        const SizedBox(height: 12),
        if (settings.watchRules.isEmpty)
          Card(
            child: Padding(
              padding: const EdgeInsets.all(24),
              child: Center(child: Text(s.noWatchFolders)),
            ),
          )
        else
          ...settings.watchRules.asMap().entries.map((entry) {
            final idx = entry.key;
            final rule = entry.value;
            return Card(
              child: SwitchListTile(
                secondary: IconButton(
                  icon: const Icon(Icons.delete_outline),
                  onPressed: () async {
                    settings.watchRules.removeAt(idx);
                    await settings.save();
                    await watcher.syncWithSettings();
                  },
                ),
                title: Text(rule.folderPath),
                subtitle: Text(
                  rule.outputDir.isEmpty
                      ? s.t('الإخراج: بجوار الملف الأصلي', 'Output: Side-by-Side')
                      : '${s.pickOutputDir}: ${rule.outputDir}',
                ),
                value: rule.active,
                onChanged: (v) async {
                  rule.active = v;
                  await settings.save();
                  await watcher.syncWithSettings();
                },
              ),
            );
          }),
        const SizedBox(height: 16),
        Text(s.watchEvents, style: Theme.of(context).textTheme.titleSmall),
        const SizedBox(height: 8),
        if (watcher.eventLogs.isEmpty)
          Card(
            child: Padding(
              padding: const EdgeInsets.all(16),
              child: Text(s.t('لا توجد أحداث مسجلة بعد.', 'No events recorded yet.')),
            ),
          )
        else
          Card(
            child: Column(
              children: watcher.eventLogs
                  .take(30)
                  .map(
                    (e) => ListTile(
                      dense: true,
                      leading: const Icon(Icons.bolt, size: 18),
                      title: Text(p.basename(e.filePath)),
                      subtitle: Text('${e.status} • ${e.time.toIso8601String()}'),
                    ),
                  )
                  .toList(),
            ),
          ),
      ],
    );
  }
}
