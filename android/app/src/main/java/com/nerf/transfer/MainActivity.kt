package com.nerf.transfer

import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.provider.OpenableColumns
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Surface
import androidx.compose.material3.Tab
import androidx.compose.material3.TabRow
import androidx.activity.ComponentActivity
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.compose.setContent
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Scaffold
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBar
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.util.Locale

private val NerfLightColors = lightColorScheme(
    primary = Color(0xFF0062CC),
    onPrimary = Color.White,
    primaryContainer = Color(0xFFE3EEFF),
    onPrimaryContainer = Color(0xFF003C85),
    background = Color(0xFFF5F5F7),
    onBackground = Color(0xFF1D1D1F),
    surface = Color.White,
    onSurface = Color(0xFF1D1D1F),
    surfaceVariant = Color(0xFFF0F0F3),
    onSurfaceVariant = Color(0xFF57575E),
    outline = Color(0xFFD8D8DC),
    outlineVariant = Color(0xFFE3E3E8),
    error = Color(0xFFD70015),
)
private val Ink = Color(0xFF1D1D1F)
private val Muted = Color(0xFF57575E)
private val BorderLine = Color(0xFFE3E3E8)
private val Success = Color(0xFF248A3D)
private val Danger = Color(0xFFD70015)

private data class DeviceItem(
    val id: String,
    val name: String,
    val platform: String,
    val methods: List<String>,
    val trusted: Boolean,
)

private data class IncomingItem(
    val id: String,
    val fromName: String,
    val fromPlatform: String,
    val items: List<String>,
    val totalBytes: Long,
    val totalFiles: Int,
)

private data class TransferItem(
    val id: String,
    val direction: String,
    val peerName: String,
    val status: String,
    val message: String?,
    val route: String,
    val canResume: Boolean,
    val pausedBy: String?,
    val totalBytes: Long,
    val transferredBytes: Long,
    val completedFiles: Int,
    val totalFiles: Int,
    val speed: Long,
    val itemsTitle: String,
)

private data class FileItem(val name: String, val size: Long)

