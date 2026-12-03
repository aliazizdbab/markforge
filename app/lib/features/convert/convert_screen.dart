import 'dart:async';
import 'dart:io';

import 'package:desktop_drop/desktop_drop.dart';
import 'package:file_picker/file_picker.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_markdown/flutter_markdown.dart';
import 'package:path/path.dart' as p;
import 'package:provider/provider.dart';

import '../../core/ffi/markforge_bridge.dart';
import '../../core/models/models.dart';
import '../../core/services/settings_service.dart';
import '../../l10n/app_strings.dart';

class ConvertScreen extends StatefulWidget {
  const ConvertScreen({super.key});

  @override
  State<ConvertScreen> createState() => _ConvertScreenState();
}

class _ConvertScreenState extends State<ConvertScreen> {
  final List<String> _selectedFiles = [];
  String? _selectedFolder;
  bool _dragging = false;

  JobStateModel? _activeJob;
  Timer? _pollTimer;
  String? _previewPath;
  String _previewContent = '';
  bool _rawMode = false;
  String? _errorMsg;

  @override
  void dispose() {
    _pollTimer?.cancel();
    super.dispose();
  }

  Future<void> _pickFiles() async {
    final res = await FilePicker.platform.pickFiles(
      allowMultiple: true,
      type: FileType.custom,
      allowedExtensions: const [
        'docx',
        'xlsx',
        'xls',
        'csv',
        'pdf',
        'png',
        'jpg',
        'jpeg',
        'webp',
        'tiff',
        'tif',
        'bmp',
        'txt',
        'rtf',
        'html',
        'htm',
      ],
    );
    if (res == null) return;
    setState(() {
      for (final f in res.files) {
        if (f.path != null && !_selectedFiles.contains(f.path)) {
          _selectedFiles.add(f.path!);
        }
      }
      _errorMsg = null;
    });
  }

  Future<void> _pickFolder() async {
    final path = await FilePicker.platform.getDirectoryPath();
    if (path == null) return;
    setState(() {
      _selectedFolder = path;
      _errorMsg = null;
    });
  }

  Future<void> _pickOutputFolder(SettingsService settings) async {
    final path = await FilePicker.platform.getDirectoryPath();
    if (path == null) return;
    settings.outputDir = path;
    await settings.save();
    setState(() {});
  }

  Future<void> _startJob(SettingsService settings) async {
    if (_selectedFiles.isEmpty && _selectedFolder == null) return;
    setState(() {
      _errorMsg = null;
      _previewContent = '';
      _previewPath = null;
    });

    try {
      final opts = settings.buildConversionOptions();
      final job = await MarkForgeBridge.instance.startBatchJob(
        files: List<String>.from(_selectedFiles),
        folder: _selectedFolder,
        recursive: settings.includeSubfolders,
        options: opts,
      );
      setState(() => _activeJob = job);
      _pollTimer?.cancel();
      _pollTimer = Timer.periodic(const Duration(milliseconds: 250), (_) async {
        try {
          final updated = await MarkForgeBridge.instance.getJobStatus(job.jobId);
          if (!mounted) return;
          setState(() => _activeJob = updated);
          if (updated.isTerminal) {
            _pollTimer?.cancel();
            final targetPreview = updated.mergedOutputPath ??
                updated.items
                    .where((i) => i.outputPath != null && i.state == 'done')
                    .map((i) => i.outputPath!)
                    .firstOrNull;
            if (targetPreview != null) {
              await _loadPreview(targetPreview);
            }
          }
        } catch (_) {
          _pollTimer?.cancel();
        }
      });
    } catch (e) {
      setState(() => _errorMsg = e.toString());
    }
  }

  Future<void> _loadPreview(String mdPath) async {
    try {
      final f = File(mdPath);
      if (await f.exists()) {
        final content = await f.readAsString();
        if (!mounted) return;
        setState(() {
          _previewPath = mdPath;
          _previewContent = content;
        });
      }
    } catch (_) {}
  }

  Future<void> _controlJob(String action) async {
    if (_activeJob == null) return;
    await MarkForgeBridge.instance.controlJob(_activeJob!.jobId, action);
    final updated = await MarkForgeBridge.instance.getJobStatus(_activeJob!.jobId);
    if (mounted) setState(() => _activeJob = updated);
  }

