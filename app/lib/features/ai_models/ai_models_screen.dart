import 'package:flutter/material.dart';
import 'package:provider/provider.dart';

import '../../core/ffi/markforge_bridge.dart';
import '../../core/models/models.dart';
import '../../core/services/settings_service.dart';
import '../../l10n/app_strings.dart';

class AiModelsScreen extends StatefulWidget {
  const AiModelsScreen({super.key});

  @override
  State<AiModelsScreen> createState() => _AiModelsScreenState();
}

class _AiModelsScreenState extends State<AiModelsScreen> {
  LocalAiDetectionModel? _detection;
  List<OcrPackModel> _packs = [];
  bool _detecting = false;
  final Set<String> _downloadingIds = {};
  String? _error;

  @override
  void initState() {
    super.initState();
    _loadAll();
  }

  Future<void> _loadAll() async {
    await _refreshPacks();
    await _detectLocalAi();
  }

  Future<void> _refreshPacks() async {
    try {
      final list = await MarkForgeBridge.instance.listOcrPacks();
      if (mounted) setState(() => _packs = list);
    } catch (_) {}
  }

  Future<void> _detectLocalAi() async {
    setState(() {
      _detecting = true;
      _error = null;
    });
    try {
      final det = await MarkForgeBridge.instance.detectLocalAi();
      if (!mounted) return;
      final settings = context.read<SettingsService>();
      if (settings.localAi.visionModel == null && det.recommendedVisionModel != null) {
        settings.localAi.visionModel = det.recommendedVisionModel;
      }
      if (settings.localAi.textModel == null && det.recommendedTextModel != null) {
        settings.localAi.textModel = det.recommendedTextModel;
      }
      if (det.recommendedEndpoint != null && settings.localAi.endpoint.isEmpty) {
        settings.localAi.endpoint = det.recommendedEndpoint!;
      }
      await settings.save();
      setState(() => _detection = det);
    } catch (e) {
      if (mounted) setState(() => _error = e.toString());
    } finally {
      if (mounted) setState(() => _detecting = false);
    }
  }

  Future<void> _downloadPack(String id) async {
    setState(() {
      _downloadingIds.add(id);
      _error = null;
    });
    try {
      await MarkForgeBridge.instance.downloadOcrPack(id);
      await _refreshPacks();
    } catch (e) {
      if (mounted) setState(() => _error = e.toString());
    } finally {
      if (mounted) setState(() => _downloadingIds.remove(id));
    }
  }

  Future<void> _deletePack(String id) async {
    await MarkForgeBridge.instance.deleteOcrPack(id);
    await _refreshPacks();
  }

