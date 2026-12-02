package com.andabungalows.invoice

import android.app.Activity
import android.content.ContentValues
import android.content.Intent
import android.os.Build
import android.os.Environment
import android.provider.MediaStore
import androidx.core.content.FileProvider
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import java.io.File

@InvokeArg
class SharePdfArgs {
  var path: String = ""
  var title: String = ""
}

@InvokeArg
class SavePdfToDownloadsArgs {
  var path: String = ""
  var fileName: String = ""
}

@TauriPlugin
class SharePdfPlugin(private val activity: Activity) : Plugin(activity) {
  companion object {
    private val PDF_MAGIC = byteArrayOf(0x25, 0x50, 0x44, 0x46, 0x2D)
  }

  private fun resolveAllowedPdfFile(rawPath: String): File? {
    val allowedDir = File(activity.cacheDir, "shared_invoices").canonicalFile
    val candidate = File(rawPath).canonicalFile
    if (candidate.parentFile != allowedDir || !candidate.exists() || !candidate.isFile) {
      return null
    }
    if (!candidate.name.lowercase().endsWith(".pdf")) {
      return null
    }
    val magic = ByteArray(5)
    val readCount = candidate.inputStream().use { it.read(magic) }
    if (readCount != 5 || !magic.contentEquals(PDF_MAGIC)) {
      return null
    }
    return candidate
  }

  private fun sanitizePdfFileName(rawName: String, fallback: String): String {
    val base = File(rawName.trim()).name
    val cleaned = base
      .replace(Regex("[^A-Za-z0-9._-]"), "_")
      .trim('.', '_', '-')
    val stem = cleaned.removeSuffix(".pdf").removeSuffix(".PDF")
    val safeStem = if (stem.isBlank()) {
      fallback.removeSuffix(".pdf").removeSuffix(".PDF").ifBlank { "Invoice" }
    } else {
      stem
    }
    return "$safeStem.pdf"
  }

  @Command
  fun sharePdf(invoke: Invoke) {
    val args = invoke.parseArgs(SharePdfArgs::class.java)
    if (args.path.isBlank()) {
      invoke.reject("Path berkas PDF wajib diisi.")
      return
    }

    val file = resolveAllowedPdfFile(args.path)
    if (file == null) {
      invoke.reject("Path berkas PDF di luar direktori cache yang diizinkan atau bukan PDF yang valid.")
      return
    }

    val title = args.title.ifBlank { file.name }
    val uri = try {
      FileProvider.getUriForFile(activity, "${activity.packageName}.fileprovider", file)
    } catch (e: Exception) {
      invoke.reject("Gagal membuat FileProvider URI untuk PDF: ${e.message}", e)
      return
    }

    val shareIntent = Intent(Intent.ACTION_SEND).apply {
      type = "application/pdf"
      putExtra(Intent.EXTRA_STREAM, uri)
      putExtra(Intent.EXTRA_SUBJECT, title)
      addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
    }
    val chooser = Intent.createChooser(shareIntent, title)

    activity.runOnUiThread {
      try {
        activity.startActivity(chooser)
        invoke.resolve(JSObject().apply {
          put("message", "Dialog berbagi PDF dibuka.")
        })
      } catch (e: Exception) {
        invoke.reject("Gagal membuka dialog Bagikan PDF: ${e.message}", e)
      }
    }
  }

  @Command
  fun savePdfToDownloads(invoke: Invoke) {
    val args = invoke.parseArgs(SavePdfToDownloadsArgs::class.java)
    if (args.path.isBlank()) {
      invoke.reject("Path berkas PDF wajib diisi.")
      return
    }

    val sourceFile = resolveAllowedPdfFile(args.path)
    if (sourceFile == null) {
      invoke.reject("Path berkas PDF di luar direktori cache yang diizinkan atau bukan PDF yang valid.")
      return
    }

    val fileName = sanitizePdfFileName(args.fileName, sourceFile.name)

    try {
      if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
        val resolver = activity.contentResolver
        val contentValues = ContentValues().apply {
          put(MediaStore.MediaColumns.DISPLAY_NAME, fileName)
          put(MediaStore.MediaColumns.MIME_TYPE, "application/pdf")
          put(MediaStore.MediaColumns.RELATIVE_PATH, Environment.DIRECTORY_DOWNLOADS)
          put(MediaStore.MediaColumns.IS_PENDING, 1)
        }

        val uri = resolver.insert(MediaStore.Downloads.EXTERNAL_CONTENT_URI, contentValues)
          ?: throw IllegalStateException("Gagal membuat entri MediaStore Downloads.")

        try {
          resolver.openOutputStream(uri)?.use { out ->
            sourceFile.inputStream().use { input ->
              input.copyTo(out)
            }
          } ?: throw IllegalStateException("Gagal membuka stream tulis MediaStore.")

          val publishValues = ContentValues().apply {
            put(MediaStore.MediaColumns.IS_PENDING, 0)
          }
          resolver.update(uri, publishValues, null, null)
        } catch (e: Exception) {
          resolver.delete(uri, null, null)
          throw e
        }

        invoke.resolve(JSObject().apply {
          put("location", "Downloads/$fileName")
          put("message", "PDF berhasil disimpan ke folder Downloads/$fileName")
        })
      } else {
        @Suppress("DEPRECATION")
        val publicDownloads =
          Environment.getExternalStoragePublicDirectory(Environment.DIRECTORY_DOWNLOADS)
        val appDownloads = activity.getExternalFilesDir(Environment.DIRECTORY_DOWNLOADS) ?: activity.filesDir

        val usePublic = publicDownloads != null &&
          (publicDownloads.exists() || publicDownloads.mkdirs()) &&
          publicDownloads.canWrite()

        val savedPath = if (usePublic) {
          try {
            val destFile = File(publicDownloads, fileName)
            sourceFile.copyTo(destFile, overwrite = true)
            "Downloads/$fileName"
          } catch (_: Exception) {
            if (!appDownloads.exists()) appDownloads.mkdirs()
            val fallbackFile = File(appDownloads, fileName)
            sourceFile.copyTo(fallbackFile, overwrite = true)
            fallbackFile.absolutePath
          }
        } else {
          if (!appDownloads.exists()) appDownloads.mkdirs()
          val destFile = File(appDownloads, fileName)
          sourceFile.copyTo(destFile, overwrite = true)
          destFile.absolutePath
        }

        invoke.resolve(JSObject().apply {
          put("location", savedPath)
          put("message", "PDF berhasil disimpan ke folder $savedPath")
        })
      }
    } catch (e: Exception) {
      invoke.reject("Gagal menyimpan PDF ke Downloads: ${e.message}", e)
    }
  }
}
