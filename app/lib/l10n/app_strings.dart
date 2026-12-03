class AppStrings {
  final bool isArabic;
  const AppStrings(this.isArabic);

  String t(String ar, String en) => isArabic ? ar : en;

  String get appName => 'MarkForge';
  String get subtitle => t(
        'محوّل المستندات المحلي إلى Markdown مع خادم MCP',
        'Local Document-to-Markdown Converter & MCP Server',
      );

  // Navigation
  String get navConvert => t('التحويل', 'Convert');
  String get navWatch => t('المراقبة', 'Watch');
  String get navMcp => t('خادم MCP', 'MCP');
  String get navAi => t('الذكاء و OCR', 'Local AI');
  String get navSettings => t('الإعدادات', 'Settings');

  // Privacy badge
  String get localOnlyBadge => t(
        'محلي 100% — لا يغادر جهازك أي ملف',
        '100% Local — Zero Cloud Uploads',
      );

  // Convert screen
  String get dropHint => t(
        'اسحب الملفات أو المجلدات وأفلتها هنا، أو اختر من الأزرار بالأسفل',
        'Drag & drop files or folders here, or use the buttons below',
      );
  String get pickFiles => t('اختيار ملفات', 'Pick Files');
  String get pickFolder => t('فحص مجلد', 'Scan Folder');
  String get pickOutputDir => t('مجلد الإخراج', 'Output Folder');
  String get includeSubfolders => t('تضمين المجلدات الفرعية', 'Include subfolders');
  String get startConversion => t('بدء التحويل', 'Start Conversion');
  String get pause => t('إيقاف مؤقت', 'Pause');
  String get resume => t('استئناف', 'Resume');
  String get cancel => t('إلغاء', 'Cancel');
  String get clearQueue => t('مسح القائمة', 'Clear');

  String get outputMode => t('وضع الإخراج', 'Output Mode');
  String get modeMirrored => t('عكس هيكل المجلدات', 'Mirrored Tree');
  String get modeSideBySide => t('بجوار الملف الأصلي', 'Side-by-Side');
  String get modeMerged => t('دمج في ملف معرفة واحد', 'Merged Knowledge Base');
  String get mergedFilename => t('اسم الملف المدمج', 'Merged Filename');

  String get optOcr => t('تفعيل OCR المحلي (للصور وPDF المصور)', 'Offline OCR (Images & Scanned PDF)');
  String get optLocalAi => t('تحسين بنماذج الرؤية/اللغة المحلية', 'Enhance with Local AI (Ollama/LM Studio)');
  String get optFrontmatter => t('إضافة ترويسة YAML Frontmatter', 'Include YAML Frontmatter');
  String get optSkipUnchanged => t('تخطي الملفات غير المتغيرة (SHA-256)', 'Skip Unchanged Files (SHA-256)');
  String get optExtractImages => t('استخراج الصور المدمجة لمجلد assets', 'Extract Embedded Images to assets/');

  String get queueTitle => t('طابور المعالجة', 'Processing Queue');
  String get previewTitle => t('معاينة Markdown', 'Markdown Preview');
  String get renderedView => t('معاينة منسقة', 'Rendered');
  String get rawView => t('نص خام', 'Raw');
  String get copyMarkdown => t('نسخ Markdown', 'Copy Markdown');
  String get copied => t('تم النسخ', 'Copied');
  String get noPreviewYet => t(
        'اختر ملفاً مكتملاً من الطابور لمعاينة مخرجات Markdown هنا.',
        'Select a completed item from the queue to preview its Markdown output.',
      );

  // Watch screen
  String get watchTitle => t('مراقبة المجلدات التلقائية', 'Watch Folders');
  String get watchDesc => t(
        'راقب مجلدات محددة ليتم تحويل أي مستند جديد أو معدّل تلقائياً إلى Markdown.',
        'Automatically convert new or modified documents inside watched folders.',
      );
  String get addWatchFolder => t('إضافة مجلد للمراقبة', 'Add Watch Folder');
  String get watchEvents => t('سجل التحويل التلقائي', 'Auto-Conversion Log');
  String get noWatchFolders => t(
        'لا توجد مجلدات مراقَبة حالياً.',
        'No watch folders configured yet.',
      );

  // MCP screen
  String get mcpTitle => t('منفذ MCP لوكلاء الذكاء الاصطناعي', 'MCP Server for AI Agents');
  String get mcpRunning => t('يعمل', 'Running');
  String get mcpStopped => t('متوقف', 'Stopped');
  String get startMcp => t('تشغيل خادم MCP', 'Start MCP Server');
  String get stopMcp => t('إيقاف خادم MCP', 'Stop MCP Server');
  String get portLabel => t('المنفذ (Port)', 'Port');
  String get exposeLan => t(
        'تفعيل الوصول عبر شبكة Wi-Fi المحلية (يتطلب Token)',
        'Expose on Local Wi-Fi LAN (Bearer Token required)',
      );
  String get bearerToken => t('رمز الأمان (Bearer Token)', 'Bearer Token');
  String get regenerate => t('توليد جديد', 'Regenerate');
  String get allowedDirs => t('المجلدات المسموح للوكلاء الوصول إليها', 'Allowed Directories Whitelist');
  String get addAllowedDir => t('إضافة مجلد مسموح', 'Add Allowed Folder');
  String get mcpConfigs => t('إعدادات الربط الجاهزة (نسخ بنقرة واحدة)', 'One-Click Client Configs');
  String get mcpLogs => t('سجل طلبات MCP المباشر', 'Live MCP Request Log');

  // Local AI & OCR screen
  String get aiTitle => t('محرك OCR والذكاء الاصطناعي المحلي', 'Offline OCR & Local AI Engine');
  String get detectServers => t('فحص الخوادم المحلية', 'Detect Local Servers');
  String get detectedProviders => t('الخوادم المكتشفة على الجهاز', 'Detected Local Providers');
  String get visionModel => t('نموذج الرؤية (VLM) للصور وPDF المصور', 'Vision Model (Images & Scanned PDF)');
  String get textModel => t('نموذج تنقيح النصوص', 'Text Refinement Model');
  String get ocrPacksTitle => t('حزم لغات OCR للعمل بدون إنترنت', 'Offline OCR Language Packs');
  String get download => t('تنزيل', 'Download');
  String get installed => t('مثبّت', 'Installed');
  String get delete => t('حذف', 'Delete');

  // Settings & Updates screen
  String get settingsTitle => t('الإعدادات والتحديثات الفورية', 'Settings & Instant Updates');
  String get language => t('لغة الواجهة', 'Interface Language');
  String get theme => t('المظهر', 'Theme');
  String get themeSystem => t('تلقائي', 'System');
  String get themeDark => t('داكن', 'Dark');
  String get themeLight => t('فاتح', 'Light');
  String get minimizeToTray => t('تصغير إلى شريط النظام عند الإغلاق (Windows)', 'Minimize to System Tray on Close (Windows)');
  String get storagePermission => t('منح صلاحية الوصول للملفات (Android)', 'Grant All-Files Storage Permission (Android)');

  String get updatesTitle => t('تحديثات GitHub الفورية', 'Instant GitHub Updates');
  String get currentVersion => t('الإصدار الحالي', 'Current Version');
  String get checkUpdates => t('التحقق من التحديثات', 'Check for Updates');
  String get updateNow => t('تحديث وتثبيت الآن', 'Download & Install Now');
  String get upToDate => t('أنت تستخدم أحدث إصدار', 'You are on the latest version');
  String get updateAvailable => t('يتوفر إصدار جديد', 'New version available');
}
