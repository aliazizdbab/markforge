package com.aliazizdbab.markforge

import android.content.Intent
import android.graphics.Bitmap
import android.graphics.Color
import android.graphics.pdf.PdfRenderer
import android.net.Uri
import android.os.Build
import android.os.Environment
import android.os.Handler
import android.os.Looper
import android.os.ParcelFileDescriptor
import android.provider.Settings
import androidx.core.content.FileProvider
import com.googlecode.tesseract.android.TessBaseAPI
import io.flutter.embedding.android.FlutterActivity
import io.flutter.embedding.engine.FlutterEngine
import io.flutter.plugin.common.MethodChannel
import java.io.File
import java.io.FileOutputStream
import java.util.concurrent.Executors

class MainActivity : FlutterActivity() {
    private val channelName = "com.aliazizdbab.markforge/native"
    private val executor = Executors.newSingleThreadExecutor()
    private val mainHandler = Handler(Looper.getMainLooper())

    override fun configureFlutterEngine(flutterEngine: FlutterEngine) {
        super.configureFlutterEngine(flutterEngine)
        MethodChannel(flutterEngine.dartExecutor.binaryMessenger, channelName)
            .setMethodCallHandler { call, result ->
                when (call.method) {
                    "installApk" -> {
                        val path = call.argument<String>("path")
                        if (path.isNullOrBlank()) {
                            result.error("INVALID_ARGS", "Missing APK path", null)
                            return@setMethodCallHandler
                        }
                        try {
                            val file = File(path)
                            val uri: Uri = FileProvider.getUriForFile(
                                this,
                                "$packageName.fileprovider",
                                file
                            )
                            val intent = Intent(Intent.ACTION_VIEW).apply {
                                setDataAndType(uri, "application/vnd.android.package-archive")
                                addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                                addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
                            }
                            startActivity(intent)
                            result.success(true)
                        } catch (e: Exception) {
                            result.error("INSTALL_ERROR", e.message, null)
                        }
                    }

                    "requestManageStorage" -> {
                        try {
                            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R &&
                                !Environment.isExternalStorageManager()
                            ) {
                                val intent = Intent(
                                    Settings.ACTION_MANAGE_APP_ALL_FILES_ACCESS_PERMISSION,
                                    Uri.parse("package:$packageName")
                                )
                                intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                                startActivity(intent)
                            }
                            result.success(true)
                        } catch (e: Exception) {
                            result.error("PERMISSION_ERROR", e.message, null)
                        }
                    }

                    "renderPdfPages" -> {
                        val pdfPath = call.argument<String>("pdf_path")
                        val outDir = call.argument<String>("out_dir")
                        val dpi = call.argument<Int>("dpi") ?: 200
                        if (pdfPath.isNullOrBlank() || outDir.isNullOrBlank()) {
                            result.error("INVALID_ARGS", "Missing pdf_path or out_dir", null)
                            return@setMethodCallHandler
                        }
                        executor.execute {
                            try {
                                val pages = renderPdfInternal(File(pdfPath), File(outDir), dpi)
                                mainHandler.post { result.success(pages) }
                            } catch (e: Exception) {
                                mainHandler.post { result.error("PDF_RENDER_ERR", e.message, null) }
                            }
                        }
                    }

                    "runOcr" -> {
                        val imagePath = call.argument<String>("image_path")
                        val tessParent = call.argument<String>("tessdata_parent_dir")
                        val lang = call.argument<String>("lang") ?: "eng"
                        if (imagePath.isNullOrBlank() || tessParent.isNullOrBlank()) {
                            result.error("INVALID_ARGS", "Missing image_path or tessdata_parent_dir", null)
                            return@setMethodCallHandler
                        }
                        executor.execute {
                            try {
                                val text = runTesseractInternal(File(imagePath), tessParent, lang)
                                mainHandler.post { result.success(text) }
                            } catch (e: Exception) {
                                mainHandler.post { result.error("OCR_ERR", e.message, null) }
                            }
                        }
                    }

                    else -> result.notImplemented()
                }
            }
    }

    private fun renderPdfInternal(pdfFile: File, outDir: File, dpi: Int): List<String> {
        if (!outDir.exists()) outDir.mkdirs()
        val outPaths = mutableListOf<String>()
        val scale = (dpi.toFloat() / 72.0f).coerceIn(1.0f, 3.0f)

        ParcelFileDescriptor.open(pdfFile, ParcelFileDescriptor.MODE_READ_ONLY).use { pfd ->
            PdfRenderer(pfd).use { renderer ->
                for (i in 0 until renderer.pageCount) {
                    renderer.openPage(i).use { page ->
                        val width = (page.width * scale).toInt().coerceAtLeast(1)
                        val height = (page.height * scale).toInt().coerceAtLeast(1)
                        val bitmap = Bitmap.createBitmap(width, height, Bitmap.Config.ARGB_8888)
                        bitmap.eraseColor(Color.WHITE)
                        page.render(bitmap, null, null, PdfRenderer.Page.RENDER_MODE_FOR_DISPLAY)
                        val outFile = File(outDir, "page_${i + 1}.png")
                        FileOutputStream(outFile).use { fos ->
                            bitmap.compress(Bitmap.CompressFormat.PNG, 100, fos)
                        }
                        bitmap.recycle()
                        outPaths.add(outFile.absolutePath)
                    }
                }
            }
        }
        return outPaths
    }

    private fun runTesseractInternal(imageFile: File, tessParentDir: String, lang: String): String {
        val tess = TessBaseAPI()
        return try {
            val ok = tess.init(tessParentDir, lang)
            if (!ok) {
                throw IllegalStateException("TessBaseAPI init failed for $tessParentDir ($lang)")
            }
            tess.setImage(imageFile)
            tess.utF8Text ?: ""
        } finally {
            tess.recycle()
        }
    }
}
