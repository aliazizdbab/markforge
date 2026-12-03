enum OutputMode {
  mirrored('mirrored'),
  sideBySide('side_by_side'),
  mergedKnowledgeBase('merged_knowledge_base');

  final String wire;
  const OutputMode(this.wire);

  static OutputMode fromWire(String s) {
    return OutputMode.values.firstWhere(
      (e) => e.wire == s,
      orElse: () => OutputMode.mirrored,
    );
  }
}

class LocalAiConfigModel {
  bool enabled;
  String provider; // auto | ollama | open_ai_compat
  String endpoint;
  String? visionModel;
  String? textModel;
  bool useVisionForImages;
  bool useVisionForScannedPdf;
  bool refineOcrMarkdown;

  LocalAiConfigModel({
    this.enabled = false,
    this.provider = 'auto',
    this.endpoint = 'http://127.0.0.1:11434',
    this.visionModel,
    this.textModel,
    this.useVisionForImages = true,
    this.useVisionForScannedPdf = true,
    this.refineOcrMarkdown = false,
  });

  Map<String, dynamic> toJson() => {
        'enabled': enabled,
        'provider': provider,
        'endpoint': endpoint,
        'vision_model': visionModel,
        'text_model': textModel,
        'use_vision_for_images': useVisionForImages,
        'use_vision_for_scanned_pdf': useVisionForScannedPdf,
        'refine_ocr_markdown': refineOcrMarkdown,
      };

  factory LocalAiConfigModel.fromJson(Map<String, dynamic> j) => LocalAiConfigModel(
        enabled: j['enabled'] == true,
        provider: (j['provider'] as String?) ?? 'auto',
        endpoint: (j['endpoint'] as String?) ?? 'http://127.0.0.1:11434',
        visionModel: j['vision_model'] as String?,
        textModel: j['text_model'] as String?,
        useVisionForImages: j['use_vision_for_images'] != false,
        useVisionForScannedPdf: j['use_vision_for_scanned_pdf'] != false,
        refineOcrMarkdown: j['refine_ocr_markdown'] == true,
      );
}

class OcrConfigModel {
  bool enabled;
  List<String> languages;
  String? tessdataDir;
  int dpi;

  OcrConfigModel({
    this.enabled = true,
    this.languages = const ['ara', 'eng'],
    this.tessdataDir,
    this.dpi = 200,
  });

  Map<String, dynamic> toJson() => {
        'enabled': enabled,
        'languages': languages,
        'tessdata_dir': tessdataDir,
        'dpi': dpi,
      };
}

class ConversionOptionsModel {
  OutputMode outputMode;
  String? outputDir;
  bool includeFrontmatter;
  bool extractImages;
  bool skipUnchanged;
  bool forceOverwrite;
  String mergedFilename;
  OcrConfigModel ocr;
  LocalAiConfigModel localAi;

  ConversionOptionsModel({
    this.outputMode = OutputMode.mirrored,
    this.outputDir,
    this.includeFrontmatter = true,
    this.extractImages = true,
    this.skipUnchanged = true,
    this.forceOverwrite = false,
    this.mergedFilename = 'knowledge_base.md',
    OcrConfigModel? ocr,
    LocalAiConfigModel? localAi,
  })  : ocr = ocr ?? OcrConfigModel(),
        localAi = localAi ?? LocalAiConfigModel();

  Map<String, dynamic> toJson() => {
        'output_mode': outputMode.wire,
        'output_dir': outputDir,
        'include_frontmatter': includeFrontmatter,
        'extract_images': extractImages,
        'skip_unchanged': skipUnchanged,
        'force_overwrite': forceOverwrite,
        'merged_filename': mergedFilename,
        'ocr': ocr.toJson(),
        'local_ai': localAi.toJson(),
      };
}

class FileTaskStatusModel {
  final String sourcePath;
  final String? outputPath;
  final String state; // pending | processing | done | skipped | failed | cancelled
  final bool usedOcr;
  final bool usedLocalAi;
  final String? error;
  final int durationMs;

