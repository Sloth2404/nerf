package com.nerf.transfer

import android.content.Context
import android.content.Intent
import android.content.pm.PackageInfo
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.provider.Settings
import androidx.core.content.FileProvider
import org.json.JSONObject
import java.io.ByteArrayOutputStream
import java.io.File
import java.net.HttpURLConnection
import java.net.URL
import java.security.MessageDigest
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale
import java.util.TimeZone

/** A newer Android release advertised by the static update feed. */
data class AndroidUpdateInfo(
    val version: String,
    val notes: String?,
    val releasedAtUnixMs: Long?,
    val url: String,
    val sha256: String,
    val size: Long?,
    val currentVersion: String,
)

/** State for the in-app updater on the Settings -> Updates card. */
data class UpdateUiState(
    val checking: Boolean = false,
    val info: AndroidUpdateInfo? = null,
    val downloading: Boolean = false,
    val verifying: Boolean = false,
    val downloaded: Long = 0L,
    val total: Long? = null,
    val verifiedApkPath: String? = null,
    val message: String? = null,
    val error: String? = null,
)

private const val MAX_FEED_BYTES = 256 * 1024
private const val MAX_APK_BYTES = 300L * 1024 * 1024
private const val USER_AGENT = "Nerf-Android/1.0"

fun androidVersionName(context: Context): String {
    return runCatching { context.packageManager.getPackageInfo(context.packageName, 0).versionName }
        .getOrNull()
        ?.takeIf { it.isNotBlank() }
        ?: "1.0.0"
}

private fun compareVersions(a: String, b: String): Int {
    fun parts(value: String): List<Int> =
        value.trim().removePrefix("v").split('.').map { segment ->
            segment.takeWhile { it.isDigit() }.toIntOrNull() ?: 0
        }
    val left = parts(a)
    val right = parts(b)
    val count = maxOf(left.size, right.size)
    for (i in 0 until count) {
        val x = left.getOrElse(i) { 0 }
        val y = right.getOrElse(i) { 0 }
        if (x != y) return x.compareTo(y)
    }
    return 0
}

private fun isAllowedDownloadUrl(raw: String): Boolean {
    val value = raw.trim().lowercase(Locale.US)
    if (value.startsWith("https://")) return true
    val loopback = listOf("http://127.0.0.1", "http://localhost", "http://[::1]")
    return loopback.any { prefix ->
        value.startsWith(prefix) &&
            (value.length == prefix.length || value[prefix.length] == ':' || value[prefix.length] == '/')
    }
}

private fun parseIsoDate(raw: String): Long? {
    val value = raw.trim()
    if (value.isEmpty()) return null
    val patterns = listOf("yyyy-MM-dd'T'HH:mm:ss'Z'", "yyyy-MM-dd'T'HH:mm:ss.SSS'Z'")
    for (pattern in patterns) {
        val parsed = runCatching {
            SimpleDateFormat(pattern, Locale.US).apply { timeZone = TimeZone.getTimeZone("UTC") }.parse(value)?.time
        }.getOrNull()
        if (parsed != null) return parsed
    }
    return null
}

private fun readLimited(input: java.io.InputStream, limit: Int): ByteArray {
    val out = ByteArrayOutputStream()
    val buffer = ByteArray(16 * 1024)
    var total = 0
    while (true) {
        val read = input.read(buffer)
        if (read < 0) break
        total += read
        if (total > limit) throw IllegalStateException("The update feed response is too large.")
        out.write(buffer, 0, read)
    }
    return out.toByteArray()
}

private fun httpGetText(url: String): String {
    val connection = (URL(url).openConnection() as HttpURLConnection).apply {
        connectTimeout = 15_000
        readTimeout = 20_000
        instanceFollowRedirects = true
        setRequestProperty("Accept", "application/json")
        setRequestProperty("User-Agent", USER_AGENT)
    }
    try {
        val code = connection.responseCode
        if (code !in 200..299) throw IllegalStateException("The update feed returned HTTP $code.")
        val bytes = connection.inputStream.use { readLimited(it, MAX_FEED_BYTES) }
        return bytes.toString(Charsets.UTF_8)
    } finally {
        connection.disconnect()
    }
}

