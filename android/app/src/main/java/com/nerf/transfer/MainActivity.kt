package com.nerf.transfer

import android.app.Activity
import android.content.ClipData
import android.content.ClipboardManager
import android.content.ContentResolver
import android.content.Context
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.provider.DocumentsContract
import android.provider.OpenableColumns
import android.webkit.MimeTypeMap
import androidx.activity.ComponentActivity
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.DrawerState
import androidx.compose.material3.DrawerValue
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalDrawerSheet
import androidx.compose.material3.ModalNavigationDrawer
import androidx.compose.material3.Scaffold
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Text
import androidx.compose.material3.rememberDrawerState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.DialogWindowProvider
import androidx.core.view.WindowCompat
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale

class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        val store = KeystoreSecretStore(applicationContext)
        androidx.core.content.ContextCompat.startForegroundService(
            this,
            android.content.Intent(this, NerfForegroundService::class.java),
        )
        setContent {
            NerfApp(store)
        }
    }
}

@Composable
private fun NerfApp(store: KeystoreSecretStore) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val snackbar = remember { SnackbarHostState() }
    val drawerState = rememberDrawerState(initialValue = DrawerValue.Closed)

    var bootstrap by remember { mutableStateOf<JSONObject?>(null) }
    var snapshot by remember { mutableStateOf<JSONObject?>(null) }
    var savedFiles by remember { mutableStateOf<List<SavedFileItem>>(emptyList()) }
    var error by remember { mutableStateOf<String?>(null) }
    var busy by remember { mutableStateOf(false) }
    var screen by remember { mutableStateOf(AppScreen.Home) }
    var staged by remember { mutableStateOf<List<StagedFile>>(emptyList()) }
    var selectedDeviceId by remember { mutableStateOf<String?>(null) }
    var pickerMode by remember { mutableStateOf("send") }
    var updateState by remember { mutableStateOf(UpdateUiState()) }

    val appDataDir = remember { File(context.filesDir, "nerf").absolutePath }
    val downloadDir = remember {
        File(context.getExternalFilesDir(null) ?: context.filesDir, "Downloads/Nerf")
            .apply { mkdirs() }
            .absolutePath
    }

    fun notify(message: String) {
        scope.launch { snackbar.showSnackbar(message) }
    }

    fun perform(block: suspend () -> Unit) {
        if (busy) return
        scope.launch {
            busy = true
            error = null
            try {
                block()
            } catch (cancel: CancellationException) {
                throw cancel
            } catch (cause: Throwable) {
                val message = cause.message?.takeIf { it.isNotBlank() } ?: "Nerf couldn't complete that request."
                error = message
                scope.launch { snackbar.showSnackbar(message) }
            } finally {
                busy = false
            }
        }
    }

    fun navigate(destination: AppScreen) {
        screen = destination
        scope.launch { drawerState.close() }
    }

    val copyText: (String, String) -> Unit = { label, value ->
        val manager = context.getSystemService(Context.CLIPBOARD_SERVICE) as ClipboardManager
        manager.setPrimaryClip(ClipData.newPlainText(label, value))
        notify("$label copied")
    }

    val updateSettings: suspend (JSONObject) -> Unit = { patch ->
        val updated = callNative("updateSettings", patch) ?: throw IllegalStateException("Settings didn't save.")
        if (patch.has("updates")) updateState = UpdateUiState()
        val current = bootstrap
        if (current != null) {
            val copy = JSONObject(current.toString())
            copy.put("settings", updated)
            bootstrap = copy
        }
    }

    fun checkForUpdate() {
        if (updateState.checking || updateState.downloading || updateState.verifying) return
        val feed = bootstrap?.optJSONObject("settings")?.optJSONObject("updates")?.optText("feedUrl")?.takeIf { it.isNotBlank() }
        if (feed == null) {
            notify("Add and save an update feed URL first.")
            return
        }
        val current = androidVersionName(context)
        updateState = UpdateUiState(checking = true)
        scope.launch {
            val result = runCatching { withContext(Dispatchers.IO) { fetchAndroidUpdate(feed, current) } }
            result.onSuccess { info ->
                updateState = if (info != null) {
                    UpdateUiState(info = info)
                } else {
                    UpdateUiState(message = "Nerf $current is up to date.")
                }
            }.onFailure { cause ->
                updateState = UpdateUiState(error = cause.message?.takeIf { it.isNotBlank() } ?: "Couldn't check the update feed.")
            }
        }
    }

    fun installUpdate() {
        val info = updateState.info ?: return
        if (updateState.downloading || updateState.verifying) return
        val existing = updateState.verifiedApkPath?.let { File(it) }?.takeIf { it.isFile }
        if (existing != null) {
            val launched = runCatching { launchUpdateInstaller(context, existing) }.getOrDefault(false)
            updateState = updateState.copy(
                message = if (launched) "Opening Android's installer..." else "Allow Nerf to install unknown apps in Settings, then tap Install update again.",
                error = null,
            )
            if (!launched) notify("Allow installs from Nerf, then tap Install update again.")
            return
        }
        updateState = updateState.copy(
            downloading = true,
            verifying = false,
            downloaded = 0L,
            total = info.size,
            verifiedApkPath = null,
            message = null,
            error = null,
        )
        scope.launch {
            try {
                val apk = withContext(Dispatchers.IO) {
                    downloadUpdateApk(context, info) { downloaded, total ->
                        scope.launch { updateState = updateState.copy(downloaded = downloaded, total = total ?: info.size) }
                    }
                }
                updateState = updateState.copy(downloading = false, verifying = true)
                withContext(Dispatchers.IO) { verifyUpdateApk(context, apk, info) }
                updateState = updateState.copy(verifying = false, verifiedApkPath = apk.absolutePath)
                val launched = withContext(Dispatchers.Main) { launchUpdateInstaller(context, apk) }
                updateState = updateState.copy(
                    message = if (launched) {
                        "Update verified. Finish the install in Android's installer."
                    } else {
                        "Update verified. Allow Nerf to install unknown apps in Settings, then tap Install update again."
                    },
                )
                if (!launched) notify("Allow installs from Nerf, then tap Install update again.")
            } catch (cancel: CancellationException) {
                throw cancel
            } catch (cause: Throwable) {
                updateState = updateState.copy(
                    downloading = false,
                    verifying = false,
                    error = cause.message?.takeIf { it.isNotBlank() } ?: "The update couldn't be installed.",
                )
            }
        }
    }

    // ---- Core boot + snapshot polling -------------------------------------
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
        withContext(Dispatchers.IO) { cleanupOldOutbox(context) }
        while (isActive) {
            snapshot = withContext(Dispatchers.IO) {
                runCatching { NativeCore.call("snapshot") }.getOrNull()
            }
            val folder = bootstrap?.optJSONObject("settings")?.optString("downloadDir").orEmpty().ifBlank { downloadDir }
            savedFiles = withContext(Dispatchers.IO) {
                runCatching {
                    File(folder).listFiles()
                        ?.filter { it.isFile && !it.name.startsWith(".") }
                        ?.sortedByDescending { it.lastModified() }
                        ?.map { SavedFileItem(it.name, it.length()) }
                        ?: emptyList()
                }.getOrDefault(emptyList())
            }
            delay(500)
        }
    }

    // ---- Document picker: Send staging and Internet invitations -----------
    val picker = rememberLauncherForActivityResult(ActivityResultContracts.OpenMultipleDocuments()) { uris: List<Uri> ->
        if (uris.isNotEmpty()) {
            val mode = pickerMode
            perform {
                val copied = withContext(Dispatchers.IO) {
                    uris.mapNotNull { uri -> runCatching { stageDocument(context, uri) }.getOrNull() }
                }
                if (copied.isEmpty()) throw IllegalStateException("Nerf couldn't read the selected file.")
                if (mode == "internet") {
                    callNative(
                        "createInternetInvite",
                        JSONObject().put("paths", JSONArray(copied.map { it.path })),
                    )
                    notify("Invitation ready — send the code to the other device")
                    navigate(AppScreen.Internet)
                } else {
                    staged = staged + copied
                    notify("${pluralize(copied.size, "file")} staged")
                }
            }
        }
    }

    val mediaPicker = rememberLauncherForActivityResult(ActivityResultContracts.PickMultipleVisualMedia(20)) { uris: List<Uri> ->
        if (uris.isNotEmpty()) {
            perform {
                val copied = withContext(Dispatchers.IO) {
                    uris.mapNotNull { uri -> runCatching { stageDocument(context, uri) }.getOrNull() }
                }
                if (copied.isEmpty()) throw IllegalStateException("Nerf couldn't read the selected media.")
                staged = staged + copied
                notify("${pluralize(copied.size, "media item")} staged")
            }
        }
    }

    val folderPicker = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocumentTree()) { uri: Uri? ->
        if (uri != null) {
            perform {
                val folder = withContext(Dispatchers.IO) { stageTree(context, uri) }
                staged = staged + folder
                notify("Folder \"${folder.displayName}\" staged")
            }
        }
    }

    fun addMedia() {
        mediaPicker.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageAndVideo))
    }

    fun addFolder() {
        folderPicker.launch(null)
    }

    fun addFilesForSend() {
        pickerMode = "send"
        picker.launch(arrayOf("*/*"))
    }

    fun addFilesForInternet() {
        pickerMode = "internet"
        picker.launch(arrayOf("*/*"))
    }

    fun addTextSnippet(raw: String, label: String = "Text") {
        val text = raw.trimEnd()
        if (text.isBlank()) {
            notify("There's no text to send.")
            return
        }
        perform {
            val file = withContext(Dispatchers.IO) { stageTextFile(context, label, text) }
            staged = staged + file
            notify("${file.displayName} staged")
        }
    }

    fun pasteClipboardText() {
        val text = readClipboardText(context)
        if (text == null) {
            notify("Clipboard doesn't contain text.")
            return
        }
        addTextSnippet(text, "Pasted text")
    }

    fun addInstalledApp(app: InstalledApp) {
        perform {
            val file = withContext(Dispatchers.IO) { stageAppApk(context, app) }
            staged = staged + file
            notify("${file.displayName} staged")
        }
    }

    fun removeStaged(file: StagedFile) {
        staged = staged.filterNot { it.path == file.path }
        runCatching { File(file.path).deleteRecursively() }
    }

    fun clearStaged() {
        staged.forEach { runCatching { File(it.path).deleteRecursively() } }
        staged = emptyList()
    }

    // ---- Derived state ----------------------------------------------------
    val app = bootstrap?.optJSONObject("app")
    val settings = bootstrap?.optJSONObject("settings")
    val engine = snapshot ?: bootstrap?.optJSONObject("engine")
    val devices = remember(snapshot) { parseDevices(snapshot) }
    val incoming = remember(snapshot) { parseIncoming(snapshot) }
    val transfers = remember(snapshot) { parseTransfers(snapshot) }
    val history = remember(snapshot) { parseHistory(snapshot) }
    val trusted = remember(snapshot) { parseTrusted(snapshot) }
    val internet = snapshot?.optJSONObject("internet")
    val outgoing = internet?.optJSONObject("outgoing")?.takeIf { !internet.isNull("outgoing") }
    val joining = internet?.optJSONObject("joining")?.takeIf { !internet.isNull("joining") }
    val resumableInternet = transfers.filter {
        it.route == "internet" && it.direction == "send" && it.status == "failed" && it.canResume
    }
    val version = app?.optString("version") ?: "1.0.0"

    // ---- Theme: follows the shared appearance settings --------------------
    val appearance = settings?.optJSONObject("appearance")
    val themePref = appearance?.optString("theme") ?: "system"
    val accentKey = appearance?.optString("accent") ?: "blue"
    val systemDark = isSystemInDarkTheme()
    val dark = when (themePref) {
        "dark" -> true
        "light" -> false
        else -> systemDark
    }
    val reduceMotion = appearance?.optBoolean("reduceMotion", false) ?: false
    val palette = remember(dark, accentKey) { nerfPalette(dark, accentKey) }

    val view = LocalView.current
    LaunchedEffect(palette.isDark) {
        val activity = context as? ComponentActivity ?: return@LaunchedEffect
        val transparent = android.graphics.Color.TRANSPARENT
        val style = if (palette.isDark) {
            androidx.activity.SystemBarStyle.dark(transparent)
        } else {
            androidx.activity.SystemBarStyle.light(transparent, transparent)
        }
        activity.enableEdgeToEdge(statusBarStyle = style, navigationBarStyle = style)
        val window = activity.window
        val controller = WindowCompat.getInsetsController(window, window.decorView)
        controller.isAppearanceLightStatusBars = !palette.isDark
        controller.isAppearanceLightNavigationBars = !palette.isDark
    }

    BackHandler(enabled = drawerState.isOpen) {
        scope.launch { drawerState.close() }
    }
    BackHandler(enabled = !drawerState.isOpen && screen != AppScreen.Home) {
        screen = AppScreen.Home
    }

    fun sendStaged() {
        val deviceId = selectedDeviceId ?: return
        if (staged.isEmpty()) return
        val count = staged.size
        val recipient = devices.firstOrNull { it.id == deviceId }?.name ?: "recipient"
        val paths = JSONArray(staged.map { it.path })
        perform {
            callNative("sendFiles", JSONObject().put("deviceId", deviceId).put("paths", paths))
            // Keep the staged copies in private storage: the core reads them while the transfer runs.
            // They are removed by the outbox pruner after a week (or immediately when removed before sending).
            staged = emptyList()
            notify("Sending $count ${if (count == 1) "item" else "items"} to $recipient…")
            navigate(AppScreen.Transfers)
        }
    }

    CompositionLocalProvider(
        LocalNerfColors provides palette,
        LocalNerfReduceMotion provides reduceMotion,
    ) {
        MaterialTheme(colorScheme = palette.toMaterialColorScheme()) {
            ModalNavigationDrawer(
                drawerState = drawerState,
                scrimColor = Color.Black.copy(alpha = 0.32f),
                drawerContent = {
                    ModalDrawerSheet(
                        drawerState = drawerState,
                        modifier = Modifier.width(296.dp),
                        drawerShape = RoundedCornerShape(topEnd = 24.dp, bottomEnd = 24.dp),
                        drawerContainerColor = palette.bg,
                        drawerContentColor = palette.ink,
                        windowInsets = androidx.compose.foundation.layout.WindowInsets(0, 0, 0, 0),
                    ) {
                        NerfDrawer(
                            current = screen,
                            deviceName = settings?.optString("deviceName") ?: "Android device",
                            version = version,
                            incomingCount = incoming.size,
                            activeCount = transfers.count { !isTerminal(it.status) },
                            onSelect = { item -> navigate(item) },
                            onDeviceFooter = { navigate(AppScreen.Settings) },
                        )
                    }
                },
            ) {
                Scaffold(
                    containerColor = palette.bg,
                    contentWindowInsets = androidx.compose.foundation.layout.WindowInsets(0, 0, 0, 0),
                    topBar = {
                        NerfTopBar(
                            version = version,
                            onMenu = { scope.launch { drawerState.open() } },
                        )
                    },
                    snackbarHost = {
                        Box(Modifier.navigationBarsPadding()) {
                            NerfSnackbar(snackbar)
                        }
                    },
                ) { padding ->
                    Column(
                        modifier = Modifier
                            .fillMaxSize()
                            .padding(padding)
                            .navigationBarsPadding(),
                    ) {
                        if (error != null) {
                            ErrorBanner(message = error.orEmpty(), onDismiss = { error = null })
                        }
                        Box(Modifier.weight(1f).fillMaxWidth()) {
                            when {
                                bootstrap == null && error == null -> LoadingScreen()
                                bootstrap == null -> CrashScreen(error.orEmpty())
                                else -> when (screen) {
                                    AppScreen.Home -> HomeScreen(
                                        bootstrap = bootstrap,
                                        engine = engine,
                                        devices = devices,
                                        incoming = incoming,
                                        history = history,
                                        onNavigate = { navigate(it) },
                                        onSendTo = { deviceId ->
                                            selectedDeviceId = deviceId
                                            navigate(AppScreen.Send)
                                        },
                                        onCopy = copyText,
                                        onOpenSettings = {
                                            navigate(AppScreen.Settings)
                                        },
                                    )
                                    AppScreen.Send -> SendScreen(
                                        devices = devices,
                                        staged = staged,
                                        selectedDeviceId = selectedDeviceId,
                                        busy = busy,
                                        onSelectDevice = { selectedDeviceId = it },
                                        onAddFiles = { addFilesForSend() },
                                        onPickMedia = { addMedia() },
                                        onPickFolder = { addFolder() },
                                        onPasteClipboard = { pasteClipboardText() },
                                        onStageText = { addTextSnippet(it, "Text") },
                                        onStageApp = { addInstalledApp(it) },
                                        onRemoveStaged = { removeStaged(it) },
                                        onClearStaged = { clearStaged() },
                                        notify = { notify(it) },
                                        onSend = { sendStaged() },
                                    )
                                    AppScreen.Internet -> InternetScreen(
                                        outgoing = outgoing,
                                        joining = joining,
                                        resumable = resumableInternet,
                                        busy = busy,
                                        perform = { block -> perform(block) },
                                        onPickFiles = { addFilesForInternet() },
                                        onCopy = copyText,
                                        notify = { notify(it) },
                                    )
                                    AppScreen.Receive -> ReceiveScreen(
                                        incoming = incoming,
                                        files = savedFiles,
                                        downloadDir = settings?.optString("downloadDir").orEmpty().ifBlank { downloadDir },
                                        engine = engine,
                                        busy = busy,
                                        perform = { block -> perform(block) },
                                        notify = { notify(it) },
                                        onOpenSettings = { navigate(AppScreen.Settings) },
                                    )
                                    AppScreen.Transfers -> TransfersScreen(
                                        transfers = transfers,
                                        busy = busy,
                                        perform = { block -> perform(block) },
                                        notify = { notify(it) },
                                        onSendFiles = { navigate(AppScreen.Send) },
                                        onResumeViaInvite = { transfer ->
                                            perform {
                                                callNative(
                                                    "createInternetResumeInvite",
                                                    JSONObject().put("transferId", transfer.id),
                                                )
                                                notify("Resume invitation ready")
                                                navigate(AppScreen.Internet)
                                            }
                                        },
                                    )
                                    AppScreen.History -> HistoryScreen(
                                        history = history,
                                        onSendAgain = { record ->
                                            perform {
                                                val copied = withContext(Dispatchers.IO) {
                                                    record.sourcePaths
                                                        .map { File(it) }
                                                        .filter { it.isFile }
                                                        .mapNotNull { source -> runCatching { stageLocal(context, source) }.getOrNull() }
                                                }
                                                if (copied.isEmpty()) {
                                                    notify("The original files are no longer on this phone.")
                                                } else {
                                                    staged = (staged + copied).distinctBy { it.path }
                                                    selectedDeviceId = devices.firstOrNull { it.id == record.peerId }?.id
                                                    notify("${pluralize(copied.size, "item")} staged from history")
                                                    navigate(AppScreen.Send)
                                                }
                                            }
                                        },
                                        onSendFiles = { navigate(AppScreen.Send) },
                                    )
                                    AppScreen.Settings -> SettingsScreen(
                                        bootstrap = bootstrap,
                                        snapshot = snapshot,
                                        devices = devices,
                                        trusted = trusted,
                                        busy = busy,
                                        perform = { block -> perform(block) },
                                        onUpdateSettings = updateSettings,
                                        onCopy = copyText,
                                        notify = { notify(it) },
                                        updateState = updateState,
                                        onCheckUpdate = { checkForUpdate() },
                                        onInstallUpdate = { installUpdate() },
                                    )
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun LoadingScreen() {
    val colors = LocalNerfColors.current
    Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
        Column(horizontalAlignment = Alignment.CenterHorizontally) {
            OrbitArt(size = 104.dp)
            Spacer(Modifier.height(18.dp))
            Row(verticalAlignment = Alignment.CenterVertically) {
                CircularProgressIndicator(
                    modifier = Modifier.size(17.dp),
                    color = colors.accentSolid,
                    strokeWidth = 2.dp,
                )
                Spacer(Modifier.width(10.dp))
                Text("Starting Nerf's core…", fontSize = 13.sp, color = colors.muted)
            }
        }
    }
}

@Composable
private fun CrashScreen(message: String) {
    Box(Modifier.fillMaxSize().padding(16.dp), contentAlignment = Alignment.Center) {
        EmptyStateCard(
            title = "Nerf couldn't start its core",
            body = message + " Close and reopen the app to try again.",
            icon = NerfIcon.Info,
        )
    }
}

private fun defaultDeviceName(): String {
    val model = Build.MODEL.trim()
    val friendly = if (model.startsWith("Android", ignoreCase = true)) model else "Android $model"
    return friendly.ifBlank { "Android device" }.take(48)
}

private fun outboxDir(context: Context): File = File(context.filesDir, "outbox").apply { mkdirs() }

/** Remove abandoned staged copies older than a week (and legacy cache staging from older builds). */
private fun cleanupOldOutbox(context: Context) {
    runCatching { File(context.cacheDir, "outbox").deleteRecursively() }
    val cutoff = System.currentTimeMillis() - 7L * 24L * 60L * 60L * 1000L
    val outbox = outboxDir(context)
    outbox.listFiles()?.forEach { entry ->
        if (entry.lastModified() < cutoff) runCatching { entry.deleteRecursively() }
    }
}

private fun newStageFolder(context: Context): File {
    // A unique folder per staged item keeps its original (or generated) file name as the basename,
    // so the receiving device sees the correct name and multiple picks never collide.
    return File(outboxDir(context), "stage-${System.nanoTime()}").apply { mkdirs() }
}

private fun timestampLabel(): String = SimpleDateFormat("yyyy-MM-dd HH-mm", Locale.US).format(Date())

private fun extensionForMime(mime: String?): String {
    return when (mime?.lowercase(Locale.US)) {
        "image/jpeg" -> "jpg"
        "image/png" -> "png"
        "image/gif" -> "gif"
        "image/webp" -> "webp"
        "image/heic" -> "heic"
        "image/heif" -> "heif"
        "video/mp4" -> "mp4"
        "video/webm" -> "webm"
        "video/quicktime" -> "mov"
        "video/3gpp" -> "3gp"
        "text/plain" -> "txt"
        else -> MimeTypeMap.getSingleton().getExtensionFromMimeType(mime ?: "") ?: ""
    }
}

private fun kindForMime(mime: String?): String = when {
    mime?.startsWith("image/") == true -> "image"
    mime?.startsWith("video/") == true -> "video"
    else -> "file"
}

private fun defaultDocumentName(mime: String?, kind: String): String {
    val base = when (kind) {
        "image" -> "Photo"
        "video" -> "Video"
        else -> "File"
    }
    val ext = extensionForMime(mime)
    return "$base ${timestampLabel()}" + if (ext.isNotBlank()) ".$ext" else ""
}

private fun displayNameFor(context: Context, uri: Uri): String {
    var name = ""
    runCatching {
        context.contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { cursor ->
            if (cursor.moveToFirst()) {
                val index = cursor.getColumnIndex(OpenableColumns.DISPLAY_NAME)
                if (index >= 0) cursor.getString(index)?.let { name = it }
            }
        }
    }
    return name
}

private fun safeFileName(name: String): String = name
    .replace(Regex("[\\\\/:*?\"<>|\\p{Cntrl}]"), "_")
    .trim()
    .take(120)
    .ifBlank { "shared-file" }

private fun stageDocument(context: Context, uri: Uri): StagedFile {
    val mime = runCatching { context.contentResolver.getType(uri) }.getOrNull()
    val kind = kindForMime(mime)
    var displayName = displayNameFor(context, uri).ifBlank { defaultDocumentName(mime, kind) }
    if (!displayName.contains('.') && (kind == "image" || kind == "video")) {
        val ext = extensionForMime(mime)
        if (ext.isNotBlank()) displayName = "$displayName.$ext"
    }
    val folder = newStageFolder(context)
    val target = File(folder, safeFileName(displayName))
    val input = context.contentResolver.openInputStream(uri) ?: throw IllegalStateException("Couldn't read that file.")
    input.use { source -> target.outputStream().use { sink -> source.copyTo(sink) } }
    return StagedFile(displayName = displayName, size = target.length(), path = target.absolutePath, kind = kind)
}

private fun stageLocal(context: Context, source: File): StagedFile {
    val folder = newStageFolder(context)
    if (source.isDirectory) {
        val target = File(folder, safeFileName(source.name))
        source.copyRecursively(target, overwrite = true)
        var total = 0L
        target.walkTopDown().forEach { if (it.isFile) total += it.length() }
        return StagedFile(displayName = source.name, size = total, path = target.absolutePath, kind = "folder")
    }
    val target = File(folder, safeFileName(source.name))
    source.copyTo(target, overwrite = false)
    val kind = when (source.extension.lowercase(Locale.US)) {
        "jpg", "jpeg", "png", "gif", "webp", "heic", "heif" -> "image"
        "mp4", "webm", "mov", "mkv", "3gp" -> "video"
        "apk" -> "app"
        "txt" -> "text"
        else -> "file"
    }
    return StagedFile(displayName = source.name, size = target.length(), path = target.absolutePath, kind = kind)
}

private fun stageTextFile(context: Context, label: String, text: String): StagedFile {
    val folder = newStageFolder(context)
    val base = safeFileName(label.ifBlank { "Text" })
    var fileName = "$base ${timestampLabel()}.txt"
    var target = File(folder, fileName)
    var counter = 1
    while (target.exists()) {
        fileName = "$base ${timestampLabel()} ($counter).txt"
        target = File(folder, fileName)
        counter += 1
    }
    val bytes = text.toByteArray(Charsets.UTF_8)
    target.writeBytes(bytes)
    return StagedFile(displayName = fileName, size = bytes.size.toLong(), path = target.absolutePath, kind = "text")
}

private fun stageAppApk(context: Context, app: InstalledApp): StagedFile {
    val pm = context.packageManager
    val info = pm.getApplicationInfo(app.packageName, 0)
    val sourcePath = info.sourceDir ?: throw IllegalStateException("Nerf couldn't locate ${app.label}'s APK on this phone.")
    val source = File(sourcePath)
    if (!source.isFile) throw IllegalStateException("Nerf couldn't read ${app.label}'s APK on this phone.")
    val version = app.versionName.ifBlank {
        runCatching { pm.getPackageInfo(app.packageName, 0).versionName }.getOrNull().orEmpty()
    }
    val base = if (version.isNotBlank()) "${app.label}-$version" else app.label
    val safe = safeFileName(base)
    val fileName = if (safe.endsWith(".apk", ignoreCase = true)) safe else "$safe.apk"
    val folder = newStageFolder(context)
    val target = File(folder, fileName)
    source.inputStream().use { input -> target.outputStream().use { sink -> input.copyTo(sink) } }
    return StagedFile(displayName = fileName, size = target.length(), path = target.absolutePath, kind = "app")
}

private fun documentDisplayName(resolver: ContentResolver, uri: Uri): String? {
    return resolver.query(uri, arrayOf(DocumentsContract.Document.COLUMN_DISPLAY_NAME), null, null, null)?.use { cursor ->
        if (cursor.moveToFirst()) cursor.getString(0) else null
    }
}

private fun stageTree(context: Context, treeUri: Uri): StagedFile {
    val resolver = context.contentResolver
    val rootDocId = DocumentsContract.getTreeDocumentId(treeUri)
    val rootDocUri = DocumentsContract.buildDocumentUriUsingTree(treeUri, rootDocId)
    val rootName = documentDisplayName(resolver, rootDocUri) ?: "Folder"
    val folder = newStageFolder(context)
    val destRoot = File(folder, safeFileName(rootName)).apply { mkdirs() }
    copyDocumentTree(resolver, treeUri, rootDocId, destRoot)
    var total = 0L
    destRoot.walkTopDown().forEach { if (it.isFile) total += it.length() }
    return StagedFile(displayName = rootName, size = total, path = destRoot.absolutePath, kind = "folder")
}

private fun copyDocumentTree(resolver: ContentResolver, treeUri: Uri, parentDocId: String, dest: File) {
    val childrenUri = DocumentsContract.buildChildDocumentsUriUsingTree(treeUri, parentDocId)
    val projection = arrayOf(
        DocumentsContract.Document.COLUMN_DOCUMENT_ID,
        DocumentsContract.Document.COLUMN_DISPLAY_NAME,
        DocumentsContract.Document.COLUMN_MIME_TYPE,
    )
    resolver.query(childrenUri, projection, null, null, null)?.use { cursor ->
        while (cursor.moveToNext()) {
            val docId = cursor.getString(0) ?: continue
            val name = safeFileName(cursor.getString(1) ?: "item")
            val mime = cursor.getString(2)
            val childUri = DocumentsContract.buildDocumentUriUsingTree(treeUri, docId)
            if (mime == DocumentsContract.Document.MIME_TYPE_DIR) {
                val sub = File(dest, name).apply { mkdirs() }
                copyDocumentTree(resolver, treeUri, docId, sub)
            } else {
                val out = File(dest, name)
                resolver.openInputStream(childUri)?.use { input -> out.outputStream().use { sink -> input.copyTo(sink) } }
            }
        }
    }
}