class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val store = KeystoreSecretStore(applicationContext)
        androidx.core.content.ContextCompat.startForegroundService(
            this,
            android.content.Intent(this, NerfForegroundService::class.java),
        )
        setContent {
            MaterialTheme(colorScheme = NerfLightColors) {
                NerfScreen(store)
            }
        }
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun NerfScreen(store: KeystoreSecretStore) {
    val context = androidx.compose.ui.platform.LocalContext.current
    val scope = rememberCoroutineScope()
    val snackbar = remember { SnackbarHostState() }
    fun notify(message: String) {
        scope.launch { snackbar.showSnackbar(message) }
    }

            var bootstrap by remember { mutableStateOf<JSONObject?>(null) }
    var snapshot by remember { mutableStateOf<JSONObject?>(null) }
    var files by remember { mutableStateOf<List<FileItem>>(emptyList()) }
    var error by remember { mutableStateOf<String?>(null) }
    var busy by remember { mutableStateOf(false) }
    var pendingDeviceId by remember { mutableStateOf<String?>(null) }
    var pendingMode by remember { mutableStateOf("device") }
    var tab by remember { mutableStateOf(0) }

    val appDataDir = remember { File(context.filesDir, "nerf").absolutePath }
    val downloadDir = remember {
        File(context.getExternalFilesDir(null) ?: context.filesDir, "Downloads/Nerf")
            .apply { mkdirs() }
            .absolutePath
    }

    LaunchedEffect(Unit) {
        val result = withContext(Dispatchers.IO) {
            runCatching {
                NativeCore.bootstrapPayload(
                    appDataDir,
                    downloadDir,
                    defaultDeviceName(),
                    store,
                )
            }
        }
        result.onSuccess { bootstrap = it }
            .onFailure { error = it.message ?: "Nerf couldn't start its core." }
    }

    LaunchedEffect(bootstrap) {
        if (bootstrap == null) return@LaunchedEffect
        while (isActive) {
            snapshot = withContext(Dispatchers.IO) {
                runCatching { NativeCore.call("snapshot") }.getOrNull()
            }
            files = withContext(Dispatchers.IO) {
                File(downloadDir).listFiles()
                    ?.filter { it.isFile && !it.name.startsWith(".") }
                    ?.sortedByDescending { it.lastModified() }
                    ?.map { FileItem(it.name, it.length()) }
                    ?: emptyList()
            }
            delay(500)
        }
    }

    val perform: (suspend () -> Unit) -> Unit = { block ->
        if (!busy) {
            scope.launch {
                busy = true
                error = null
                try {
                    block()
                } catch (cause: Exception) {
                    error = cause.message ?: "Nerf couldn't complete that request."
                } finally {
                    busy = false
                }
            }
        }
    }

    val picker = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        val target = pendingDeviceId
        val mode = pendingMode
        pendingDeviceId = null
        if (uri != null) {
            perform {
                val file = withContext(Dispatchers.IO) { copyToOutbox(context, uri) }
                if (mode == "internet") {
                    NativeCore.call(
                        "createInternetInvite",
                        JSONObject().put("paths", JSONArray().put(file.absolutePath)),
                    )
                    notify("Invitation ready — send the code to the other PC")
                    tab = 1
                } else if (target != null) {
                    NativeCore.call(
                        "sendFiles",
                        JSONObject().put("deviceId", target).put("paths", JSONArray().put(file.absolutePath)),
                    )
                    notify("Sending ${file.name}…")
                }
            }
        }
    }

    val app = bootstrap?.optJSONObject("app")
    val identity = bootstrap?.optJSONObject("identity")
    val settings = bootstrap?.optJSONObject("settings")
    val engine = snapshot ?: bootstrap?.optJSONObject("engine")
    val devices = parseDevices(snapshot)
    val incoming = parseIncoming(snapshot)
    val transfers = parseTransfers(snapshot)

    Scaffold(
        containerColor = MaterialTheme.colorScheme.background,
        snackbarHost = { SnackbarHost(snackbar) },
        topBar = {
            TopAppBar(
                title = {
                    Column {
                        Text("Nerf", fontSize = 22.sp, fontWeight = FontWeight.Bold, color = Ink)
                        Text(
                            "Direct LAN & internet transfer · v${app?.optString("version") ?: "1.0.0"}",
                            fontSize = 11.sp,
                            color = Muted,
                        )
                    }
                },
                colors = TopAppBarDefaults.topAppBarColors(
                    containerColor = MaterialTheme.colorScheme.background,
                ),
            )
        },
    ) { padding ->
        val tabs = listOf("Devices", "Internet", "Pairing")
        Column(Modifier.fillMaxSize().padding(padding)) {
            TabRow(
                selectedTabIndex = tab,
                containerColor = MaterialTheme.colorScheme.background,
                contentColor = MaterialTheme.colorScheme.primary,
            ) {
                tabs.forEachIndexed { index, title ->
                    Tab(
                        selected = tab == index,
                        onClick = { tab = index },
                        text = {
                            Text(
                                title,
                                fontSize = 13.sp,
                                fontWeight = if (tab == index) FontWeight.SemiBold else FontWeight.Normal,
                            )
                        },
                    )
                }
            }
            when (tab) {
                0 -> LazyColumn(
                    modifier = Modifier.fillMaxSize(),
                    contentPadding = PaddingValues(horizontal = 16.dp, vertical = 8.dp),
                    verticalArrangement = Arrangement.spacedBy(12.dp),
                ) {
            if (bootstrap == null && error == null) {
                item {
                    Row(
                        modifier = Modifier.fillMaxWidth().padding(24.dp),
                        horizontalArrangement = Arrangement.Center,
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        CircularProgressIndicator(modifier = Modifier.size(18.dp), strokeWidth = 2.dp)
                        Spacer(Modifier.width(10.dp))
                        Text("Starting Nerf's core…", color = Muted, fontSize = 13.sp)
                    }
                }
            }

            error?.let { message ->
                item {
                    ErrorCard(message) { error = null }
                }
            }

            if (bootstrap != null) {
                item {
                    Card(
                        shape = RoundedCornerShape(20.dp),
                        colors = CardDefaults.cardColors(containerColor = Color.White),
                        border = BorderStroke(1.dp, BorderLine),
                    ) {
                        Column(Modifier.fillMaxWidth().padding(16.dp)) {
                            Text(
                                settings?.optString("deviceName") ?: "Android device",
                                fontSize = 18.sp,
                                fontWeight = FontWeight.SemiBold,
                                color = Ink,
                            )
                            Spacer(Modifier.height(4.dp))
                            Text(
                                "Device ID  ${identity?.optString("deviceId").orEmpty()}",
                                fontFamily = FontFamily.Monospace,
                                fontSize = 11.sp,
                                color = Muted,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                            Spacer(Modifier.height(2.dp))
                            Text(
                                identity?.optString("fingerprint").orEmpty(),
                                fontFamily = FontFamily.Monospace,
                                fontSize = 10.sp,
                                color = Muted,
                                maxLines = 2,
                                overflow = TextOverflow.Ellipsis,
                            )
                            Spacer(Modifier.height(10.dp))
                            HorizontalDivider(color = BorderLine)
                            Spacer(Modifier.height(10.dp))
                            Row(verticalAlignment = Alignment.CenterVertically) {
                                Box(Modifier.size(7.dp)) {
                                    androidx.compose.foundation.Canvas(Modifier.fillMaxSize()) {
                                        drawCircle(color = Success)
                                    }
                                }
                                Spacer(Modifier.width(7.dp))
                                val discovery = engine?.optBoolean("discoveryEnabled", false) == true
                                Text(
                                    "${if (discovery) "Discovering nearby" else "Discovery off"} · port ${engine?.optInt("listenPort", 0)} · v${app?.optString("version").orEmpty()}",
                                    fontSize = 11.5.sp,
                                    color = Muted,
                                )
                            }
                        }
                    }
                }

                if (incoming.isNotEmpty()) {
                    item { SectionTitle("Incoming requests") }
                    items(incoming, key = { "incoming-${it.id}" }) { request ->
                        IncomingCard(
                            request = request,
                            enabled = !busy,
                            onDecision = { accept ->
                                perform {
                                    NativeCore.call(
                                        "respondToRequest",
                                        JSONObject().put("requestId", request.id).put("accept", accept),
                                    )
                                    notify(
                                        if (accept) "Saving files to Nerf's download folder…" else "Request declined",
                                    )
                                }
                            },
                        )
                    }
                }

                item { SectionTitle("Nearby devices") }
                if (devices.isEmpty()) {
                    item {
                        Text(
                            "Keep Nerf open on another device on the same Wi-Fi. Discovery can take a few seconds; VPNs and guest networks with client isolation block it.",
                            fontSize = 12.5.sp,
                            color = Muted,
                            modifier = Modifier.padding(horizontal = 4.dp),
                        )
                    }
                } else {
                    items(devices, key = { "device-${it.id}" }) { device ->
                        DeviceCard(device, enabled = !busy) {
                            pendingMode = "device"
                            pendingDeviceId = device.id
                            picker.launch(arrayOf("*/*"))
                        }
                    }
                }

                if (transfers.isNotEmpty()) {
                    item { SectionTitle("Transfers") }
                    items(transfers, key = { "transfer-${it.id}" }) { transfer ->
                        TransferCard(transfer, enabled = !busy) { method, extra ->
                            perform {
                                val args = JSONObject().put("transferId", transfer.id)
                                if (extra != null) args.put("accept", extra)
                                NativeCore.call(method, args)
                            }
                        }
                    }
                }

                item { SectionTitle("Saved files") }
                item {
                    Card(
                        shape = RoundedCornerShape(20.dp),
                        colors = CardDefaults.cardColors(containerColor = Color.White),
                        border = BorderStroke(1.dp, BorderLine),
                    ) {
                        Column(Modifier.fillMaxWidth().padding(16.dp)) {
                            if (files.isEmpty()) {
                                Text(
                                    "Nothing received yet. Accepted files are saved here after every chunk and the whole file verify.",
                                    fontSize = 12.5.sp,
                                    color = Muted,
                                )
                            } else {
                                files.forEachIndexed { index, file ->
                                    if (index > 0) {
                                        Spacer(Modifier.height(8.dp))
                                        HorizontalDivider(color = BorderLine)
                                        Spacer(Modifier.height(8.dp))
                                    }
                                    Row(
                                        modifier = Modifier.fillMaxWidth(),
                                        verticalAlignment = Alignment.CenterVertically,
                                    ) {
                                        Text(
                                            file.name,
                                            modifier = Modifier.weight(1f),
                                            fontSize = 13.sp,
                                            fontWeight = FontWeight.Medium,
                                            color = Ink,
                                            maxLines = 1,
                                            overflow = TextOverflow.Ellipsis,
                                        )
                                        Text(formatBytes(file.size), fontSize = 11.5.sp, color = Muted)
                                    }
                                }
                            }
                            Spacer(Modifier.height(8.dp))
                            Text(
                                "Folder: $downloadDir",
                                fontSize = 10.5.sp,
                                color = Muted,
                                maxLines = 2,
                                overflow = TextOverflow.Ellipsis,
                            )
                        }
                    }
                }

                item {
                    Text(
                        "Core: Rust via JNI · identity sealed with Android Keystore · files travel directly, never through a Nerf server.",
                        fontSize = 11.sp,
                        color = Muted,
                        modifier = Modifier.padding(horizontal = 4.dp, vertical = 8.dp),
                    )
                }
            }
                }
                1 -> InternetTab(
                    snapshot = snapshot,
                    busy = busy,
                    perform = perform,
                    onPickFile = {
                        pendingMode = "internet"
                        pendingDeviceId = null
                        picker.launch(arrayOf("*/*"))
                    },
                    snackbar = snackbar,
                )
                2 -> PairingTab(
                    snapshot = snapshot,
                    busy = busy,
                    perform = perform,
                    snackbar = snackbar,
                )
            }
        }
    }
}

