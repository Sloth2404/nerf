package com.nerf.transfer

import android.content.ClipboardManager
import android.content.Context
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale
import kotlin.math.roundToInt

/** Primary destinations, mirroring the Windows sidebar. */
enum class AppScreen(val label: String, val icon: NerfIcon) {
    Home("Home", NerfIcon.Home),
    Send("Send", NerfIcon.Send),
    Internet("Internet", NerfIcon.Globe),
    Receive("Receive", NerfIcon.Inbox),
    Transfers("Transfers", NerfIcon.Transfers),
    History("History", NerfIcon.Clock),
    Settings("Settings", NerfIcon.Settings),
}

data class DeviceItem(
    val id: String,
    val name: String,
    val platform: String,
    val methods: List<String>,
    val trusted: Boolean,
)

data class PeerItem(val id: String, val name: String, val platform: String)

data class IncomingEntry(val name: String, val kind: String, val sizeBytes: Long)

data class IncomingItem(
    val id: String,
    val fromName: String,
    val fromPlatform: String,
    val items: List<IncomingEntry>,
    val totalBytes: Long,
    val totalFiles: Int,
    val folderCount: Int,
)

data class TransferItem(
    val id: String,
    val direction: String,
    val peerName: String,
    val peerPlatform: String,
    val status: String,
    val message: String?,
    val connectionMethod: String?,
    val route: String,
    val canResume: Boolean,
    val pausedBy: String?,
    val totalBytes: Long,
    val transferredBytes: Long,
    val completedFiles: Int,
    val totalFiles: Int,
    val speed: Long,
    val itemsTitle: String,
    val saveDir: String?,
)

data class HistoryItem(
    val id: String,
    val direction: String,
    val peerId: String,
    val peerName: String,
    val peerPlatform: String,
    val itemsTitle: String,
    val totalBytes: Long,
    val totalFiles: Int,
    val status: String,
    val message: String?,
    val connectionMethod: String?,
    val startedAtUnixMs: Long,
    val finishedAtUnixMs: Long,
    val saveDir: String?,
    val sourcePaths: List<String>,
    val canResume: Boolean,
    val route: String,
)

data class TrustedItem(val id: String, val name: String, val platform: String)

data class SavedFileItem(val name: String, val size: Long)

data class StagedFile(
    val displayName: String,
    val size: Long,
    val path: String,
    val kind: String = "file",
)

data class InstalledApp(
    val label: String,
    val packageName: String,
    val versionName: String,
    val icon: androidx.compose.ui.graphics.ImageBitmap?,
)

enum class StatusTone { Success, Accent, Neutral, Warning, Danger }

/** Every core command goes through this single JNI dispatcher on the IO pool. */
suspend fun callNative(method: String, args: JSONObject = JSONObject()): JSONObject? =
    withContext(Dispatchers.IO) { NativeCore.call(method, args) }

/** Reads plain or rich text from the clipboard; returns null when the clipboard has no text. */
fun readClipboardText(context: Context): String? {
    val manager = context.getSystemService(Context.CLIPBOARD_SERVICE) as? ClipboardManager ?: return null
    val clip = manager.primaryClip ?: return null
    if (clip.itemCount == 0) return null
    val item = clip.getItemAt(0)
    val hasText = clip.description?.hasMimeType("text/plain") == true || item.text != null || item.htmlText != null
    if (!hasText) return null
    return runCatching { item.coerceToText(context)?.toString() }.getOrNull()
        ?.trimEnd()
        ?.takeIf { it.isNotBlank() }
}

/** Null-safe optional string field from a JSON object (Kotlin/JVM JSONObject has no optStringOrNull). */
fun JSONObject.optText(name: String): String? =
    if (!has(name) || isNull(name)) null else optString(name).takeIf { it.isNotBlank() }

private fun JSONObject.stringArray(name: String): List<String> {
    val array = optJSONArray(name) ?: return emptyList()
    return (0 until array.length()).mapNotNull { index -> array.optString(index).takeIf { it.isNotBlank() } }
}

private fun JSONObject.nullableString(name: String): String? =
    if (!has(name) || isNull(name)) null else optString(name).takeIf { it.isNotBlank() }

private fun itemsTitle(names: List<String>): String = when {
    names.isEmpty() -> "Transfer"
    names.size == 1 -> names[0]
    else -> "${names[0]} + ${names.size - 1} more"
}