  @override
  Widget build(BuildContext context) {
    final settings = context.watch<SettingsService>();
    final s = AppStrings(settings.isArabic);

    final allModels = <String>{};
    final visionModels = <String>{};
    if (_detection != null) {
      for (final p in _detection!.providers) {
        allModels.addAll(p.models);
        visionModels.addAll(p.visionModels);
      }
    }

    return ListView(
      padding: const EdgeInsets.all(16),
      children: [
        Card(
          color: Theme.of(context).colorScheme.primaryContainer,
          child: ListTile(
            leading: const Icon(Icons.verified_user_outlined),
            title: Text(s.localOnlyBadge),
            subtitle: Text(
              s.t(
                'لا يتصل التطبيق إلا بالخوادم المحلية (127.0.0.1 / localhost) ويرفض أي خادم خارجي.',
                'Network calls for AI are strictly limited to localhost / 127.0.0.1.',
              ),
            ),
          ),
        ),
        if (_error != null) ...[
          const SizedBox(height: 10),
          Card(
            color: Theme.of(context).colorScheme.errorContainer,
            child: Padding(padding: const EdgeInsets.all(12), child: Text(_error!)),
          ),
        ],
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
                      child: Text(s.detectedProviders,
                          style: Theme.of(context).textTheme.titleMedium),
                    ),
                    FilledButton.tonalIcon(
                      onPressed: _detecting ? null : _detectLocalAi,
                      icon: _detecting
                          ? const SizedBox(
                              width: 16,
                              height: 16,
                              child: CircularProgressIndicator(strokeWidth: 2),
                            )
                          : const Icon(Icons.refresh),
                      label: Text(s.detectServers),
                    ),
                  ],
                ),
                const SizedBox(height: 10),
                if (_detection != null)
                  ..._detection!.providers.map(
                    (prov) => ListTile(
                      dense: true,
                      leading: Icon(
                        prov.available ? Icons.check_circle : Icons.radio_button_unchecked,
                        color: prov.available ? Colors.green : Colors.grey,
                      ),
                      title: Text('${prov.name} (${prov.endpoint})'),
                      subtitle: Text(
                        prov.available
                            ? prov.models.isEmpty
                                ? s.t('متاح بدون نماذج محملة', 'Online (no models pulled)')
                                : prov.models.join(', ')
                            : s.t('غير شغّال', 'Not detected'),
                      ),
                    ),
                  ),
                const Divider(height: 22),
                if (allModels.isNotEmpty) ...[
                  DropdownButtonFormField<String>(
                    initialValue: allModels.contains(settings.localAi.visionModel)
                        ? settings.localAi.visionModel
                        : (visionModels.isNotEmpty ? visionModels.first : allModels.first),
                    decoration: InputDecoration(
                      labelText: s.visionModel,
                      border: const OutlineInputBorder(),
                    ),
                    items: allModels
                        .map((m) => DropdownMenuItem(value: m, child: Text(m)))
                        .toList(),
                    onChanged: (v) {
                      settings.localAi.visionModel = v;
                      settings.save();
                      setState(() {});
                    },
                  ),
                  const SizedBox(height: 12),
                  DropdownButtonFormField<String>(
                    initialValue: allModels.contains(settings.localAi.textModel)
                        ? settings.localAi.textModel
                        : allModels.first,
                    decoration: InputDecoration(
                      labelText: s.textModel,
                      border: const OutlineInputBorder(),
                    ),
                    items: allModels
                        .map((m) => DropdownMenuItem(value: m, child: Text(m)))
                        .toList(),
                    onChanged: (v) {
                      settings.localAi.textModel = v;
                      settings.save();
                      setState(() {});
                    },
                  ),
                  const SizedBox(height: 8),
                  SwitchListTile(
                    contentPadding: EdgeInsets.zero,
                    title: Text(
                      s.t(
                        'تنقيح مخرجات OCR تلقائياً بالنموذج اللغوي المحلي',
                        'Refine raw OCR output with local text LLM',
                      ),
                    ),
                    value: settings.localAi.refineOcrMarkdown,
                    onChanged: (v) {
                      settings.localAi.refineOcrMarkdown = v;
                      settings.save();
                      setState(() {});
                    },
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
                Text(s.ocrPacksTitle, style: Theme.of(context).textTheme.titleMedium),
                const SizedBox(height: 8),
                ..._packs.map((pack) {
                  final busy = _downloadingIds.contains(pack.id);
                  return ListTile(
                    leading: Icon(
                      pack.installed ? Icons.download_done : Icons.translate,
                      color: pack.installed ? Colors.green : null,
                    ),
                    title: Text(settings.isArabic ? pack.nameAr : pack.nameEn),
                    subtitle: Text(
                      '${pack.filename} • ${pack.approxSizeMb.toStringAsFixed(1)} MB',
                    ),
                    trailing: busy
                        ? const SizedBox(
                            width: 24,
                            height: 24,
                            child: CircularProgressIndicator(strokeWidth: 2),
                          )
                        : pack.installed
                            ? OutlinedButton.icon(
                                onPressed: () => _deletePack(pack.id),
                                icon: const Icon(Icons.delete_outline, size: 18),
                                label: Text(s.delete),
                              )
                            : FilledButton.tonalIcon(
                                onPressed: () => _downloadPack(pack.id),
                                icon: const Icon(Icons.download, size: 18),
                                label: Text(s.download),
                              ),
                  );
                }),
              ],
            ),
          ),
        ),
      ],
    );
  }
}