/**
 * Fetches the static feed and returns the Android release when it is newer than this install.
 * Returns null when the feed has no newer Android version.
 */
fun fetchAndroidUpdate(feedUrl: String, currentVersion: String): AndroidUpdateInfo? {
    val root = runCatching { JSONObject(httpGetText(feedUrl)) }
        .getOrElse { throw IllegalStateException("The update feed isn't valid JSON.") }
    val android = root.optJSONObject("android")
        ?: throw IllegalStateException("This feed doesn't list an Android update.")
    val version = android.optString("version").trim().ifBlank { root.optString("version").trim() }
    if (version.isBlank()) throw IllegalStateException("The update feed doesn't name a release version.")
    val url = android.optString("url").trim()
    if (url.isEmpty()) throw IllegalStateException("The update feed doesn't include an Android APK URL.")
    if (!isAllowedDownloadUrl(url)) {
        throw IllegalStateException("The Android update URL must use HTTPS (plain HTTP is only allowed on loopback).")
    }
    val sha256 = android.optString("sha256").trim().lowercase(Locale.US)
    if (!Regex("[0-9a-f]{64}").matches(sha256)) {
        throw IllegalStateException("The update feed doesn't include a valid SHA-256 for the Android APK.")
    }
    if (compareVersions(version, currentVersion) <= 0) return null
    val notes = android.optString("notes").trim().ifBlank { root.optString("notes").trim() }.takeIf { it.isNotBlank() }
    val releasedAt = parseIsoDate(android.optString("pub_date").ifBlank { root.optString("pub_date") })
    val size = if (android.has("size") && !android.isNull("size")) {
        android.optLong("size", 0L).takeIf { it > 0L }
    } else {
        null
    }
    return AndroidUpdateInfo(
        version = version,
        notes = notes,
        releasedAtUnixMs = releasedAt,
        url = url,
        sha256 = sha256,
        size = size,
        currentVersion = currentVersion,
    )
}

fun updatesCacheDir(context: Context): File = File(context.cacheDir, "updates").apply { mkdirs() }

private fun sha256OfFile(file: File): String {
    val digest = MessageDigest.getInstance("SHA-256")
    file.inputStream().use { input ->
        val buffer = ByteArray(64 * 1024)
        while (true) {
            val read = input.read(buffer)
            if (read < 0) break
            digest.update(buffer, 0, read)
        }
    }
    return digest.digest().joinToString("") { "%02x".format(it) }
}

/**
 * Downloads the APK into the app cache, verifies the feed SHA-256 and size, and renames it to its
 * final name. Progress is reported on the calling (IO) thread.
 */