  @override
  Widget build(BuildContext context) {
    final settings = context.watch<SettingsService>();
    final s = AppStrings(settings.isArabic);
    final isWide = MediaQuery.of(context).size.width >= 960;

    final leftPane = ListView(
      padding: const EdgeInsets.all(16),
      children: [
        _buildDropZone(context, s, settings),
        const SizedBox(height: 12),
        _buildOptionsCard(context, s, settings),
        if (_errorMsg != null) ...[
          const SizedBox(height: 12),
          Card(
            color: Theme.of(context).colorScheme.errorContainer,
            child: Padding(
              padding: const EdgeInsets.all(12),
              child: Text(_errorMsg!),
            ),
          ),
        ],
        const SizedBox(height: 12),
        _buildQueueCard(context, s),
      ],
    );

    final rightPane = Padding(
      padding: const EdgeInsets.all(16),
      child: _buildPreviewCard(context, s),
    );

    if (isWide) {
      return Row(
        children: [
          Expanded(flex: 5, child: leftPane),
          const VerticalDivider(width: 1),
          Expanded(flex: 5, child: rightPane),
        ],
      );
    }

    return ListView(
      padding: const EdgeInsets.all(12),
      children: [
        _buildDropZone(context, s, settings),
        const SizedBox(height: 12),
        _buildOptionsCard(context, s, settings),
        if (_errorMsg != null) ...[
          const SizedBox(height: 12),
          Card(
            color: Theme.of(context).colorScheme.errorContainer,
            child: Padding(
              padding: const EdgeInsets.all(12),
              child: Text(_errorMsg!),
            ),
          ),
        ],
        const SizedBox(height: 12),
        _buildQueueCard(context, s),
        const SizedBox(height: 12),
        SizedBox(height: 420, child: _buildPreviewCard(context, s)),
      ],
    );
  }

  Widget _buildDropZone(
      BuildContext context, AppStrings s, SettingsService settings) {
    final theme = Theme.of(context);
    final inner = Container(
      padding: const EdgeInsets.all(18),
      decoration: BoxDecoration(
        borderRadius: BorderRadius.circular(16),
        border: Border.all(
          color: _dragging
              ? theme.colorScheme.primary
              : theme.colorScheme.outlineVariant,
          width: _dragging ? 2 : 1,
        ),
        color: _dragging
            ? theme.colorScheme.primaryContainer.withValues(alpha: 0.25)
            : theme.colorScheme.surfaceContainerLow,
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Row(
            children: [
              Icon(Icons.document_scanner_outlined,
                  size: 32, color: theme.colorScheme.primary),
              const SizedBox(width: 12),
              Expanded(
                child: Text(s.dropHint, style: theme.textTheme.bodyMedium),
              ),
            ],
          ),
          const SizedBox(height: 14),
          Wrap(
            spacing: 8,
            runSpacing: 8,
            children: [
              FilledButton.tonalIcon(
                onPressed: _pickFiles,
                icon: const Icon(Icons.note_add_outlined),
                label: Text(s.pickFiles),
              ),
              FilledButton.tonalIcon(
                onPressed: _pickFolder,
                icon: const Icon(Icons.create_new_folder_outlined),
                label: Text(s.pickFolder),
              ),
              if (_selectedFiles.isNotEmpty || _selectedFolder != null)
                TextButton.icon(
                  onPressed: () => setState(() {
                    _selectedFiles.clear();
                    _selectedFolder = null;
                  }),
                  icon: const Icon(Icons.clear_all),
                  label: Text(s.clearQueue),
                ),
            ],
          ),
          if (_selectedFolder != null || _selectedFiles.isNotEmpty) ...[
            const Divider(height: 22),
            if (_selectedFolder != null)
              Chip(
                avatar: const Icon(Icons.folder, size: 18),
                label: Text(_selectedFolder!, overflow: TextOverflow.ellipsis),
                onDeleted: () => setState(() => _selectedFolder = null),
              ),
            if (_selectedFiles.isNotEmpty)
              Padding(
                padding: const EdgeInsets.only(top: 6),
                child: Wrap(
                  spacing: 6,
                  runSpacing: 6,
                  children: _selectedFiles
                      .take(12)
                      .map(
                        (f) => Chip(
                          label: Text(p.basename(f)),
                          onDeleted: () => setState(() => _selectedFiles.remove(f)),
                        ),
                      )
                      .toList(),
                ),
              ),
            if (_selectedFiles.length > 12)
              Padding(
                padding: const EdgeInsets.only(top: 6),
                child: Text('+ ${_selectedFiles.length - 12} more files'),
              ),
          ],
          const SizedBox(height: 14),
          FilledButton.icon(
            onPressed: (_selectedFiles.isEmpty && _selectedFolder == null)
                ? null
                : () => _startJob(settings),
            icon: const Icon(Icons.play_arrow_rounded),
            label: Text(s.startConversion),
          ),
        ],
      ),
    );