  FileTaskStatusModel({
    required this.sourcePath,
    this.outputPath,
    required this.state,
    this.usedOcr = false,
    this.usedLocalAi = false,
    this.error,
    this.durationMs = 0,
  });

  factory FileTaskStatusModel.fromJson(Map<String, dynamic> j) => FileTaskStatusModel(
        sourcePath: (j['source_path'] as String?) ?? '',
        outputPath: j['output_path'] as String?,
        state: (j['state'] as String?) ?? 'pending',
        usedOcr: j['used_ocr'] == true,
        usedLocalAi: j['used_local_ai'] == true,
        error: j['error'] as String?,
        durationMs: (j['duration_ms'] as num?)?.toInt() ?? 0,
      );
}

class JobStateModel {
  final String jobId;
  final String status;
  final int totalFiles;
  final int completedFiles;
  final int skippedFiles;
  final int failedFiles;
  final String? currentFile;
  final String? mergedOutputPath;
  final List<FileTaskStatusModel> items;
  final String? error;

  JobStateModel({
    required this.jobId,
    required this.status,
    required this.totalFiles,
    required this.completedFiles,
    required this.skippedFiles,
    required this.failedFiles,
    this.currentFile,
    this.mergedOutputPath,
    required this.items,
    this.error,
  });

  factory JobStateModel.fromJson(Map<String, dynamic> j) => JobStateModel(
        jobId: (j['job_id'] as String?) ?? '',
        status: (j['status'] as String?) ?? 'queued',
        totalFiles: (j['total_files'] as num?)?.toInt() ?? 0,
        completedFiles: (j['completed_files'] as num?)?.toInt() ?? 0,
        skippedFiles: (j['skipped_files'] as num?)?.toInt() ?? 0,
        failedFiles: (j['failed_files'] as num?)?.toInt() ?? 0,
        currentFile: j['current_file'] as String?,
        mergedOutputPath: j['merged_output_path'] as String?,
        items: ((j['items'] as List?) ?? [])
            .map((e) => FileTaskStatusModel.fromJson(Map<String, dynamic>.from(e as Map)))
            .toList(),
        error: j['error'] as String?,
      );

  bool get isTerminal =>
      status == 'completed' || status == 'cancelled' || status == 'failed';
}

class LocalProviderInfoModel {
  final String name;
  final String kind;
  final String endpoint;
  final bool available;
  final List<String> models;
  final List<String> visionModels;

  LocalProviderInfoModel({
    required this.name,
    required this.kind,
    required this.endpoint,
    required this.available,
    required this.models,
    required this.visionModels,
  });

  factory LocalProviderInfoModel.fromJson(Map<String, dynamic> j) => LocalProviderInfoModel(
        name: (j['name'] as String?) ?? '',
        kind: (j['kind'] as String?) ?? 'auto',
        endpoint: (j['endpoint'] as String?) ?? '',
        available: j['available'] == true,
        models: ((j['models'] as List?) ?? []).map((e) => e.toString()).toList(),
        visionModels:
            ((j['vision_models'] as List?) ?? []).map((e) => e.toString()).toList(),
      );
}

class LocalAiDetectionModel {
  final List<LocalProviderInfoModel> providers;
  final String? recommendedProvider;
  final String? recommendedEndpoint;
  final String? recommendedVisionModel;
  final String? recommendedTextModel;

  LocalAiDetectionModel({
    required this.providers,
    this.recommendedProvider,
    this.recommendedEndpoint,
    this.recommendedVisionModel,
    this.recommendedTextModel,
  });

  factory LocalAiDetectionModel.fromJson(Map<String, dynamic> j) => LocalAiDetectionModel(
        providers: ((j['providers'] as List?) ?? [])
            .map((e) => LocalProviderInfoModel.fromJson(Map<String, dynamic>.from(e as Map)))
            .toList(),
        recommendedProvider: j['recommended_provider'] as String?,
        recommendedEndpoint: j['recommended_endpoint'] as String?,
        recommendedVisionModel: j['recommended_vision_model'] as String?,
        recommendedTextModel: j['recommended_text_model'] as String?,
      );
}