@Composable
private fun SectionTitle(title: String) {
    Text(
        title.uppercase(Locale.US),
        fontSize = 11.sp,
        fontWeight = FontWeight.SemiBold,
        color = Muted,
        modifier = Modifier.padding(start = 4.dp, top = 4.dp),
    )
}

@Composable
private fun Pill(text: String, color: Color) {
    Text(
        text,
        fontSize = 10.sp,
        fontWeight = FontWeight.SemiBold,
        color = color,
        modifier = Modifier
            .padding(start = 6.dp)
            .then(Modifier),
    )
}

@Composable
private fun ErrorCard(message: String, onDismiss: () -> Unit) {
    Card(
        shape = RoundedCornerShape(16.dp),
        colors = CardDefaults.cardColors(containerColor = Color(0xFFFFF1F0)),
        border = BorderStroke(1.dp, Color(0xFFFFD5D1)),
    ) {
        Row(
            modifier = Modifier.fillMaxWidth().padding(horizontal = 14.dp, vertical = 10.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text(message, modifier = Modifier.weight(1f), fontSize = 12.5.sp, color = Danger)
            TextButton(onClick = onDismiss) { Text("Dismiss", color = Danger, fontSize = 12.sp) }
        }
    }
}

@Composable
private fun IncomingCard(request: IncomingItem, enabled: Boolean, onDecision: (Boolean) -> Unit) {
    Card(
        shape = RoundedCornerShape(20.dp),
        colors = CardDefaults.cardColors(containerColor = Color.White),
        border = BorderStroke(1.dp, BorderLine),
    ) {
        Column(Modifier.fillMaxWidth().padding(16.dp)) {
            Text(
                "Transfer request",
                fontSize = 10.5.sp,
                fontWeight = FontWeight.SemiBold,
                color = MaterialTheme.colorScheme.primary,
            )
            Spacer(Modifier.height(2.dp))
            Text(request.fromName, fontSize = 17.sp, fontWeight = FontWeight.SemiBold, color = Ink)
            Text(
                "${platformLabel(request.fromPlatform)} · ${request.totalFiles} ${if (request.totalFiles == 1) "item" else "items"} · ${formatBytes(request.totalBytes)}",
                fontSize = 12.sp,
                color = Muted,
            )
            Spacer(Modifier.height(10.dp))
            request.items.take(5).forEach { name ->
                Text("• $name", fontSize = 12.5.sp, color = Ink)
            }
            if (request.items.size > 5) {
                Text("+ ${request.items.size - 5} more", fontSize = 11.5.sp, color = Muted)
            }
            Spacer(Modifier.height(12.dp))
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                OutlinedButton(
                    onClick = { onDecision(false) },
                    enabled = enabled,
                    modifier = Modifier.weight(1f),
                    contentPadding = PaddingValues(vertical = 10.dp),
                ) { Text("Decline") }
                Button(
                    onClick = { onDecision(true) },
                    enabled = enabled,
                    modifier = Modifier.weight(1f),
                    colors = ButtonDefaults.buttonColors(containerColor = MaterialTheme.colorScheme.primary),
                    contentPadding = PaddingValues(vertical = 10.dp),
                ) { Text("Accept & save") }
            }
            Spacer(Modifier.height(6.dp))
            Text(
                "Nothing is saved until you accept. Accepted files are verified before they appear.",
                fontSize = 11.sp,
                color = Muted,
            )
        }
    }
}

