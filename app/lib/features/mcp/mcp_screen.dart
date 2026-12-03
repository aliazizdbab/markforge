import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'package:file_picker/file_picker.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:provider/provider.dart';

import '../../core/ffi/markforge_bridge.dart';
import '../../core/models/models.dart';
import '../../core/services/settings_service.dart';
import '../../l10n/app_strings.dart';

class McpScreen extends StatefulWidget {
  const McpScreen({super.key});

  @override
  State<McpScreen> createState() => _McpScreenState();
}

class _McpScreenState extends State<McpScreen> {
  McpStatusModel? _status;
  List<McpLogEntryModel> _logs = [];
  Timer? _refreshTimer;
  late TextEditingController _portCtrl;
  String? _error;

  @override
  void initState() {
    super.initState();
    final settings = context.read<SettingsService>();
    _portCtrl = TextEditingController(text: settings.mcpPort.toString());
    _refresh();
    _refreshTimer = Timer.periodic(const Duration(seconds: 2), (_) => _refresh());
  }

  @override
  void dispose() {
    _refreshTimer?.cancel();
    _portCtrl.dispose();
    super.dispose();
  }

  Future<void> _refresh() async {
    try {
      final st = await MarkForgeBridge.instance.getMcpStatus();
      final logs = await MarkForgeBridge.instance.getMcpLogs();
      if (!mounted) return;
      setState(() {
        _status = st;
        _logs = logs.reversed.toList();
      });
    } catch (_) {}
  }

  Future<void> _toggleServer(SettingsService settings) async {
    setState(() => _error = null);
    try {
      if (_status?.running == true) {
        final st = await MarkForgeBridge.instance.stopMcpServer();
        setState(() => _status = st);
      } else {
        settings.mcpPort = int.tryParse(_portCtrl.text.trim()) ?? 3847;
        await settings.save();
        final st = await MarkForgeBridge.instance.startMcpServer(settings.buildMcpConfig());
        setState(() => _status = st);
      }
    } catch (e) {
      setState(() => _error = e.toString());
    }
  }

  Future<void> _addAllowedDir(SettingsService settings) async {
    final path = await FilePicker.platform.getDirectoryPath();
    if (path == null) return;
    if (!settings.mcpAllowedDirs.contains(path)) {
      settings.mcpAllowedDirs.add(path);
      await settings.save();
      setState(() {});
    }
  }

  String _buildStdioConfig(SettingsService settings) {
    final exe = MarkForgeBridge.instance.resolveMcpCliPath();
    final args = <String>[];
    for (final d in settings.mcpAllowedDirs) {
      args.addAll(['--allow-dir', d]);
    }
    if (settings.useLocalAi) {
      args.add('--local-ai');
    }
    return const JsonEncoder.withIndent('  ').convert({
      'mcpServers': {
        'markforge': {
          'command': exe,
          'args': args,
        },
      },
    });
  }

  String _buildHttpConfig(SettingsService settings) {
    final port = _status?.running == true ? _status!.port : settings.mcpPort;
    final entry = <String, dynamic>{
      'url': 'http://127.0.0.1:$port/mcp',
    };
    if (settings.mcpExposeLan) {
      entry['headers'] = {'Authorization': 'Bearer ${settings.mcpBearerToken}'};
    }
    return const JsonEncoder.withIndent('  ').convert({
      'mcpServers': {
        'markforge': entry,
      },
    });
  }