fun parseDevices(snapshot: JSONObject?): List<DeviceItem> {
    val array = snapshot?.optJSONArray("devices") ?: return emptyList()
    return (0 until array.length()).mapNotNull { index ->
        val item = array.optJSONObject(index) ?: return@mapNotNull null
        DeviceItem(
            id = item.optString("deviceId"),
            name = item.optString("name"),
            platform = item.optString("platform"),
            methods = item.stringArray("methods"),
            trusted = item.optBoolean("trusted", false),
        )
    }.filter { it.id.isNotEmpty() }
}

fun parseIncoming(snapshot: JSONObject?): List<IncomingItem> {
    val array = snapshot?.optJSONArray("incomingRequests") ?: return emptyList()
    return (0 until array.length()).mapNotNull { index ->
        val item = array.optJSONObject(index) ?: return@mapNotNull null
        val from = item.optJSONObject("from") ?: JSONObject()
        val itemsArray = item.optJSONArray("items") ?: JSONArray()
        val entries = (0 until itemsArray.length()).mapNotNull { itemIndex ->
            val entry = itemsArray.optJSONObject(itemIndex) ?: return@mapNotNull null
            val name = entry.optString("name")
            if (name.isBlank()) null
            else IncomingEntry(name, entry.optString("kind", "file"), entry.optLong("sizeBytes", 0))
        }
        IncomingItem(
            id = item.optString("id"),
            fromName = from.optString("name"),
            fromPlatform = from.optString("platform"),
            items = entries,
            totalBytes = item.optLong("totalBytes", 0),
            totalFiles = item.optInt("totalFiles", entries.size),
            folderCount = item.optInt("folderCount", 0),
        )
    }.filter { it.id.isNotEmpty() }
}

fun parseTransfers(snapshot: JSONObject?): List<TransferItem> {
    val array = snapshot?.optJSONArray("transfers") ?: return emptyList()
    return (0 until array.length()).mapNotNull { index ->
        val item = array.optJSONObject(index) ?: return@mapNotNull null
        val peer = item.optJSONObject("peer") ?: JSONObject()
        val itemsArray = item.optJSONArray("items") ?: JSONArray()
        val names = (0 until itemsArray.length()).mapNotNull { itemIndex ->
            itemsArray.optJSONObject(itemIndex)?.optString("name")?.takeIf { it.isNotBlank() }
        }
        TransferItem(
            id = item.optString("id"),
            direction = item.optString("direction"),
            peerName = peer.optString("name"),
            peerPlatform = peer.optString("platform"),
            status = item.optString("status"),
            message = item.nullableString("message"),
            connectionMethod = item.nullableString("connectionMethod"),
            route = item.optString("route", "lan"),
            canResume = item.optBoolean("canResume", false),
            pausedBy = item.nullableString("pausedBy"),
            totalBytes = item.optLong("totalBytes", 0),
            transferredBytes = item.optLong("transferredBytes", 0),
            completedFiles = item.optInt("completedFiles", 0),
            totalFiles = item.optInt("totalFiles", 0),
            speed = item.optLong("speedBytesPerSec", 0),
            itemsTitle = itemsTitle(names),
            saveDir = item.nullableString("saveDir"),
        )
    }.filter { it.id.isNotEmpty() }
}

fun parseHistory(snapshot: JSONObject?): List<HistoryItem> {
    val array = snapshot?.optJSONArray("history") ?: return emptyList()
    return (0 until array.length()).mapNotNull { index ->
        val item = array.optJSONObject(index) ?: return@mapNotNull null
        val peer = item.optJSONObject("peer") ?: JSONObject()
        val itemsArray = item.optJSONArray("items") ?: JSONArray()
        val names = (0 until itemsArray.length()).mapNotNull { itemIndex ->
            itemsArray.optJSONObject(itemIndex)?.optString("name")?.takeIf { it.isNotBlank() }
        }
        HistoryItem(
            id = item.optString("id"),
            direction = item.optString("direction"),
            peerId = peer.optString("deviceId"),
            peerName = peer.optString("name"),
            peerPlatform = peer.optString("platform"),
            itemsTitle = itemsTitle(names),
            totalBytes = item.optLong("totalBytes", 0),
            totalFiles = item.optInt("totalFiles", 0),
            status = item.optString("status"),
            message = item.nullableString("message"),
            connectionMethod = item.nullableString("connectionMethod"),
            startedAtUnixMs = item.optLong("startedAtUnixMs", 0),
            finishedAtUnixMs = item.optLong("finishedAtUnixMs", 0),
            saveDir = item.nullableString("saveDir"),
            sourcePaths = item.stringArray("sourcePaths"),
            canResume = item.optBoolean("canResume", false),
            route = item.optString("route", "lan"),
        )
    }.filter { it.id.isNotEmpty() }
}

