import 'dart:convert';
import 'dart:math';

import 'package:flutter/material.dart';
import 'package:shared_preferences/shared_preferences.dart';

import '../ffi/markforge_bridge.dart';
import '../models/models.dart';

class SettingsService extends ChangeNotifier {
  bool isArabic = true;
  ThemeMode themeMode = ThemeMode.dark;
  bool minimizeToTray = true;

  // Conversion defaults
  OutputMode outputMode = OutputMode.mirrored;
  String? outputDir;
  String mergedFilename = 'knowledge_base.md';
  bool useOcr = true;
  bool useLocalAi = false;
  bool includeFrontmatter = true;
  bool skipUnchanged = true;
  bool extractImages = true;
  bool includeSubfolders = true;

  // Local AI
  LocalAiConfigModel localAi = LocalAiConfigModel();

  // MCP
  int mcpPort = 3847;
  bool mcpExposeLan = false;
  String mcpBearerToken = '';
  List<String> mcpAllowedDirs = [];

  // Watch folders
  List<WatchRuleModel> watchRules = [];

  Future<void> load() async {
    final prefs = await SharedPreferences.getInstance();
    isArabic = prefs.getBool('is_arabic') ?? true;
    final themeStr = prefs.getString('theme_mode') ?? 'dark';
    themeMode = switch (themeStr) {
      'light' => ThemeMode.light,
      'system' => ThemeMode.system,
      _ => ThemeMode.dark,
    };
    minimizeToTray = prefs.getBool('minimize_to_tray') ?? true;

    outputMode = OutputMode.fromWire(prefs.getString('output_mode') ?? 'mirrored');
    outputDir = prefs.getString('output_dir');
    mergedFilename = prefs.getString('merged_filename') ?? 'knowledge_base.md';
    useOcr = prefs.getBool('use_ocr') ?? true;
    useLocalAi = prefs.getBool('use_local_ai') ?? false;
    includeFrontmatter = prefs.getBool('include_frontmatter') ?? true;
    skipUnchanged = prefs.getBool('skip_unchanged') ?? true;
    extractImages = prefs.getBool('extract_images') ?? true;
    includeSubfolders = prefs.getBool('include_subfolders') ?? true;

    final aiJson = prefs.getString('local_ai_json');
    if (aiJson != null && aiJson.isNotEmpty) {
      localAi = LocalAiConfigModel.fromJson(
        Map<String, dynamic>.from(jsonDecode(aiJson) as Map),
      );
    }
    localAi.enabled = useLocalAi;

    mcpPort = prefs.getInt('mcp_port') ?? 3847;
    mcpExposeLan = prefs.getBool('mcp_expose_lan') ?? false;
    mcpBearerToken = prefs.getString('mcp_bearer_token') ?? _generateToken();
    mcpAllowedDirs = prefs.getStringList('mcp_allowed_dirs') ?? [];

    final watchJson = prefs.getString('watch_rules_json');
    if (watchJson != null && watchJson.isNotEmpty) {
      watchRules = (jsonDecode(watchJson) as List)
          .map((e) => WatchRuleModel.fromJson(Map<String, dynamic>.from(e as Map)))
          .toList();
    }

    await save();
    notifyListeners();
  }

  String _generateToken() {
    final rng = Random.secure();
    return List.generate(32, (_) => rng.nextInt(36).toRadixString(36)).join();
  }

  void regenerateMcpToken() {
    mcpBearerToken = _generateToken();
    save();
    notifyListeners();
  }

  Future<void> setLanguage(bool arabic) async {
    isArabic = arabic;
    await save();
    notifyListeners();
  }

  Future<void> setThemeMode(ThemeMode mode) async {
    themeMode = mode;
    await save();
    notifyListeners();
  }

  Future<void> setMinimizeToTray(bool v) async {
    minimizeToTray = v;
    await save();
    notifyListeners();
  }

  ConversionOptionsModel buildConversionOptions({String? overrideOutputDir}) {
    localAi.enabled = useLocalAi;
    return ConversionOptionsModel(
      outputMode: outputMode,
      outputDir: overrideOutputDir ?? outputDir,
      includeFrontmatter: includeFrontmatter,
      extractImages: extractImages,
      skipUnchanged: skipUnchanged,
      mergedFilename: mergedFilename,
      ocr: OcrConfigModel(
        enabled: useOcr,
        languages: ['ara', 'eng'],
        tessdataDir: MarkForgeBridge.instance.modelsDir,
      ),
      localAi: localAi,
    );
  }

  Map<String, dynamic> buildMcpConfig() {
    localAi.enabled = useLocalAi;
    return {
      'host': mcpExposeLan ? '0.0.0.0' : '127.0.0.1',
      'port': mcpPort,
      'require_auth': mcpExposeLan,
      'bearer_token': mcpBearerToken,
      'allowed_directories': mcpAllowedDirs,
      'default_output_dir': outputDir,
      'ocr': {
        'enabled': useOcr,
        'languages': ['ara', 'eng'],
        'tessdata_dir': MarkForgeBridge.instance.modelsDir,
        'dpi': 200,
      },
      'local_ai': localAi.toJson(),
    };
  }

  Future<void> save() async {
    final prefs = await SharedPreferences.getInstance();
    await prefs.setBool('is_arabic', isArabic);
    await prefs.setString(
      'theme_mode',
      switch (themeMode) {
        ThemeMode.light => 'light',
        ThemeMode.system => 'system',
        ThemeMode.dark => 'dark',
      },
    );
    await prefs.setBool('minimize_to_tray', minimizeToTray);
    await prefs.setString('output_mode', outputMode.wire);
    if (outputDir != null) {
      await prefs.setString('output_dir', outputDir!);
    }
    await prefs.setString('merged_filename', mergedFilename);
    await prefs.setBool('use_ocr', useOcr);
    await prefs.setBool('use_local_ai', useLocalAi);
    await prefs.setBool('include_frontmatter', includeFrontmatter);
    await prefs.setBool('skip_unchanged', skipUnchanged);
    await prefs.setBool('extract_images', extractImages);
    await prefs.setBool('include_subfolders', includeSubfolders);
    await prefs.setString('local_ai_json', jsonEncode(localAi.toJson()));
    await prefs.setInt('mcp_port', mcpPort);
    await prefs.setBool('mcp_expose_lan', mcpExposeLan);
    await prefs.setString('mcp_bearer_token', mcpBearerToken);
    await prefs.setStringList('mcp_allowed_dirs', mcpAllowedDirs);
    await prefs.setString(
      'watch_rules_json',
      jsonEncode(watchRules.map((e) => e.toJson()).toList()),
    );

    await MarkForgeBridge.instance.updateMcpConfig(buildMcpConfig());
  }
}
