# MarkForge — محوّل المستندات المحلي إلى Markdown مع خادم MCP

<p align="center">
  <strong>Local-first Document-to-Markdown Converter for Windows &amp; Android</strong><br/>
  Offline Arabic &amp; English OCR • Local AI (Ollama / LM Studio / llama.cpp) • Embedded &amp; stdio MCP Server • Instant GitHub Auto-Updates
</p>

---

## المزايا الرئيسية (Features)

- **تحويل محلي 100% (100% Local & Private)**: جميع عمليات التحويل، OCR، والذكاء الاصطناعي تعمل على جهازك فقط دون إرسال أي ملف إلى السحابة. يرفض التطبيق برمجياً أي عنوان AI خارج `localhost` / `127.0.0.1` / `::1`.
- **الصيغ المدعومة**:
  - **Word**: `.docx` (العناوين، الفقرات، القوائم، الجداول، واستخراج الصور المدمجة لمجلد `assets/`)
  - **Excel & Tabular**: `.xlsx`, `.xls`, `.csv` (تحويل كل ورقة عمل إلى جدول GFM Markdown منسق)
  - **PDF**: `.pdf` (النص الرقمي المباشر + الصفحات المصورة/الممسوحة عبر OCR أو نماذج الرؤية المحلية)
  - **الصور**: `.png`, `.jpg`, `.jpeg`, `.webp`, `.tiff`, `.bmp`
  - **الملاحظات والويب**: `.txt`, `.rtf` (دعم كامل للعربية وترميز Windows-1256 / Unicode `\uN`)، `.html`, `.htm`
- **أوضاع المعالجة والإخراج**:
  - ملف واحد، دفعة ملفات (عشرات الملفات)، فحص مجلد كامل بمجلداته الفرعية، ومراقبة المجلدات تلقائياً (**Watch Folder**).
  - 3 أوضاع إخراج:
    1. **Mirrored**: عكس هيكل المجلدات الفرعية في مجلد الإخراج.
    2. **Side-by-Side**: حفظ ملف `.md` بجوار الملف الأصلي.
    3. **Merged Knowledge Base**: دمج مجلد كامل في ملف `knowledge_base.md` واحد منظّم بفهرس محتويات جاهز لوكلاء الذكاء الاصطناعي.
  - ترويسة **YAML Frontmatter** مع بصمة `sha256` لتخطي الملفات غير المتغيرة تلقائياً عند إعادة الفحص.
- **منفذ MCP مزدوج لوكلاء الذكاء الاصطناعي**:
  - **Streamable HTTP (`/mcp`) + SSE (`/sse`)**: مدمج داخل التطبيق على Windows و Android (على `127.0.0.1:3847` أو عبر Wi-Fi المحلي محمي بـ Bearer Token).
  - **وضع `stdio` CLI (`markforge-mcp.exe`)**: للربط المباشر مع **Claude Desktop** و **Cursor** و **Antigravity**.
- **تحديثات فورية من GitHub**: يتحقق التطبيق من أحدث إصدار عبر `releases/latest/download/latest.json` مع التحقق من بصمة `SHA-256` والتثبيت الفوري بنقرة واحدة على Windows و Android.

---

## أدوات خادم MCP المتاحة (MCP Tools)

| Tool | Description |
| --- | --- |
| `convert_file` | تحويل ملف واحد وإرجاع/حفظ Markdown |
| `convert_batch` | تحويل قائمة ملفات دفعة واحدة أو دمجها |
| `scan_folder` | فحص مجلد ومجلداته الفرعية وتحويل محتوياته |
| `get_job_status` | متابعة حالة مهمة الدفعة والتقدم |
| `list_supported_formats` | عرض جميع الصيغ المدعومة |
| `get_engine_status` | حالة محركات OCR والنماذج المحلية المكتشفة |
| `read_converted_markdown` | قراءة ملف Markdown محوّل بصفحات سطرية |
| `search_converted_docs` | البحث النصي داخل مجلد المخرجات |

### مثال ربط `markforge-mcp` مع Claude Desktop / Cursor (`stdio`)

```json
{
  "mcpServers": {
    "markforge": {
      "command": "C:\\Users\\<USER>\\AppData\\Local\\Programs\\MarkForge\\markforge-mcp.exe",
      "args": [
        "--allow-dir", "C:\\Users\\<USER>\\Documents"
      ]
    }
  }
}
```

### مثال ربط Streamable HTTP (Windows أو Android عبر Wi-Fi)

```json
{
  "mcpServers": {
    "markforge": {
      "url": "http://127.0.0.1:3847/mcp"
    }
  }
}
```

---

## البناء من المصدر (Build from Source)

### 1. Rust Core, FFI & MCP CLI
```bash
cd rust
cargo test --workspace
cargo build --workspace --release
```

### 2. Android FFI + APK
```bash
cd rust
cargo ndk -t arm64-v8a -o ../app/android/app/src/main/jniLibs build -p markforge_ffi --release
cd ../app
flutter pub get
flutter build apk --release --split-per-abi
```

### 3. Windows App
```bash
cd app
flutter pub get
flutter build windows --release
```

---

## الترخيص (License)

MIT License — see [LICENSE](LICENSE).