fun parseTrusted(snapshot: JSONObject?): List<TrustedItem> {
    val array = snapshot?.optJSONArray("trustedDevices") ?: return emptyList()
    return (0 until array.length()).mapNotNull { index ->
        val item = array.optJSONObject(index) ?: return@mapNotNull null
        val id = item.optString("deviceId")
        if (id.isBlank()) null else TrustedItem(id, item.optString("name"), item.optString("platform"))
    }
}

fun isTerminal(status: String): Boolean =
    status in setOf("completed", "failed", "rejected", "canceled")

fun statusLabel(status: String, direction: String = "receive", pausedBy: String? = null): String = when (status) {
    "connecting" -> "Connecting"
    "waitingForApproval" -> "Awaiting approval"
    "transferring" -> if (direction == "receive") "Receiving" else "Sending"
    "paused" -> if (pausedBy == "remote") "Paused by peer" else "Paused"
    "verifying" -> "Verifying"
    "completed" -> "Completed"
    "failed" -> "Failed"
    "rejected" -> "Declined"
    "canceled" -> "Canceled"
    else -> status.replaceFirstChar { it.uppercase(Locale.US) }
}

fun statusTone(status: String): StatusTone = when (status) {
    "completed" -> StatusTone.Success
    "failed", "rejected" -> StatusTone.Danger
    "paused", "canceled" -> StatusTone.Warning
    "transferring", "verifying", "connecting", "waitingForApproval" -> StatusTone.Accent
    else -> StatusTone.Neutral
}

fun platformLabel(platform: String): String = when (platform.lowercase(Locale.US)) {
    "windows" -> "Windows"
    "android" -> "Android"
    "macos" -> "macOS"
    "linux" -> "Linux"
    "ios" -> "iOS"
    else -> platform.replaceFirstChar { it.uppercase(Locale.US) }.ifBlank { "Device" }
}

fun methodLabel(method: String?): String? = when (method?.lowercase(Locale.US)) {
    "quic" -> "QUIC"
    "tcp" -> "TCP"
    else -> null
}

fun pluralize(count: Int, singular: String, plural: String = "${singular}s"): String =
    "$count ${if (count == 1) singular else plural}"

fun formatBytes(bytes: Long): String {
    if (bytes < 1024) return "$bytes B"
    val units = arrayOf("KB", "MB", "GB", "TB")
    var value = bytes.toDouble()
    var unit = -1
    while (value >= 1024.0 && unit < units.lastIndex) {
        value /= 1024.0
        unit += 1
    }
    return when {
        value >= 100 -> "%.0f %s".format(Locale.US, value, units[unit])
        value >= 10 -> "%.1f %s".format(Locale.US, value, units[unit])
        else -> "%.2f %s".format(Locale.US, value, units[unit])
    }
}

fun formatDateTime(unixMs: Long): String {
    if (unixMs <= 0L) return "—"
    return SimpleDateFormat("d MMM, h:mm a", Locale.US).format(Date(unixMs))
}

fun formatCountdown(expiresAtMs: Long, nowMs: Long): String {
    val remaining = ((expiresAtMs - nowMs) / 1000.0).roundToInt().coerceAtLeast(0)
    val minutes = remaining / 60
    val seconds = remaining % 60
    return "Expires in %d:%02d".format(Locale.US, minutes, seconds)
}

/** Shorten a long hex fingerprint for the compact identity cards. */
fun shortenFingerprint(fingerprint: String, keepGroups: Int = 3): String {
    val groups = fingerprint.trim().split(Regex("\\s+")).filter { it.isNotBlank() }
    if (groups.size <= keepGroups * 2) return groups.joinToString(" ")
    return (groups.take(keepGroups) + "…" + groups.takeLast(keepGroups)).joinToString(" ")
}

fun itemsSummaryLine(
    entries: List<IncomingEntry>,
    totalFiles: Int,
    folderCount: Int,
    totalBytes: Long,
): String {
    val parts = mutableListOf<String>()
    if (folderCount > 0) {
        parts += pluralize(folderCount, "folder")
        val files = totalFiles - folderCount
        if (files > 0) parts += pluralize(files, "file")
    } else {
        parts += pluralize(totalFiles, "item")
    }
    if (totalBytes > 0) parts += formatBytes(totalBytes)
    return parts.joinToString(" · ")
}