@Composable
private fun DeviceCard(device: DeviceItem, enabled: Boolean, onSend: () -> Unit) {
    Card(
        shape = RoundedCornerShape(20.dp),
        colors = CardDefaults.cardColors(containerColor = Color.White),
        border = BorderStroke(1.dp, BorderLine),
    ) {
        Row(
            modifier = Modifier.fillMaxWidth().padding(14.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Column(Modifier.weight(1f)) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Text(
                        device.name,
                        fontSize = 14.5.sp,
                        fontWeight = FontWeight.SemiBold,
                        color = Ink,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                    if (device.trusted) Pill("Trusted", Success)
                }
                Spacer(Modifier.height(2.dp))
                Text(
                    "${platformLabel(device.platform)} · ${device.methods.joinToString(" / ") { it.uppercase(Locale.US) }.ifEmpty { "LAN" }}",
                    fontSize = 11.5.sp,
                    color = Muted,
                )
            }
            Spacer(Modifier.width(8.dp))
            Button(
                onClick = onSend,
                enabled = enabled,
                shape = RoundedCornerShape(50),
                contentPadding = PaddingValues(horizontal = 16.dp, vertical = 8.dp),
            ) { Text("Send file", fontSize = 12.5.sp) }
        }
    }
}

@Composable
private fun TransferCard(
    transfer: TransferItem,
    enabled: Boolean,
    onAction: (String, Boolean?) -> Unit,
) {
    val terminal = transfer.status in setOf("completed", "failed", "rejected", "canceled")
    val fraction = when {
        transfer.totalBytes > 0 -> (transfer.transferredBytes.toDouble() / transfer.totalBytes).toFloat()
        transfer.status == "completed" -> 1f
        else -> 0f
    }.coerceIn(0f, 1f)
    Card(
        shape = RoundedCornerShape(20.dp),
        colors = CardDefaults.cardColors(containerColor = Color.White),
        border = BorderStroke(1.dp, BorderLine),
    ) {
        Column(Modifier.fillMaxWidth().padding(14.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(
                    transfer.itemsTitle,
                    modifier = Modifier.weight(1f),
                    fontSize = 14.sp,
                    fontWeight = FontWeight.SemiBold,
                    color = Ink,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                Pill(statusLabel(transfer), if (transfer.status == "failed" || transfer.status == "rejected") Danger else if (transfer.status == "completed") Success else Muted)
            }
            Spacer(Modifier.height(2.dp))
            Text(
                "${if (transfer.direction == "send") "To" else "From"} ${transfer.peerName} · ${if (transfer.route == "internet") "Internet" else "Local network"}",
                fontSize = 11.5.sp,
                color = Muted,
            )
            if (!terminal || transfer.status == "completed") {
                Spacer(Modifier.height(8.dp))
                LinearProgressIndicator(
                    progress = { fraction },
                    modifier = Modifier.fillMaxWidth().height(5.dp),
                    color = if (transfer.status == "failed") Danger else MaterialTheme.colorScheme.primary,
                    trackColor = Color(0xFFE9E9EE),
                )
                Spacer(Modifier.height(5.dp))
                Text(
                    "${formatBytes(transfer.transferredBytes)} of ${formatBytes(transfer.totalBytes)} · ${transfer.completedFiles}/${transfer.totalFiles} files" +
                        if (transfer.status == "transferring" && transfer.speed > 0) " · ${formatBytes(transfer.speed)}/s" else "",
                    fontSize = 11.sp,
                    color = Muted,
                )
            }
            transfer.message?.takeIf { it.isNotBlank() }?.let { message ->
                Spacer(Modifier.height(6.dp))
                Text(
                    message,
                    fontSize = 11.5.sp,
                    color = if (transfer.status == "failed" || transfer.status == "rejected") Danger else Muted,
                )
            }
            val actions = mutableListOf<Pair<String, String>>()
            when (transfer.status) {
                "transferring" -> {
                    actions += "pauseTransfer" to "Pause"
                    actions += "cancelTransfer" to "Cancel"
                }
                "paused" -> {
                    if (transfer.pausedBy == "local") actions += "resumeTransfer" to "Resume"
                    actions += "cancelTransfer" to "Cancel"
                }
                "connecting" -> actions += "cancelTransfer" to "Cancel"
                "failed" -> {
                    if (transfer.canResume && transfer.direction == "send" && transfer.route == "lan") {
                        actions += "retryTransfer" to "Retry"
                    }
                    if (transfer.canResume && transfer.direction == "receive") {
                        actions += "discardPartial" to "Discard partial"
                    }
                }
            }
            if (actions.isNotEmpty()) {
                Spacer(Modifier.height(8.dp))
                Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    actions.forEach { (method, label) ->
                        TextButton(
                            onClick = { onAction(method, null) },
                            enabled = enabled,
                            contentPadding = PaddingValues(horizontal = 10.dp, vertical = 4.dp),
                        ) { Text(label, fontSize = 12.5.sp, fontWeight = FontWeight.Medium) }
                    }
                }
            }
        }
    }
}

@Composable
private fun CodeBlock(code: String, onCopy: () -> Unit) {
    Surface(
        shape = RoundedCornerShape(14.dp),
        color = MaterialTheme.colorScheme.surfaceVariant,
        modifier = Modifier.fillMaxWidth(),
    ) {
        Column(Modifier.padding(12.dp)) {
            Text(
                code,
                fontFamily = FontFamily.Monospace,
                fontSize = 10.sp,
                lineHeight = 14.sp,
                color = Muted,
                maxLines = 6,
                overflow = TextOverflow.Ellipsis,
            )
            Spacer(Modifier.height(4.dp))
            TextButton(onClick = onCopy, contentPadding = PaddingValues(0.dp)) {
                Text("Copy code", fontSize = 12.sp, fontWeight = FontWeight.Medium)
            }
        }
    }
}

