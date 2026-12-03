import 'dart:async';
import 'dart:convert';
import 'dart:ffi';
import 'dart:io';
import 'dart:isolate';
import 'dart:math';

import 'package:ffi/ffi.dart';
import 'package:flutter/services.dart';
import 'package:path/path.dart' as p;
import 'package:path_provider/path_provider.dart';

import '../models/models.dart';

typedef _NoArgC = Pointer<Utf8> Function();
typedef _OneArgC = Pointer<Utf8> Function(Pointer<Utf8>);
typedef _FreeC = Void Function(Pointer<Utf8>);
typedef _FreeDart = void Function(Pointer<Utf8>);

class MarkForgeBridge {
  MarkForgeBridge._();
  static final MarkForgeBridge instance = MarkForgeBridge._();

  static const MethodChannel _nativeChannel =
      MethodChannel('com.aliazizdbab.markforge/native');

  bool _initialized = false;
  bool _libraryAvailable = false;
  HttpServer? _androidNativeBridge;
  String? _bridgeUrl;
  String? _bridgeSecret;
  String _dataDir = '';
  String _modelsDir = '';

  bool get isLibraryAvailable => _libraryAvailable;
  String get modelsDir => _modelsDir;
  String get dataDir => _dataDir;

  static DynamicLibrary _openLibrary() {
    if (Platform.isAndroid) {
      return DynamicLibrary.open('libmarkforge_ffi.so');
    }
    if (Platform.isWindows) {
      final exeDir = File(Platform.resolvedExecutable).parent.path;
      final candidates = [
        p.join(exeDir, 'markforge_ffi.dll'),
        p.join(Directory.current.path, 'windows', 'bundle_bins', 'markforge_ffi.dll'),
        p.join(Directory.current.path, '..', 'rust', 'target', 'release', 'markforge_ffi.dll'),
      ];
      for (final c in candidates) {
        if (File(c).existsSync()) {
          return DynamicLibrary.open(c);
        }
      }
      return DynamicLibrary.open('markforge_ffi.dll');
    }
    return DynamicLibrary.process();
  }

  static dynamic _invokeSync0(String symbol) {
    final lib = _openLibrary();
    final fn = lib.lookupFunction<_NoArgC, _NoArgC>(symbol);
    final freeFn = lib.lookupFunction<_FreeC, _FreeDart>('markforge_free_string');
    final ptr = fn();
    try {
      final raw = ptr.toDartString();
      return _unwrapResponse(raw);
    } finally {
      freeFn(ptr);
    }
  }

  static dynamic _invokeSync1(String symbol, String arg) {
    final lib = _openLibrary();
    final fn = lib.lookupFunction<_OneArgC, _OneArgC>(symbol);
    final freeFn = lib.lookupFunction<_FreeC, _FreeDart>('markforge_free_string');
    final argPtr = arg.toNativeUtf8();
    final ptr = fn(argPtr);
    malloc.free(argPtr);
    try {
      final raw = ptr.toDartString();
      return _unwrapResponse(raw);
    } finally {
      freeFn(ptr);
    }
  }

  static dynamic _unwrapResponse(String raw) {
    final decoded = jsonDecode(raw) as Map<String, dynamic>;
    if (decoded['ok'] == true) {
      return decoded['data'];
    }
    throw Exception(decoded['error']?.toString() ?? 'Unknown MarkForge FFI error');
  }

  Future<void> ensureInitialized() async {
    if (_initialized) return;
    _initialized = true;

    if (Platform.environment['FLUTTER_TEST'] == 'true') {
      _dataDir = Directory.systemTemp.path;
      _modelsDir = p.join(_dataDir, 'markforge_tessdata');
      _libraryAvailable = false;
      return;
    }

    try {
      final supportDir = await getApplicationSupportDirectory();
      _dataDir = supportDir.path;
      _modelsDir = p.join(_dataDir, 'models', 'tessdata');
      await Directory(_modelsDir).create(recursive: true);
    } catch (_) {
      _dataDir = Directory.systemTemp.path;
      _modelsDir = p.join(_dataDir, 'markforge_tessdata');
    }

    if (Platform.isAndroid) {
      await _startAndroidNativeBridge();
    }

    try {
      final cfg = {
        'data_dir': _dataDir,
        'models_dir': _modelsDir,
        'native_bridge_url': _bridgeUrl,
        'native_bridge_secret': _bridgeSecret,
      };
      _invokeSync1('markforge_init', jsonEncode(cfg));
      _libraryAvailable = true;
    } catch (_) {
      _libraryAvailable = false;
    }
  }