class OcrPackModel {
  final String id;
  final String nameEn;
  final String nameAr;
  final String filename;
  final double approxSizeMb;
  final bool installed;
  final int installedBytes;
  final String localPath;

  OcrPackModel({
    required this.id,
    required this.nameEn,
    required this.nameAr,
    required this.filename,
    required this.approxSizeMb,
    required this.installed,
    required this.installedBytes,
    required this.localPath,
  });

  factory OcrPackModel.fromJson(Map<String, dynamic> j) => OcrPackModel(
        id: (j['id'] as String?) ?? '',
        nameEn: (j['name_en'] as String?) ?? '',
        nameAr: (j['name_ar'] as String?) ?? '',
        filename: (j['filename'] as String?) ?? '',
        approxSizeMb: (j['approx_size_mb'] as num?)?.toDouble() ?? 0.0,
        installed: j['installed'] == true,
        installedBytes: (j['installed_bytes'] as num?)?.toInt() ?? 0,
        localPath: (j['local_path'] as String?) ?? '',
      );
}

class McpStatusModel {
  final bool running;
  final String host;
  final int port;
  final String endpointMcp;
  final String endpointSse;
  final bool authEnabled;
  final int activeRequests;
  final int totalRequests;

  McpStatusModel({
    required this.running,
    required this.host,
    required this.port,
    required this.endpointMcp,
    required this.endpointSse,
    required this.authEnabled,
    required this.activeRequests,
    required this.totalRequests,
  });

  factory McpStatusModel.fromJson(Map<String, dynamic> j) => McpStatusModel(
        running: j['running'] == true,
        host: (j['host'] as String?) ?? '127.0.0.1',
        port: (j['port'] as num?)?.toInt() ?? 3847,
        endpointMcp: (j['endpoint_mcp'] as String?) ?? '',
        endpointSse: (j['endpoint_sse'] as String?) ?? '',
        authEnabled: j['auth_enabled'] == true,
        activeRequests: (j['active_requests'] as num?)?.toInt() ?? 0,
        totalRequests: (j['total_requests'] as num?)?.toInt() ?? 0,
      );
}

class McpLogEntryModel {
  final String timestamp;
  final String transport;
  final String method;
  final String? toolName;
  final String status;
  final String detail;
  final int durationMs;

  McpLogEntryModel({
    required this.timestamp,
    required this.transport,
    required this.method,
    this.toolName,
    required this.status,
    required this.detail,
    required this.durationMs,
  });

  factory McpLogEntryModel.fromJson(Map<String, dynamic> j) => McpLogEntryModel(
        timestamp: (j['timestamp'] as String?) ?? '',
        transport: (j['transport'] as String?) ?? '',
        method: (j['method'] as String?) ?? '',
        toolName: j['tool_name'] as String?,
        status: (j['status'] as String?) ?? 'ok',
        detail: (j['detail'] as String?) ?? '',
        durationMs: (j['duration_ms'] as num?)?.toInt() ?? 0,
      );
}

class WatchRuleModel {
  final String folderPath;
  final String outputDir;
  final bool recursive;
  bool active;

  WatchRuleModel({
    required this.folderPath,
    required this.outputDir,
    this.recursive = true,
    this.active = true,
  });

  Map<String, dynamic> toJson() => {
        'folder_path': folderPath,
        'output_dir': outputDir,
        'recursive': recursive,
        'active': active,
      };

  factory WatchRuleModel.fromJson(Map<String, dynamic> j) => WatchRuleModel(
        folderPath: (j['folder_path'] as String?) ?? '',
        outputDir: (j['output_dir'] as String?) ?? '',
        recursive: j['recursive'] != false,
        active: j['active'] != false,
      );
}