@Composable
private fun InternetTab(
    snapshot: JSONObject?,
    busy: Boolean,
    perform: (suspend () -> Unit) -> Unit,
    onPickFile: () -> Unit,
    snackbar: SnackbarHostState,
) {
    val context = androidx.compose.ui.platform.LocalContext.current
    val scope = rememberCoroutineScope()
    val internet = snapshot?.optJSONObject("internet")
    val outgoing = internet?.optJSONObject("outgoing")?.takeIf { !internet.isNull("outgoing") }
    val joining = internet?.optJSONObject("joining")?.takeIf { !internet.isNull("joining") }
    var inviteInput by remember { mutableStateOf("") }
    var responseInput by remember { mutableStateOf("") }
    val resumable = parseTransfers(snapshot).filter {
        it.route == "internet" && it.direction == "send" && it.status == "failed" && it.canResume
    }
    fun notify(message: String) {
        scope.launch { snackbar.showSnackbar(message) }
    }

        fun copy(label: String, value: String) {
        val manager = context.getSystemService(Context.CLIPBOARD_SERVICE) as ClipboardManager
        manager.setPrimaryClip(ClipData.newPlainText(label, value))
        scope.launch { notify("$label copied") }
    }

    LazyColumn(
        modifier = Modifier.fillMaxSize(),
        contentPadding = PaddingValues(horizontal = 16.dp, vertical = 12.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        item {
            Text("Internet transfer", fontSize = 20.sp, fontWeight = FontWeight.Bold, color = Ink)
            Spacer(Modifier.height(4.dp))
            Text(
                "Direct QUIC through both NATs. Exchange these signed codes with the other device through any channel you trust — no server or relay.",
                fontSize = 12.5.sp,
                color = Muted,
            )
        }
        if (outgoing != null) {
            item {
                Card(
                    shape = RoundedCornerShape(20.dp),
                    colors = CardDefaults.cardColors(containerColor = Color.White),
                    border = BorderStroke(1.dp, BorderLine),
                ) {
                    Column(Modifier.fillMaxWidth().padding(16.dp)) {
                        Text("Step 1 · Send this invitation code", fontSize = 13.5.sp, fontWeight = FontWeight.SemiBold, color = Ink)
                        Spacer(Modifier.height(8.dp))
                        val code = outgoing.optString("code")
                        CodeBlock(code) { copy("Invitation code", code) }
                        val publicAddress = outgoing.optString("publicAddress").takeIf { it.isNotBlank() && !outgoing.isNull("publicAddress") }
                        Spacer(Modifier.height(6.dp))
                        Text(
                            if (publicAddress != null) "Public address found via STUN: $publicAddress" else "No public address found via STUN — this may only work on the same network.",
                            fontSize = 11.sp,
                            color = Muted,
                        )
                        Spacer(Modifier.height(12.dp))
                        HorizontalDivider(color = BorderLine)
                        Spacer(Modifier.height(12.dp))
                        Text("Step 2 · Paste the response from the other device", fontSize = 13.5.sp, fontWeight = FontWeight.SemiBold, color = Ink)
                        Spacer(Modifier.height(8.dp))
                        OutlinedTextField(
                            value = responseInput,
                            onValueChange = { responseInput = it },
                            label = { Text("Response code") },
                            enabled = !busy,
                            modifier = Modifier.fillMaxWidth(),
                        )
                        Spacer(Modifier.height(8.dp))
                        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                            Button(
                                onClick = {
                                    perform {
                                        NativeCore.call("completeInternetInvite", JSONObject().put("responseCode", responseInput.trim()))
                                        responseInput = ""
                                        notify("Connecting directly…")
                                    }
                                },
                                enabled = !busy && responseInput.isNotBlank(),
                            ) { Text("Connect & send") }
                            TextButton(
                                onClick = { perform { NativeCore.call("cancelInternetInvite") } },
                                enabled = !busy,
                            ) { Text("Cancel invitation") }
                        }
                    }
                }
            }
        } else if (joining != null) {
            item {
                Card(
                    shape = RoundedCornerShape(20.dp),
                    colors = CardDefaults.cardColors(containerColor = Color.White),
                    border = BorderStroke(1.dp, BorderLine),
                ) {
                    Column(Modifier.fillMaxWidth().padding(16.dp)) {
                        Text("Step 2 · Send this response code back", fontSize = 13.5.sp, fontWeight = FontWeight.SemiBold, color = Ink)
                        Spacer(Modifier.height(8.dp))
                        val code = joining.optString("code")
                        CodeBlock(code) { copy("Response code", code) }
                        Spacer(Modifier.height(8.dp))
                        Text(
                            "Waiting for the other device to connect. Keep Nerf open. Approve the request under Devices → Incoming requests unless that device is paired with this one.",
                            fontSize = 12.sp,
                            color = Muted,
                        )
                        Spacer(Modifier.height(8.dp))
                        TextButton(
                            onClick = { perform { NativeCore.call("cancelInternetInvite") } },
                            enabled = !busy,
                        ) { Text("Cancel waiting") }
                    }
                }
            }
        } else {
            item {
                Card(
                    shape = RoundedCornerShape(20.dp),
                    colors = CardDefaults.cardColors(containerColor = Color.White),
                    border = BorderStroke(1.dp, BorderLine),
                ) {
                    Column(Modifier.fillMaxWidth().padding(16.dp)) {
                        Text("Send a file across the internet", fontSize = 14.sp, fontWeight = FontWeight.SemiBold, color = Ink)
                        Spacer(Modifier.height(4.dp))
                        Text("Pick a file, create a signed invitation, and send the code to the other device. The file stays on this device until the other side returns its response code.", fontSize = 12.sp, color = Muted)
                        Spacer(Modifier.height(10.dp))
                        Button(onClick = onPickFile, enabled = !busy, shape = RoundedCornerShape(50)) {
                            Text("Choose file & create invitation")
                        }
                        Spacer(Modifier.height(14.dp))
                        HorizontalDivider(color = BorderLine)
                        Spacer(Modifier.height(14.dp))
                        Text("Accept an invitation", fontSize = 14.sp, fontWeight = FontWeight.SemiBold, color = Ink)
                        Spacer(Modifier.height(8.dp))
                        OutlinedTextField(
                            value = inviteInput,
                            onValueChange = { inviteInput = it },
                            label = { Text("Invitation code from the other device") },
                            enabled = !busy,
                            modifier = Modifier.fillMaxWidth(),
                        )
                        Spacer(Modifier.height(8.dp))
                        Button(
                            onClick = {
                                perform {
                                    NativeCore.call("acceptInternetInvite", JSONObject().put("code", inviteInput.trim()))
                                    inviteInput = ""
                                    notify("Response code ready — send it back")
                                }
                            },
                            enabled = !busy && inviteInput.isNotBlank(),
                            shape = RoundedCornerShape(50),
                        ) { Text("Accept invitation") }
                    }
                }
            }
        }
        if (resumable.isNotEmpty()) {
            item { SectionTitle("Resume an interrupted internet transfer") }
            items(resumable, key = { "resume-${it.id}" }) { transfer ->
                Card(
                    shape = RoundedCornerShape(20.dp),
                    colors = CardDefaults.cardColors(containerColor = Color.White),
                    border = BorderStroke(1.dp, BorderLine),
                ) {
                    Row(
                        modifier = Modifier.fillMaxWidth().padding(14.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Column(Modifier.weight(1f)) {
                            Text(transfer.itemsTitle, fontSize = 13.5.sp, fontWeight = FontWeight.SemiBold, color = Ink, maxLines = 1, overflow = TextOverflow.Ellipsis)
                            Text("To ${transfer.peerName} · interrupted", fontSize = 11.5.sp, color = Muted)
                        }
                        Spacer(Modifier.width(8.dp))
                        Button(
                            onClick = {
                                perform {
                                    NativeCore.call("createInternetResumeInvite", JSONObject().put("transferId", transfer.id))
                                    notify("Resume invitation ready")
                                }
                            },
                            enabled = !busy && outgoing == null,
                            contentPadding = PaddingValues(horizontal = 14.dp, vertical = 8.dp),
                        ) { Text("Resume", fontSize = 12.5.sp) }
                    }
                }
            }
        }
        item {
            Text(
                "Connection codes contain only device identity and network addresses — never file names or contents. They expire after 10 minutes.",
                fontSize = 11.sp,
                color = Muted,
                modifier = Modifier.padding(horizontal = 4.dp, vertical = 6.dp),
            )
        }
    }
}

@Composable
private fun PairingTab(
    snapshot: JSONObject?,
    busy: Boolean,
    perform: (suspend () -> Unit) -> Unit,
    snackbar: SnackbarHostState,
) {
    val context = androidx.compose.ui.platform.LocalContext.current
    val scope = rememberCoroutineScope()
    val invite = snapshot?.optJSONObject("pairingInvite")?.takeIf { !snapshot.isNull("pairingInvite") }
    val devices = parseDevices(snapshot)
    val trusted = parseTrusted(snapshot)
    var dialogDevice by remember { mutableStateOf<DeviceItem?>(null) }
    var code by remember { mutableStateOf("") }
    fun notify(message: String) {
        scope.launch { snackbar.showSnackbar(message) }
    }

        fun copy(label: String, value: String) {
        val manager = context.getSystemService(Context.CLIPBOARD_SERVICE) as ClipboardManager
        manager.setPrimaryClip(ClipData.newPlainText(label, value))
        scope.launch { notify("$label copied") }
    }

    LazyColumn(
        modifier = Modifier.fillMaxSize(),
        contentPadding = PaddingValues(horizontal = 16.dp, vertical = 12.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        item {
            Text("Pairing", fontSize = 20.sp, fontWeight = FontWeight.Bold, color = Ink)
            Spacer(Modifier.height(4.dp))
            Text(
                "Pair once with a PC using its 8-character code. Trusted devices skip the approval prompt on LAN and internet transfers.",
                fontSize = 12.5.sp,
                color = Muted,
            )
        }
        item {
            Card(
                shape = RoundedCornerShape(20.dp),
                colors = CardDefaults.cardColors(containerColor = Color.White),
                border = BorderStroke(1.dp, BorderLine),
            ) {
                Column(Modifier.fillMaxWidth().padding(16.dp)) {
                    if (invite != null) {
                        Text("Pairing code for this Android device", fontSize = 14.sp, fontWeight = FontWeight.SemiBold, color = Ink)
                        Spacer(Modifier.height(8.dp))
                        val raw = invite.optString("code")
                        val formatted = if (raw.length == 8) "${raw.take(4)}-${raw.drop(4)}" else raw
                        Text(
                            formatted,
                            fontFamily = FontFamily.Monospace,
                            fontSize = 28.sp,
                            fontWeight = FontWeight.Bold,
                            color = Ink,
                        )
                        Spacer(Modifier.height(6.dp))
                        Text("On the other PC open Settings → Pairing, choose this Android device, and enter this code. It works once and expires after five minutes.", fontSize = 12.sp, color = Muted)
                        Spacer(Modifier.height(8.dp))
                        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                            Button(onClick = { copy("Pairing code", formatted) }) { Text("Copy code") }
                            TextButton(onClick = { perform { NativeCore.call("cancelPairingInvite") } }, enabled = !busy) { Text("Cancel code") }
                        }
                    } else {
                        Text("Show a pairing code", fontSize = 14.sp, fontWeight = FontWeight.SemiBold, color = Ink)
                        Spacer(Modifier.height(4.dp))
                        Text("Create a one-time code for a nearby PC to pair with this Android device.", fontSize = 12.sp, color = Muted)
                        Spacer(Modifier.height(10.dp))
                        Button(
                            onClick = {
                                perform {
                                    NativeCore.call("createPairingInvite")
                                    notify("Pairing code ready")
                                }
                            },
                            enabled = !busy,
                            shape = RoundedCornerShape(50),
                        ) { Text("Create pairing code") }
                    }
                }
            }
        }
        item { SectionTitle("Nearby devices") }
        if (devices.isEmpty()) {
            item {
                Text(
                    "No nearby devices discovered yet. Keep Nerf open on the other PC on the same Wi-Fi — or pair from the PC using the code above.",
                    fontSize = 12.5.sp,
                    color = Muted,
                    modifier = Modifier.padding(horizontal = 4.dp),
                )
            }
        } else {
            items(devices, key = { "pair-${it.id}" }) { device ->
                Card(
                    shape = RoundedCornerShape(20.dp),
                    colors = CardDefaults.cardColors(containerColor = Color.White),
                    border = BorderStroke(1.dp, BorderLine),
                ) {
                    Row(
                        modifier = Modifier.fillMaxWidth().padding(14.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Column(Modifier.weight(1f)) {
                            Row(verticalAlignment = Alignment.CenterVertically) {
                                Text(device.name, fontSize = 14.sp, fontWeight = FontWeight.SemiBold, color = Ink, maxLines = 1, overflow = TextOverflow.Ellipsis)
                                if (device.trusted) Pill("Trusted", Success)
                            }
                            Text("${platformLabel(device.platform)} · ${device.methods.joinToString(" / ") { it.uppercase(Locale.US) }.ifEmpty { "LAN" }}", fontSize = 11.5.sp, color = Muted)
                        }
                        Spacer(Modifier.width(8.dp))
                        if (device.trusted) {
                            OutlinedButton(
                                onClick = {
                                    perform {
                                        NativeCore.call("removeTrustedDevice", JSONObject().put("deviceId", device.id))
                                        notify("Removed ${device.name}")
                                    }
                                },
                                enabled = !busy,
                                contentPadding = PaddingValues(horizontal = 14.dp, vertical = 8.dp),
                            ) { Text("Remove", fontSize = 12.5.sp) }
                        } else {
                            Button(
                                onClick = {
                                    code = ""
                                    dialogDevice = device
                                },
                                enabled = !busy,
                                shape = RoundedCornerShape(50),
                                contentPadding = PaddingValues(horizontal = 16.dp, vertical = 8.dp),
                            ) { Text("Pair", fontSize = 12.5.sp) }
                        }
                    }
                }
            }
        }
        if (trusted.isNotEmpty()) {
            item { SectionTitle("Trusted devices") }
            items(trusted, key = { "trusted-${it.first}" }) { (id, name, platform) ->
                Card(
                    shape = RoundedCornerShape(20.dp),
                    colors = CardDefaults.cardColors(containerColor = Color.White),
                    border = BorderStroke(1.dp, BorderLine),
                ) {
                    Row(
                        modifier = Modifier.fillMaxWidth().padding(14.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Column(Modifier.weight(1f)) {
                            Text(name, fontSize = 14.sp, fontWeight = FontWeight.SemiBold, color = Ink)
                            Text("${platformLabel(platform)} · paired", fontSize = 11.5.sp, color = Muted)
                        }
                        OutlinedButton(
                            onClick = {
                                perform {
                                    NativeCore.call("removeTrustedDevice", JSONObject().put("deviceId", id))
                                    notify("Removed $name")
                                }
                            },
                            enabled = !busy,
                            contentPadding = PaddingValues(horizontal = 14.dp, vertical = 8.dp),
                        ) { Text("Remove", fontSize = 12.5.sp) }
                    }
                }
            }
        }
    }

    dialogDevice?.let { target ->
        AlertDialog(
            onDismissRequest = { if (!busy) dialogDevice = null },
            title = { Text("Pair with ${target.name}") },
            text = {
                Column {
                    Text("Enter the 8-character pairing code shown on ${target.name}.", fontSize = 12.5.sp, color = Muted)
                    Spacer(Modifier.height(8.dp))
                    OutlinedTextField(
                        value = code,
                        onValueChange = { code = it.uppercase(Locale.US).take(9) },
                        label = { Text("Pairing code") },
                        singleLine = true,
                        enabled = !busy,
                    )
                }
            },
            confirmButton = {
                TextButton(
                    enabled = !busy && code.replace("-", "").replace(" ", "").length == 8,
                    onClick = {
                        perform {
                            val device = NativeCore.call(
                                "pairWithDevice",
                                JSONObject().put("deviceId", target.id).put("code", code),
                            )
                            dialogDevice = null
                            code = ""
                            notify("Paired with ${device?.optString("name") ?: target.name}")
                        }
                    },
                ) { Text("Pair") }
            },
            dismissButton = {
                TextButton(onClick = { dialogDevice = null }, enabled = !busy) { Text("Cancel") }
            },
        )
    }
}

private fun parseTrusted(snapshot: JSONObject?): List<Triple<String, String, String>> {
    val array = snapshot?.optJSONArray("trustedDevices") ?: return emptyList()
    return (0 until array.length()).mapNotNull { index ->
        val item = array.optJSONObject(index) ?: return@mapNotNull null
        val id = item.optString("deviceId")
        if (id.isBlank()) null else Triple(id, item.optString("name"), item.optString("platform"))
    }
}

private fun defaultDeviceName(): String {
    val model = Build.MODEL.trim()
    val friendly = if (model.startsWith("Android", ignoreCase = true)) model else "Android $model"
    return friendly.ifBlank { "Android device" }.take(48)
}

private fun JSONObject.stringArray(name: String): List<String> {
    val array = optJSONArray(name) ?: return emptyList()
    return (0 until array.length()).mapNotNull { index -> array.optString(index).takeIf { it.isNotBlank() } }
}

private fun parseDevices(snapshot: JSONObject?): List<DeviceItem> {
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

private fun parseIncoming(snapshot: JSONObject?): List<IncomingItem> {
    val array = snapshot?.optJSONArray("incomingRequests") ?: return emptyList()
    return (0 until array.length()).mapNotNull { index ->
        val item = array.optJSONObject(index) ?: return@mapNotNull null
        val from = item.optJSONObject("from") ?: JSONObject()
        val itemsArray = item.optJSONArray("items") ?: JSONArray()
        val names = (0 until itemsArray.length()).mapNotNull { itemIndex ->
            itemsArray.optJSONObject(itemIndex)?.optString("name")?.takeIf { it.isNotBlank() }
        }
        IncomingItem(
            id = item.optString("id"),
            fromName = from.optString("name"),
            fromPlatform = from.optString("platform"),
            items = names,
            totalBytes = item.optLong("totalBytes", 0),
            totalFiles = item.optInt("totalFiles", 0),
        )
    }.filter { it.id.isNotEmpty() }
}

private fun parseTransfers(snapshot: JSONObject?): List<TransferItem> {
    val array = snapshot?.optJSONArray("transfers") ?: return emptyList()
    return (0 until array.length()).mapNotNull { index ->
        val item = array.optJSONObject(index) ?: return@mapNotNull null
        val peer = item.optJSONObject("peer") ?: JSONObject()
        val itemsArray = item.optJSONArray("items") ?: JSONArray()
        val names = (0 until itemsArray.length()).mapNotNull { itemIndex ->
            itemsArray.optJSONObject(itemIndex)?.optString("name")?.takeIf { it.isNotBlank() }
        }
        val title = when {
            names.isEmpty() -> "Transfer"
            names.size == 1 -> names[0]
            else -> "${names[0]} + ${names.size - 1} more"
        }
        TransferItem(
            id = item.optString("id"),
            direction = item.optString("direction"),
            peerName = peer.optString("name"),
            status = item.optString("status"),
            message = item.optString("message").takeIf { it.isNotBlank() && !item.isNull("message") },
            route = item.optString("route", "lan"),
            canResume = item.optBoolean("canResume", false),
            pausedBy = item.optString("pausedBy").takeIf { it.isNotBlank() && !item.isNull("pausedBy") },
            totalBytes = item.optLong("totalBytes", 0),
            transferredBytes = item.optLong("transferredBytes", 0),
            completedFiles = item.optInt("completedFiles", 0),
            totalFiles = item.optInt("totalFiles", 0),
            speed = item.optLong("speedBytesPerSec", 0),
            itemsTitle = title,
        )
    }.filter { it.id.isNotEmpty() }
}

private fun statusLabel(transfer: TransferItem): String = when (transfer.status) {
    "connecting" -> "Connecting"
    "waitingForApproval" -> "Awaiting approval"
    "transferring" -> if (transfer.direction == "receive") "Receiving" else "Sending"
    "paused" -> if (transfer.pausedBy == "remote") "Paused by peer" else "Paused"
    "verifying" -> "Verifying"
    "completed" -> "Completed"
    "failed" -> "Failed"
    "rejected" -> "Declined"
    "canceled" -> "Canceled"
    else -> transfer.status
}

private fun platformLabel(platform: String): String = when (platform.lowercase(Locale.US)) {
    "windows" -> "Windows"
    "android" -> "Android"
    "macos" -> "macOS"
    "linux" -> "Linux"
    "ios" -> "iOS"
    else -> platform.replaceFirstChar { it.uppercase(Locale.US) }.ifBlank { "Device" }
}

private fun formatBytes(bytes: Long): String {
    if (bytes < 1024) return "$bytes B"
    val units = arrayOf("KB", "MB", "GB", "TB")
    var value = bytes.toDouble()
    var unit = -1
    while (value >= 1024.0 && unit < units.lastIndex) {
        value /= 1024.0
        unit += 1
    }
    return if (value >= 100) "%.0f %s".format(Locale.US, value, units[unit])
    else if (value >= 10) "%.1f %s".format(Locale.US, value, units[unit])
    else "%.2f %s".format(Locale.US, value, units[unit])
}

private fun copyToOutbox(context: Context, uri: Uri): File {
    val resolver = context.contentResolver
    var name = "shared-file"
    resolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { cursor ->
        if (cursor.moveToFirst()) {
            val index = cursor.getColumnIndex(OpenableColumns.DISPLAY_NAME)
            if (index >= 0) cursor.getString(index)?.let { name = it }
        }
    }
    val safeName = name
        .replace(Regex("[\\\\/:*?\"<>|\\p{Cntrl}]"), "_")
        .trim()
        .take(120)
        .ifBlank { "shared-file" }
    val outbox = File(context.cacheDir, "outbox").apply { mkdirs() }
    val target = File(outbox, "${System.currentTimeMillis()}-$safeName")
    val input = resolver.openInputStream(uri) ?: throw IllegalStateException("Couldn't read that file.")
    input.use { source -> target.outputStream().use { sink -> source.copyTo(sink) } }
    return target
}