  Future<void> _startAndroidNativeBridge() async {
    if (_androidNativeBridge != null) return;
    final rng = Random.secure();
    _bridgeSecret =
        List.generate(24, (_) => rng.nextInt(36).toRadixString(36)).join();
    final server = await HttpServer.bind(InternetAddress.loopbackIPv4, 0);
    _androidNativeBridge = server;
    _bridgeUrl = 'http://127.0.0.1:${server.port}';

    server.listen((HttpRequest req) async {
      try {
        if (req.headers.value('X-MarkForge-Bridge') != _bridgeSecret) {
          req.response.statusCode = HttpStatus.unauthorized;
          await req.response.close();
          return;
        }
        final body = await utf8.decoder.bind(req).join();
        final payload = jsonDecode(body) as Map<String, dynamic>;

        if (req.uri.path == '/ocr') {
          final text = await _nativeChannel.invokeMethod<String>('runOcr', payload);
          req.response.headers.contentType = ContentType.json;
          req.response.write(jsonEncode({'text': text ?? ''}));
        } else if (req.uri.path == '/render-pdf') {
          final pages =
              await _nativeChannel.invokeMethod<List<dynamic>>('renderPdfPages', payload);
          req.response.headers.contentType = ContentType.json;
          req.response.write(jsonEncode({'pages': pages ?? []}));
        } else {
          req.response.statusCode = HttpStatus.notFound;
        }
      } catch (e) {
        req.response.statusCode = HttpStatus.internalServerError;
        req.response.write(jsonEncode({'error': e.toString()}));
      } finally {
        await req.response.close();
      }
    });
  }

  Future<String> version() async {
    await ensureInitialized();
    if (!_libraryAvailable) return '1.0.0';
    return _invokeSync0('markforge_version').toString();
  }

  Future<Map<String, dynamic>> convertFile({
    required String inputPath,
    required ConversionOptionsModel options,
    String? rootInputDir,
  }) async {
    await ensureInitialized();
    final payload = jsonEncode({
      'input_path': inputPath,
      'root_input_dir': rootInputDir,
      'options': options.toJson(),
    });
    final data = await Isolate.run(() => _invokeSync1('markforge_convert_file', payload));
    return Map<String, dynamic>.from(data as Map);
  }

  Future<JobStateModel> startBatchJob({
    List<String> files = const [],
    String? folder,
    bool recursive = true,
    required ConversionOptionsModel options,
  }) async {
    await ensureInitialized();
    final payload = jsonEncode({
      'files': files,
      'folder': folder,
      'recursive': recursive,
      'options': options.toJson(),
    });
    final data = _invokeSync1('markforge_start_batch_job', payload);
    return JobStateModel.fromJson(Map<String, dynamic>.from(data as Map));
  }

  Future<JobStateModel> getJobStatus(String jobId) async {
    await ensureInitialized();
    final data = _invokeSync1('markforge_get_job_status', jobId);
    return JobStateModel.fromJson(Map<String, dynamic>.from(data as Map));
  }

  Future<bool> controlJob(String jobId, String action) async {
    await ensureInitialized();
    final payload = jsonEncode({'job_id': jobId, 'action': action});
    final data = _invokeSync1('markforge_control_job', payload) as Map<String, dynamic>;
    return data['controlled'] == true;
  }