fun downloadUpdateApk(
    context: Context,
    info: AndroidUpdateInfo,
    onProgress: (downloaded: Long, total: Long?) -> Unit,
): File {
    val dir = updatesCacheDir(context)
    // Drop leftovers from earlier attempts.
    dir.listFiles()?.forEach { entry -> if (entry.isFile) runCatching { entry.delete() } }
    val part = File(dir, "nerf-${info.version}.apk.part")
    val connection = (URL(info.url).openConnection() as HttpURLConnection).apply {
        connectTimeout = 15_000
        readTimeout = 60_000
        instanceFollowRedirects = true
        setRequestProperty("Accept", "application/vnd.android.package-archive,*/*")
        setRequestProperty("User-Agent", USER_AGENT)
    }
    try {
        val code = connection.responseCode
        if (code !in 200..299) throw IllegalStateException("The update download returned HTTP $code.")
        val total = connection.contentLengthLong.takeIf { it > 0L } ?: info.size
        var downloaded = 0L
        var lastReport = 0L
        connection.inputStream.use { input ->
            part.outputStream().use { output ->
                val buffer = ByteArray(64 * 1024)
                while (true) {
                    val read = input.read(buffer)
                    if (read < 0) break
                    output.write(buffer, 0, read)
                    downloaded += read
                    if (downloaded > MAX_APK_BYTES) {
                        throw IllegalStateException("The update file is larger than Nerf allows.")
                    }
                    val now = System.currentTimeMillis()
                    if (now - lastReport >= 120L || (total != null && downloaded >= total)) {
                        onProgress(downloaded, total)
                        lastReport = now
                    }
                }
            }
        }
        if (downloaded <= 0L) throw IllegalStateException("The update download was empty.")
        if (info.size != null && downloaded != info.size) {
            throw IllegalStateException("The update download size doesn't match the feed.")
        }
        val digest = sha256OfFile(part)
        if (digest != info.sha256) {
            part.delete()
            throw IllegalStateException("The update failed verification (SHA-256 mismatch).")
        }
        val target = File(dir, "nerf-${info.version}.apk")
        if (target.exists()) target.delete()
        if (!part.renameTo(target)) {
            part.copyTo(target, overwrite = true)
            part.delete()
        }
        return target
    } catch (error: Throwable) {
        runCatching { part.delete() }
        throw error
    } finally {
        connection.disconnect()
    }
}

@Suppress("DEPRECATION")
private fun packageInfoCertSha256(info: PackageInfo): String? {
    val signatures = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
        info.signingInfo?.apkContentsSigners
    } else {
        info.signatures
    }
    val signature = signatures?.firstOrNull() ?: return null
    return MessageDigest.getInstance("SHA-256").digest(signature.toByteArray()).joinToString("") { "%02x".format(it) }
}

@Suppress("DEPRECATION")
private fun packageCertSha256(manager: PackageManager, packageName: String): String? {
    val flags = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
        PackageManager.GET_SIGNING_CERTIFICATES
    } else {
        PackageManager.GET_SIGNATURES
    }
    val info = manager.getPackageInfo(packageName, flags)
    return packageInfoCertSha256(info)
}

/** Verifies package id, version and signing certificate so only same-key builds can be installed. */
fun verifyUpdateApk(context: Context, apk: File, info: AndroidUpdateInfo) {
    val manager = context.packageManager
    val installedCert = packageCertSha256(manager, context.packageName)
        ?: throw IllegalStateException("Nerf couldn't read this install's signing certificate.")
    val flags = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
        PackageManager.GET_SIGNING_CERTIFICATES
    } else {
        PackageManager.GET_SIGNATURES
    }
    val archive = manager.getPackageArchiveInfo(apk.absolutePath, flags)
        ?: throw IllegalStateException("The downloaded file isn't a valid Android app.")
    if (archive.packageName != context.packageName) {
        throw IllegalStateException("The update is for a different app.")
    }
    if (archive.versionName != info.version) {
        throw IllegalStateException("The update version doesn't match the feed.")
    }
    val archiveCert = packageInfoCertSha256(archive)
        ?: throw IllegalStateException("The update isn't signed.")
    if (!archiveCert.equals(installedCert, ignoreCase = true)) {
        throw IllegalStateException("The update isn't signed by the same key as this install.")
    }
}

/**
 * Opens Android's package installer for a verified APK. Returns false when Nerf first has to send
 * the user to the "install unknown apps" permission screen.
 */
fun launchUpdateInstaller(context: Context, apk: File): Boolean {
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O && !context.packageManager.canRequestPackageInstalls()) {
        runCatching {
            context.startActivity(
                Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES, Uri.parse("package:${context.packageName}"))
                    .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK),
            )
        }
        return false
    }
    val uri = FileProvider.getUriForFile(context, "${context.packageName}.updates", apk)
    val intent = Intent(Intent.ACTION_VIEW)
        .setDataAndType(uri, "application/vnd.android.package-archive")
        .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_ACTIVITY_NEW_TASK)
    context.startActivity(intent)
    return true
}