  @override
  Widget build(BuildContext context) {
    final settings = context.watch<SettingsService>();
    final s = AppStrings(settings.isArabic);
    final running = _status?.running == true;

    return ListView(
      padding: const EdgeInsets.all(16),
      children: [
        Card(
          child: Padding(
            padding: const EdgeInsets.all(16),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Row(
                  children: [
                    Icon(
                      running ? Icons.hub : Icons.hub_outlined,
                      color: running ? Colors.green : Colors.grey,
                      size: 28,
                    ),
                    const SizedBox(width: 10),
                    Expanded(
                      child: Column(
                        crossAxisAlignment: CrossAxisAlignment.start,
                        children: [
                          Text(s.mcpTitle, style: Theme.of(context).textTheme.titleMedium),
                          Text(
                            running
                                ? '${s.mcpRunning} • ${_status!.endpointMcp}'
                                : s.mcpStopped,
                          ),
                        ],
                      ),
                    ),
                    FilledButton.icon(
                      onPressed: () => _toggleServer(settings),
                      icon: Icon(running ? Icons.stop : Icons.play_arrow),
                      label: Text(running ? s.stopMcp : s.startMcp),
                    ),
                  ],
                ),
                if (_error != null) ...[
                  const SizedBox(height: 10),
                  Text(_error!, style: TextStyle(color: Theme.of(context).colorScheme.error)),
                ],
                const SizedBox(height: 14),
                Row(
                  children: [
                    SizedBox(
                      width: 140,
                      child: TextField(
                        controller: _portCtrl,
                        keyboardType: TextInputType.number,
                        decoration: InputDecoration(
                          labelText: s.portLabel,
                          border: const OutlineInputBorder(),
                          isDense: true,
                        ),
                      ),
                    ),
                    const SizedBox(width: 16),
                    Expanded(
                      child: SwitchListTile(
                        dense: true,
                        contentPadding: EdgeInsets.zero,
                        title: Text(s.exposeLan),
                        value: settings.mcpExposeLan,
                        onChanged: (v) async {
                          settings.mcpExposeLan = v;
                          await settings.save();
                          setState(() {});
                        },
                      ),
                    ),
                  ],
                ),
                if (settings.mcpExposeLan) ...[
                  const SizedBox(height: 10),
                  Row(
                    children: [
                      Expanded(
                        child: SelectableText(
                          '${s.bearerToken}: ${settings.mcpBearerToken}',
                          style: const TextStyle(fontFamily: 'monospace'),
                        ),
                      ),
                      IconButton(
                        tooltip: s.copyMarkdown,
                        onPressed: () async {
                          await Clipboard.setData(
                            ClipboardData(text: settings.mcpBearerToken),
                          );
                          if (context.mounted) {
                            ScaffoldMessenger.of(context)
                                .showSnackBar(SnackBar(content: Text(s.copied)));
                          }
                        },
                        icon: const Icon(Icons.copy),
                      ),
                      TextButton(
                        onPressed: () => settings.regenerateMcpToken(),
                        child: Text(s.regenerate),
                      ),
                    ],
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
                    Expanded(
                      child: Text(s.allowedDirs, style: Theme.of(context).textTheme.titleSmall),
                    ),
                    FilledButton.tonalIcon(
                      onPressed: () => _addAllowedDir(settings),
                      icon: const Icon(Icons.create_new_folder_outlined),
                      label: Text(s.addAllowedDir),
                    ),
                  ],
                ),
                const SizedBox(height: 8),
                if (settings.mcpAllowedDirs.isEmpty)
                  Text(
                    s.t(
                      'أضف مجلداً واحداً على الأقل للسماح لوكلاء الذكاء الاصطناعي بقراءة وتحويل الملفات داخله.',
                      'Add at least one folder to allow AI agents to convert & read documents inside it.',
                    ),
                  )
                else
                  ...settings.mcpAllowedDirs.map(
                    (d) => ListTile(
                      dense: true,
                      leading: const Icon(Icons.folder_shared_outlined),
                      title: Text(d),
                      trailing: IconButton(
                        icon: const Icon(Icons.close),
                        onPressed: () async {
                          settings.mcpAllowedDirs.remove(d);
                          await settings.save();
                          setState(() {});
                        },
                      ),
                    ),
                  ),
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
                Text(s.mcpConfigs, style: Theme.of(context).textTheme.titleSmall),
                const SizedBox(height: 10),
                if (Platform.isWindows) ...[
                  _ConfigSnippetBox(
                    title: 'Claude Desktop / Cursor / Antigravity (stdio)',
                    jsonText: _buildStdioConfig(settings),
                    copiedLabel: s.copied,
                  ),
                  const SizedBox(height: 12),
                ],
                _ConfigSnippetBox(
                  title: 'Streamable HTTP (/mcp)',
                  jsonText: _buildHttpConfig(settings),
                  copiedLabel: s.copied,
                ),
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
                Text(s.mcpLogs, style: Theme.of(context).textTheme.titleSmall),
                const SizedBox(height: 8),
                if (_logs.isEmpty)
                  Text(s.t('لا توجد طلبات MCP مسجلة بعد.', 'No MCP requests logged yet.'))
                else
                  ..._logs.take(25).map(
                        (l) => ListTile(
                          dense: true,
                          leading: Icon(
                            l.status == 'ok' ? Icons.check_circle_outline : Icons.error_outline,
                            color: l.status == 'ok' ? Colors.green : Colors.red,
                            size: 18,
                          ),
                          title: Text('${l.method}${l.toolName != null ? " (${l.toolName})" : ""}'),
                          subtitle: Text('[${l.transport}] ${l.detail} • ${l.durationMs}ms'),
                        ),
                      ),
              ],
            ),
          ),
        ),
      ],
    );
  }
}

class _ConfigSnippetBox extends StatelessWidget {
  final String title;
  final String jsonText;
  final String copiedLabel;

  const _ConfigSnippetBox({
    required this.title,
    required this.jsonText,
    required this.copiedLabel,
  });

  @override
  Widget build(BuildContext context) {
    return Container(
      padding: const EdgeInsets.all(12),
      decoration: BoxDecoration(
        color: Theme.of(context).colorScheme.surfaceContainerHighest,
        borderRadius: BorderRadius.circular(10),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Row(
            children: [
              Expanded(child: Text(title, style: Theme.of(context).textTheme.labelLarge)),
              IconButton(
                icon: const Icon(Icons.copy, size: 18),
                onPressed: () async {
                  await Clipboard.setData(ClipboardData(text: jsonText));
                  if (context.mounted) {
                    ScaffoldMessenger.of(context)
                        .showSnackBar(SnackBar(content: Text(copiedLabel)));
                  }
                },
              ),
            ],
          ),
          SelectableText(
            jsonText,
            style: const TextStyle(fontFamily: 'monospace', fontSize: 12),
          ),
        ],
      ),
    );
  }
}