    if (Platform.isWindows) {
      return DropTarget(
        onDragEntered: (_) => setState(() => _dragging = true),
        onDragExited: (_) => setState(() => _dragging = false),
        onDragDone: (details) {
          setState(() {
            _dragging = false;
            for (final item in details.files) {
              final path = item.path;
              if (FileSystemEntity.isDirectorySync(path)) {
                _selectedFolder = path;
              } else if (!_selectedFiles.contains(path)) {
                _selectedFiles.add(path);
              }
            }
          });
        },
        child: inner,
      );
    }
    return inner;
  }

  Widget _buildOptionsCard(
      BuildContext context, AppStrings s, SettingsService settings) {
    return Card(
      child: Padding(
        padding: const EdgeInsets.all(14),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Text(s.outputMode, style: Theme.of(context).textTheme.titleSmall),
            const SizedBox(height: 8),
            SegmentedButton<OutputMode>(
              segments: [
                ButtonSegment(
                  value: OutputMode.mirrored,
                  label: Text(s.modeMirrored),
                ),
                ButtonSegment(
                  value: OutputMode.sideBySide,
                  label: Text(s.modeSideBySide),
                ),
                ButtonSegment(
                  value: OutputMode.mergedKnowledgeBase,
                  label: Text(s.modeMerged),
                ),
              ],
              selected: {settings.outputMode},
              onSelectionChanged: (val) {
                settings.outputMode = val.first;
                settings.save();
                setState(() {});
              },
            ),
            if (settings.outputMode != OutputMode.sideBySide) ...[
              const SizedBox(height: 10),
              Row(
                children: [
                  Expanded(
                    child: Text(
                      settings.outputDir ??
                          s.t('افتراضي: مجلد markforge_output',
                              'Default: markforge_output folder'),
                      overflow: TextOverflow.ellipsis,
                    ),
                  ),
                  const SizedBox(width: 8),
                  OutlinedButton.icon(
                    onPressed: () => _pickOutputFolder(settings),
                    icon: const Icon(Icons.folder_open, size: 18),
                    label: Text(s.pickOutputDir),
                  ),
                ],
              ),
            ],
            const Divider(height: 20),
            SwitchListTile(
              dense: true,
              contentPadding: EdgeInsets.zero,
              title: Text(s.optOcr),
              value: settings.useOcr,
              onChanged: (v) {
                settings.useOcr = v;
                settings.save();
                setState(() {});
              },
            ),
            SwitchListTile(
              dense: true,
              contentPadding: EdgeInsets.zero,
              title: Text(s.optLocalAi),
              value: settings.useLocalAi,
              onChanged: (v) {
                settings.useLocalAi = v;
                settings.save();
                setState(() {});
              },
            ),
            SwitchListTile(
              dense: true,
              contentPadding: EdgeInsets.zero,
              title: Text(s.optFrontmatter),
              value: settings.includeFrontmatter,
              onChanged: (v) {
                settings.includeFrontmatter = v;
                settings.save();
                setState(() {});
              },
            ),
            SwitchListTile(
              dense: true,
              contentPadding: EdgeInsets.zero,
              title: Text(s.optSkipUnchanged),
              value: settings.skipUnchanged,
              onChanged: (v) {
                settings.skipUnchanged = v;
                settings.save();
                setState(() {});
              },
            ),
            SwitchListTile(
              dense: true,
              contentPadding: EdgeInsets.zero,
              title: Text(s.optExtractImages),
              value: settings.extractImages,
              onChanged: (v) {
                settings.extractImages = v;
                settings.save();
                setState(() {});
              },
            ),
            SwitchListTile(
              dense: true,
              contentPadding: EdgeInsets.zero,
              title: Text(s.includeSubfolders),
              value: settings.includeSubfolders,
              onChanged: (v) {
                settings.includeSubfolders = v;
                settings.save();
                setState(() {});
              },
            ),
          ],
        ),
      ),
    );
  }

  Widget _buildQueueCard(BuildContext context, AppStrings s) {
    final job = _activeJob;
    if (job == null) {
      return const SizedBox.shrink();
    }
    final doneCount = job.completedFiles + job.skippedFiles + job.failedFiles;
    final progress = job.totalFiles == 0 ? 0.0 : doneCount / job.totalFiles;

    return Card(
      child: Padding(
        padding: const EdgeInsets.all(14),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Row(
              children: [
                Text(s.queueTitle, style: Theme.of(context).textTheme.titleSmall),
                const Spacer(),
                Text('$doneCount / ${job.totalFiles} (${job.status})'),
              ],
            ),
            const SizedBox(height: 8),
            LinearProgressIndicator(value: progress),
            const SizedBox(height: 8),
            if (!job.isTerminal)
              Wrap(
                spacing: 8,
                children: [
                  if (job.status == 'running')
                    OutlinedButton.icon(
                      onPressed: () => _controlJob('pause'),
                      icon: const Icon(Icons.pause),
                      label: Text(s.pause),
                    ),
                  if (job.status == 'paused')
                    OutlinedButton.icon(
                      onPressed: () => _controlJob('resume'),
                      icon: const Icon(Icons.play_arrow),
                      label: Text(s.resume),
                    ),
                  OutlinedButton.icon(
                    onPressed: () => _controlJob('cancel'),
                    icon: const Icon(Icons.stop),
                    label: Text(s.cancel),
                  ),
                ],
              ),
            if (job.mergedOutputPath != null) ...[
              const SizedBox(height: 8),
              ListTile(
                dense: true,
                leading: const Icon(Icons.library_books_outlined),
                title: Text(p.basename(job.mergedOutputPath!)),
                subtitle: Text(job.mergedOutputPath!),
                onTap: () => _loadPreview(job.mergedOutputPath!),
              ),
            ],
            const SizedBox(height: 8),
            ...job.items.map(
              (item) => ListTile(
                dense: true,
                leading: Icon(
                  switch (item.state) {
                    'done' => Icons.check_circle,
                    'skipped' => Icons.fast_forward,
                    'failed' => Icons.error,
                    'processing' => Icons.hourglass_top,
                    _ => Icons.schedule,
                  },
                  color: switch (item.state) {
                    'done' => Colors.green,
                    'skipped' => Colors.blueGrey,
                    'failed' => Colors.red,
                    _ => null,
                  },
                ),
                title: Text(p.basename(item.sourcePath)),
                subtitle: Text(
                  item.error ??
                      (item.usedLocalAi
                          ? 'Local AI + Markdown (${item.durationMs}ms)'
                          : item.usedOcr
                              ? 'Offline OCR (${item.durationMs}ms)'
                              : '${item.state} (${item.durationMs}ms)'),
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                ),
                onTap: item.outputPath != null
                    ? () => _loadPreview(item.outputPath!)
                    : null,
              ),
            ),
          ],
        ),
      ),
    );
  }

  Widget _buildPreviewCard(BuildContext context, AppStrings s) {
    return Card(
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Padding(
            padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 10),
            child: Row(
              children: [
                Expanded(
                  child: Text(
                    _previewPath != null ? p.basename(_previewPath!) : s.previewTitle,
                    style: Theme.of(context).textTheme.titleSmall,
                    overflow: TextOverflow.ellipsis,
                  ),
                ),
                SegmentedButton<bool>(
                  segments: [
                    ButtonSegment(value: false, label: Text(s.renderedView)),
                    ButtonSegment(value: true, label: Text(s.rawView)),
                  ],
                  selected: {_rawMode},
                  onSelectionChanged: (v) => setState(() => _rawMode = v.first),
                ),
                const SizedBox(width: 8),
                IconButton(
                  tooltip: s.copyMarkdown,
                  onPressed: _previewContent.isEmpty
                      ? null
                      : () async {
                          await Clipboard.setData(ClipboardData(text: _previewContent));
                          if (context.mounted) {
                            ScaffoldMessenger.of(context)
                                .showSnackBar(SnackBar(content: Text(s.copied)));
                          }
                        },
                  icon: const Icon(Icons.copy_all_outlined),
                ),
              ],
            ),
          ),
          const Divider(height: 1),
          Expanded(
            child: _previewContent.isEmpty
                ? Center(
                    child: Padding(
                      padding: const EdgeInsets.all(24),
                      child: Text(s.noPreviewYet, textAlign: TextAlign.center),
                    ),
                  )
                : _rawMode
                    ? SingleChildScrollView(
                        padding: const EdgeInsets.all(14),
                        child: SelectableText(
                          _previewContent,
                          style: const TextStyle(fontFamily: 'monospace', fontSize: 13),
                        ),
                      )
                    : Markdown(
                        data: _previewContent,
                        selectable: true,
                      ),
          ),
        ],
      ),
    );
  }
}