  Future<LocalAiDetectionModel> detectLocalAi() async {
    await ensureInitialized();
    if (!_libraryAvailable) {
      return LocalAiDetectionModel(providers: []);
    }
    final data = await Isolate.run(() => _invokeSync0('markforge_detect_local_ai'));
    return LocalAiDetectionModel.fromJson(Map<String, dynamic>.from(data as Map));
  }

  Future<List<OcrPackModel>> listOcrPacks() async {
    await ensureInitialized();
    if (!_libraryAvailable) return [];
    final dir = _modelsDir;
    final data = await Isolate.run(() => _invokeSync1('markforge_list_ocr_packs', dir));
    return (data as List)
        .map((e) => OcrPackModel.fromJson(Map<String, dynamic>.from(e as Map)))
        .toList();
  }

  Future<OcrPackModel> downloadOcrPack(String packId) async {
    await ensureInitialized();
    final payload = jsonEncode({'pack_id': packId, 'models_dir': _modelsDir});
    final data = await Isolate.run(() => _invokeSync1('markforge_download_ocr_pack', payload));
    return OcrPackModel.fromJson(Map<String, dynamic>.from(data as Map));
  }

  Future<void> deleteOcrPack(String packId) async {
    await ensureInitialized();
    final payload = jsonEncode({'pack_id': packId, 'models_dir': _modelsDir});
    await Isolate.run(() => _invokeSync1('markforge_delete_ocr_pack', payload));
  }

  Future<McpStatusModel> startMcpServer(Map<String, dynamic> mcpConfig) async {
    await ensureInitialized();
    final payload = jsonEncode(mcpConfig);
    final data = await Isolate.run(() => _invokeSync1('markforge_start_mcp_server', payload));
    return McpStatusModel.fromJson(Map<String, dynamic>.from(data as Map));
  }

  Future<void> updateMcpConfig(Map<String, dynamic> mcpConfig) async {
    await ensureInitialized();
    if (!_libraryAvailable) return;
    _invokeSync1('markforge_update_mcp_config', jsonEncode(mcpConfig));
  }

  Future<McpStatusModel> stopMcpServer() async {
    await ensureInitialized();
    if (!_libraryAvailable) {
      return McpStatusModel(
        running: false,
        host: '127.0.0.1',
        port: 3847,
        endpointMcp: '',
        endpointSse: '',
        authEnabled: false,
        activeRequests: 0,
        totalRequests: 0,
      );
    }
    final data = _invokeSync0('markforge_stop_mcp_server');
    return McpStatusModel.fromJson(Map<String, dynamic>.from(data as Map));
  }

  Future<McpStatusModel> getMcpStatus() async {
    await ensureInitialized();
    if (!_libraryAvailable) {
      return McpStatusModel(
        running: false,
        host: '127.0.0.1',
        port: 3847,
        endpointMcp: '',
        endpointSse: '',
        authEnabled: false,
        activeRequests: 0,
        totalRequests: 0,
      );
    }
    final data = _invokeSync0('markforge_get_mcp_status');
    return McpStatusModel.fromJson(Map<String, dynamic>.from(data as Map));
  }

  Future<List<McpLogEntryModel>> getMcpLogs() async {
    await ensureInitialized();
    if (!_libraryAvailable) return [];
    final data = _invokeSync0('markforge_get_mcp_logs');
    return (data as List)
        .map((e) => McpLogEntryModel.fromJson(Map<String, dynamic>.from(e as Map)))
        .toList();
  }

  Future<void> requestAndroidManageStorage() async {
    if (!Platform.isAndroid) return;
    await _nativeChannel.invokeMethod('requestManageStorage');
  }

  Future<void> installAndroidApk(String apkPath) async {
    if (!Platform.isAndroid) return;
    await _nativeChannel.invokeMethod('installApk', {'path': apkPath});
  }

  String resolveMcpCliPath() {
    if (Platform.isWindows) {
      final exeDir = File(Platform.resolvedExecutable).parent.path;
      final candidate = p.join(exeDir, 'markforge-mcp.exe');
      if (File(candidate).existsSync()) return candidate;
      return 'markforge-mcp.exe';
    }
    return 'markforge-mcp';
  }
}
