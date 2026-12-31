package com.nerf.transfer

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import org.json.JSONObject
import java.util.Locale

@Composable
fun SettingsScreen(
    bootstrap: JSONObject?,
    snapshot: JSONObject?,
    devices: List<DeviceItem>,
    trusted: List<TrustedItem>,
    busy: Boolean,
    perform: (suspend () -> Unit) -> Unit,
    onUpdateSettings: suspend (JSONObject) -> Unit,
    onCopy: (String, String) -> Unit,
    notify: (String) -> Unit,
    updateState: UpdateUiState,
    onCheckUpdate: () -> Unit,
    onInstallUpdate: () -> Unit,
) {
    val colors = LocalNerfColors.current
    val context = LocalContext.current
    val installedVersion = remember { androidVersionName(context) }
    val app = bootstrap?.optJSONObject("app")
    val identity = bootstrap?.optJSONObject("identity")
    val settings = bootstrap?.optJSONObject("settings")
    val appearance = settings?.optJSONObject("appearance")
    val network = settings?.optJSONObject("network")
    val savedFeed = settings?.optJSONObject("updates")?.optText("feedUrl").orEmpty()
    var feedDraft by remember { mutableStateOf(savedFeed) }
    LaunchedEffect(savedFeed) { feedDraft = savedFeed }
    val normalizedFeed = feedDraft.trim()
    val feedDirty = normalizedFeed != savedFeed
    val updateBusy = updateState.checking || updateState.downloading || updateState.verifying

    val theme = appearance?.optString("theme") ?: "system"
    val accent = appearance?.optString("accent") ?: "blue"
    val reduceMotion = appearance?.optBoolean("reduceMotion", false) ?: false
    val discoveryEnabled = network?.optBoolean("discoveryEnabled", true) ?: true
    val tcpFallback = network?.optBoolean("tcpFallback", true) ?: true

    val savedName = settings?.optString("deviceName").orEmpty()
    var nameDraft by remember { mutableStateOf(savedName) }
    LaunchedEffect(savedName) { nameDraft = savedName }

    val normalizedName = nameDraft.trim().replace(Regex("\\s+"), " ")
    val nameError = when {
        normalizedName.isEmpty() -> "Enter a name for this phone."
        normalizedName.length > 48 -> "Use 48 characters or fewer."
        else -> null
    }
    val nameDirty = normalizedName != savedName

    val version = app?.optString("version") ?: "1.0.0"
    val platform = platformLabel(app?.optString("platform") ?: "android")
    val deviceId = identity?.optString("deviceId").orEmpty()
    val fingerprint = identity?.optString("fingerprint").orEmpty()
    val downloadDir = settings?.optString("downloadDir").orEmpty()
    val listenPort = snapshot?.optInt("listenPort", 0) ?: 0
    val pairingInvite = snapshot?.optJSONObject("pairingInvite")?.takeIf { !snapshot.isNull("pairingInvite") }
    val pairableDevices = devices.filter { !it.trusted }

    var pairTarget by remember { mutableStateOf<DeviceItem?>(null) }
    var pairCode by remember { mutableStateOf("") }

    fun updateAppearance(key: String, value: Any) {
        perform {
            onUpdateSettings(JSONObject().put("appearance", JSONObject().put(key, value)))
        }
    }

    fun updateNetwork(key: String, value: Boolean, toast: String? = null) {
        perform {
            onUpdateSettings(JSONObject().put("network", JSONObject().put(key, value)))
            if (toast != null) notify(toast)
        }
    }

    ScreenColumn {
        PageHeader(
            title = "Settings",
            subtitle = "Make Nerf feel at home on this phone. Changes are saved as you make them.",
        )

        // ---- Appearance ----------------------------------------------------
        SettingsGroup(title = "Appearance") {
            SettingRow(
                title = "Theme",
                description = "Choose how Nerf looks on this phone.",
                control = {
                    SegmentedControl(
                        options = listOf("system" to "System", "light" to "Light", "dark" to "Dark"),
                        selected = theme,
                        onSelect = { value -> if (value != theme) updateAppearance("theme", value) },
                        modifier = Modifier.fillMaxWidth(),
                    )
                },
            )
            GroupDivider()
            SettingRow(
                title = "Accent color",
                description = "Used for primary actions, selections, and highlights.",
                control = {
                    Row(horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                        ACCENT_SWATCHES.forEach { (key, color) ->
                            val selected = key == accent
                            Box(
                                modifier = Modifier
                                    .size(40.dp)
                                    .clip(CircleShape)
                                    .clickable(role = androidx.compose.ui.semantics.Role.RadioButton) {
                                        if (!selected) updateAppearance("accent", key)
                                    }
                                    .semantics { contentDescription = "${accentLabel(key)} accent" },
                                contentAlignment = Alignment.Center,
                            ) {
                                Box(
                                    modifier = Modifier
                                        .size(32.dp)
                                        .border(2.dp, if (selected) colors.ink else Color.Transparent, CircleShape),
                                    contentAlignment = Alignment.Center,
                                ) {
                                    Box(
                                        modifier = Modifier.size(24.dp).background(color, CircleShape),
                                        contentAlignment = Alignment.Center,
                                    ) {
                                        if (selected) {
                                            NerfIcon(NerfIcon.Check, Color.White, size = 12.dp, stroke = 2.8.dp)
                                        }
                                    }
                                }
                            }
                        }
                    }
                },
            )
            GroupDivider()
            ToggleRow(
                title = "Reduce motion",
                description = "Minimize transitions and animated effects across Nerf.",
                checked = reduceMotion,
                enabled = !busy,
                onCheckedChange = { checked -> updateAppearance("reduceMotion", checked) },
            )
        }

        Spacer(Modifier.height(24.dp))

        // ---- Network -------------------------------------------------------
        SettingsGroup(
            title = "Network",
            footer = "Direct LAN only. Nerf listens on UDP and TCP port $listenPort for nearby devices. Files travel only between the two devices — never through a relay or cloud service.",
        ) {
            ToggleRow(
                title = "Discover nearby devices",
                description = "Show this phone to Nerf devices on your Wi-Fi and find them for sending. Turning it off stops discovery; this phone stays ready for requests from devices that already know it.",
                checked = discoveryEnabled,
                enabled = !busy,
                onCheckedChange = { checked ->
                    updateNetwork(
                        "discoveryEnabled",
                        checked,
                        if (checked) "Nearby discovery is on" else "Nearby discovery is off",
                    )
                },
            )
            GroupDivider()
            ToggleRow(
                title = "Allow TCP fallback",
                description = "If QUIC over UDP is blocked on your network, connect directly over TLS/TCP instead. Both options are encrypted device-to-device connections.",
                checked = tcpFallback,
                enabled = !busy,
                onCheckedChange = { checked -> updateNetwork("tcpFallback", checked) },
            )
        }

        Spacer(Modifier.height(24.dp))

        // ---- Updates -------------------------------------------------------
        SettingsGroup(
            title = "Updates",
            footer = "Signed and hash-verified releases only. The update feed is a static latest.json that carries release notes and the APK URL. Nerf checks the APK's SHA-256 plus its package name, version and signing certificate against this install before Android's installer opens. The feed never receives your files.",
        ) {
            SettingRow(
                title = "Update feed URL",
                description = "HTTPS address of your published latest.json. Plain HTTP is accepted only on loopback for local testing.",
            ) {
                Column(Modifier.fillMaxWidth()) {
                    NerfTextField(
                        value = feedDraft,
                        onValueChange = { feedDraft = it },
                        modifier = Modifier.fillMaxWidth(),
                        placeholder = "https://updates.example.com/nerf/latest.json",
                        enabled = !updateBusy,
                        singleLine = true,
                        mono = true,
                    )
                    Spacer(Modifier.height(8.dp))
                    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        NerfButton(
                            text = "Save feed",
                            onClick = {
                                perform {
                                    onUpdateSettings(JSONObject().put("updates", JSONObject().put("feedUrl", normalizedFeed)))
                                    notify(if (normalizedFeed.isBlank()) "Update feed cleared" else "Update feed saved")
                                }
                            },
                            primary = false,
                            compact = true,
                            enabled = feedDirty && !updateBusy && !busy,
                        )
                        if (savedFeed.isNotBlank()) {
                            LinkButton(
                                text = "Clear",
                                onClick = { feedDraft = "" },
                                icon = null,
                                enabled = !updateBusy && !busy,
                            )
                        }
                    }
                }
            }
            GroupDivider()
            SettingRow(
                title = "Current version",
                description = "Check your feed for a newer signed Android release.",
            ) {
                Column(Modifier.fillMaxWidth()) {
                    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                        Text(
                            "Nerf $installedVersion",
                            fontSize = 13.sp,
                            fontWeight = FontWeight.Medium,
                            color = colors.muted,
                            modifier = Modifier.weight(1f),
                        )
                        if (feedDirty) {
                            Text("Save the feed URL first", style = NerfType.caption, color = colors.muted)
                        }
                    }
                    Spacer(Modifier.height(8.dp))
                    NerfButton(
                        text = if (updateState.checking) "Checking..." else "Check for updates",
                        onClick = onCheckUpdate,
                        primary = false,
                        compact = true,
                        icon = if (updateState.checking) null else NerfIcon.Refresh,
                        enabled = savedFeed.isNotBlank() && !feedDirty && !updateBusy && !busy,
                    )
                }
            }
            val info = updateState.info
            val showPanel = updateState.error != null || updateState.message != null || info != null
            if (showPanel) {
                GroupDivider()
                Column(Modifier.fillMaxWidth().padding(18.dp)) {
                    updateState.error?.let { message ->
                        Text(message, style = NerfType.bodySmall, color = colors.danger)
                    }
                    updateState.message?.let { message ->
                        if (updateState.error != null) Spacer(Modifier.height(6.dp))
                        Text(message, style = NerfType.bodySmall, color = colors.muted)
                    }
                    if (info != null) {
                        if (updateState.message != null || updateState.error != null) Spacer(Modifier.height(10.dp))
                        val panelShape = RoundedCornerShape(16.dp)
                        Column(
                            modifier = Modifier
                                .fillMaxWidth()
                                .background(colors.surface2.copy(alpha = 0.55f), panelShape)
                                .border(1.dp, colors.border, panelShape)
                                .padding(14.dp),
                        ) {
                            Text(
                                "Nerf ${info.version} is available",
                                fontSize = 14.sp,
                                fontWeight = FontWeight.SemiBold,
                                letterSpacing = (-0.15).sp,
                                color = colors.ink,
                            )
                            Spacer(Modifier.height(2.dp))
                            val released = info.releasedAtUnixMs?.let { " · Released ${formatDateTime(it)}" }.orEmpty()
                            Text("You have ${info.currentVersion}$released", style = NerfType.caption, color = colors.muted)
                            if (!info.notes.isNullOrBlank()) {
                                Spacer(Modifier.height(8.dp))
                                Text(info.notes, style = NerfType.bodySmall, color = colors.muted)
                            }
                            Spacer(Modifier.height(12.dp))
                            if (updateState.downloading || updateState.verifying) {
                                val total = updateState.total
                                val fraction = if (total != null && total > 0) {
                                    (updateState.downloaded.toFloat() / total).coerceIn(0f, 1f)
                                } else {
                                    0f
                                }
                                Box(
                                    modifier = Modifier
                                        .fillMaxWidth()
                                        .height(6.dp)
                                        .clip(RoundedCornerShape(50))
                                        .background(colors.surface2),
                                ) {
                                    Box(
                                        modifier = Modifier
                                            .fillMaxWidth(fraction)
                                            .height(6.dp)
                                            .clip(RoundedCornerShape(50))
                                            .background(colors.accentSolid),
                                    )
                                }
                                Spacer(Modifier.height(7.dp))
                                Text(
                                    when {
                                        updateState.verifying -> "Verifying the downloaded APK..."
                                        total != null -> "Downloading ${formatBytes(updateState.downloaded)} of ${formatBytes(total)}..."
                                        else -> "Downloading ${formatBytes(updateState.downloaded)}..."
                                    },
                                    style = NerfType.caption,
                                    color = colors.muted,
                                )
                            } else {
                                NerfButton(
                                    text = if (updateState.verifiedApkPath != null) "Install update" else "Download & install",
                                    onClick = onInstallUpdate,
                                    compact = true,
                                    icon = NerfIcon.Download,
                                    enabled = !updateBusy && !busy,
                                )
                                Spacer(Modifier.height(8.dp))
                                HintRow(
                                    "Nerf downloads the APK, verifies its SHA-256 and signing key, then opens Android's installer. Android will ask you to confirm the install.",
                                    icon = NerfIcon.Shield,
                                    tint = colors.success,
                                )
                            }
                        }
                    }
                }
            }
        }

        Spacer(Modifier.height(24.dp))

        // ---- Pairing -------------------------------------------------------
        SettingsGroup(title = "Pairing") {
            if (pairingInvite != null) {
                val raw = pairingInvite.optString("code")
                val formatted = if (raw.length == 8) "${raw.take(4)}-${raw.drop(4)}" else raw
                val expiresAt = pairingInvite.optLong("expiresAtUnixMs", 0)
                Column(Modifier.fillMaxWidth().padding(18.dp)) {
                    Text("Pairing code for this Android device", style = NerfType.cardTitle, color = colors.ink)
                    Spacer(Modifier.height(4.dp))
                    Text(
                        "On the other PC open Settings → Pairing, choose this Android device, and enter this code. It works once and expires after five minutes.",
                        style = NerfType.caption,
                        color = colors.muted,
                    )
                    Spacer(Modifier.height(12.dp))
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        val codeShape = RoundedCornerShape(12.dp)
                        Box(
                            modifier = Modifier
                                .background(colors.surface2, codeShape)
                                .border(1.dp, colors.border, codeShape)
                                .padding(horizontal = 14.dp, vertical = 8.dp),
                        ) {
                            Text(
                                formatted,
                                fontFamily = FontFamily.Monospace,
                                fontSize = 27.sp,
                                fontWeight = FontWeight.Bold,
                                letterSpacing = 1.2.sp,
                                color = colors.ink,
                            )
                        }
                    }
                    if (expiresAt > 0) {
                        Spacer(Modifier.height(6.dp))
                        CountdownText(expiresAt)
                    }
                    Spacer(Modifier.height(12.dp))
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        NerfButton("Copy code", { onCopy("Pairing code", formatted) }, compact = true, icon = NerfIcon.Copy)
                        NerfButton(
                            "Cancel code",
                            { perform { callNative("cancelPairingInvite") } },
                            compact = true,
                            primary = false,
                            enabled = !busy,
                        )
                    }
                }
            } else {
                SettingRow(
                    title = "Show a pairing code",
                    description = "Create a one-time code for a nearby PC to pair with this Android device. Trusted devices skip the approval prompt on LAN and internet transfers.",
                ) {
                    NerfButton(
                        "Create pairing code",
                        {
                            perform {
                                callNative("createPairingInvite")
                                notify("Pairing code ready")
                            }
                        },
                        enabled = !busy,
                        icon = NerfIcon.Lock,
                    )
                }
            }
            GroupDivider()
            Column(Modifier.fillMaxWidth().padding(horizontal = 18.dp, vertical = 14.dp)) {
                Text("Pair with a nearby PC", style = NerfType.cardTitle, color = colors.ink)
                Spacer(Modifier.height(3.dp))
                Text(
                    "Choose a nearby PC that is showing a pairing code, then enter its code.",
                    style = NerfType.caption,
                    color = colors.muted,
                )
                if (pairableDevices.isEmpty()) {
                    Spacer(Modifier.height(10.dp))
                    Text(
                        "No nearby PCs are waiting to pair. Keep Nerf open on the other PC on the same Wi-Fi — or show your code above and enter it there.",
                        style = NerfType.bodySmall,
                        color = colors.muted,
                    )
                } else {
                    Spacer(Modifier.height(6.dp))
                    pairableDevices.forEach { device ->
                        Row(
                            modifier = Modifier.fillMaxWidth().padding(vertical = 6.dp),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            DeviceGlyph(device.platform, boxSize = 38.dp, iconSize = 17.dp)
                            Spacer(Modifier.width(10.dp))
                            Column(Modifier.weight(1f)) {
                                Text(
                                    device.name,
                                    fontSize = 13.5.sp,
                                    fontWeight = FontWeight.SemiBold,
                                    color = colors.ink,
                                    maxLines = 1,
                                    overflow = TextOverflow.Ellipsis,
                                )
                                Text(
                                    "${platformLabel(device.platform)} · ${device.methods.joinToString(" / ") { it.uppercase(Locale.US) }.ifEmpty { "LAN" }}",
                                    style = NerfType.caption,
                                    color = colors.muted,
                                )
                            }
                            Spacer(Modifier.width(8.dp))
                            NerfButton(
                                "Pair",
                                {
                                    pairCode = ""
                                    pairTarget = device
                                },
                                compact = true,
                                primary = false,
                                enabled = !busy,
                            )
                        }
                    }
                }
            }
        }

        Spacer(Modifier.height(24.dp))

        // ---- Trusted devices ----------------------------------------------
        SettingsGroup(title = "Trusted devices") {
            if (trusted.isEmpty()) {
                Column(Modifier.fillMaxWidth().padding(18.dp)) {
                    Text("No trusted devices yet", style = NerfType.cardTitle, color = colors.ink)
                    Spacer(Modifier.height(3.dp))
                    Text(
                        "Pair with a nearby PC and its transfers are accepted automatically. Everyone else still needs your approval.",
                        style = NerfType.caption,
                        color = colors.muted,
                    )
                }
            } else {
                trusted.forEachIndexed { index, device ->
                    if (index > 0) GroupDivider()
                    Row(
                        modifier = Modifier.fillMaxWidth().padding(horizontal = 18.dp, vertical = 12.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        DeviceGlyph(device.platform, boxSize = 38.dp, iconSize = 17.dp)
                        Spacer(Modifier.width(10.dp))
                        Column(Modifier.weight(1f)) {
                            Text(
                                device.name,
                                fontSize = 14.sp,
                                fontWeight = FontWeight.SemiBold,
                                color = colors.ink,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                            Text("${platformLabel(device.platform)} · paired", style = NerfType.caption, color = colors.muted)
                        }
                        Spacer(Modifier.width(8.dp))
                        NerfButton(
                            "Remove",
                            {
                                perform {
                                    callNative("removeTrustedDevice", JSONObject().put("deviceId", device.id))
                                    notify("Removed ${device.name}")
                                }
                            },
                            compact = true,
                            primary = false,
                            enabled = !busy,
                        )
                    }
                }
            }
        }

        Spacer(Modifier.height(24.dp))

        // ---- Device --------------------------------------------------------
        SettingsGroup(
            title = "Device",
            footer = "Private key sealed on this phone. Nerf protects your Ed25519 identity with Android Keystore (AES-256-GCM) — never written in plaintext or sent anywhere.",
        ) {
            Column(Modifier.fillMaxWidth().padding(18.dp)) {
                Text("Device name", style = NerfType.cardTitle, color = colors.ink)
                Spacer(Modifier.height(3.dp))
                Text("The name other people see when you send files.", style = NerfType.caption, color = colors.muted)
                Spacer(Modifier.height(10.dp))
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    NerfTextField(
                        value = nameDraft,
                        onValueChange = { if (it.length <= 48) nameDraft = it },
                        modifier = Modifier.weight(1f),
                        placeholder = "Device name",
                        enabled = !busy,
                    )
                    NerfButton(
                        "Save",
                        {
                            perform {
                                onUpdateSettings(JSONObject().put("deviceName", normalizedName))
                                nameDraft = normalizedName
                                notify("Device name updated")
                            }
                        },
                        compact = true,
                        enabled = nameDirty && nameError == null && !busy,
                    )
                }
                if (nameError != null && nameDraft.isNotEmpty()) {
                    Spacer(Modifier.height(5.dp))
                    Text(nameError, style = NerfType.caption, color = colors.danger)
                }
            }
            GroupDivider()
            SettingRow(
                title = "Download folder",
                description = "Received files are saved here after every chunk and the whole file verify.",
            ) {
                val shape = RoundedCornerShape(14.dp)
                Box(
                    modifier = Modifier
                        .fillMaxWidth()
                        .background(colors.surface2.copy(alpha = 0.6f), shape)
                        .border(1.dp, colors.border, shape)
                        .padding(horizontal = 12.dp, vertical = 10.dp),
                ) {
                    Text(downloadDir.ifBlank { "Unavailable" }, style = NerfType.mono, color = colors.muted)
                }
            }
            GroupDivider()
            Column(Modifier.fillMaxWidth().padding(18.dp)) {
                IdentityValue(
                    label = "Device ID",
                    value = deviceId.ifBlank { "Unavailable" },
                    onCopy = { if (deviceId.isNotBlank()) onCopy("Device ID", deviceId) },
                )
                Spacer(Modifier.height(10.dp))
                HorizontalDivider(color = colors.border)
                Spacer(Modifier.height(10.dp))
                IdentityValue(
                    label = "Fingerprint",
                    value = fingerprint.ifBlank { "Unavailable" },
                    onCopy = { if (fingerprint.isNotBlank()) onCopy("Fingerprint", fingerprint) },
                )
            }
        }

        Spacer(Modifier.height(24.dp))

        // ---- About ---------------------------------------------------------
        SettingsGroup(title = "About") {
            SettingRow(
                title = "Nerf $version",
                description = "Private, direct file transfer. Protocol v2 — direct LAN over QUIC/TCP and internet P2P over manually exchanged connection codes.",
            ) {
                Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    Pill("Protocol v2", onSurface = true)
                    Pill(platform, onSurface = true)
                }
            }
            GroupDivider()
            SettingRow(
                title = "Rust core via JNI",
                description = "All networking, identity, resume and verification run in the shared nerf-core Rust library. This Android shell only renders state and forwards actions.",
            )
            GroupDivider()
            SettingRow(
                title = "Updates",
                description = "Nerf's in-app updater checks the static feed configured above, verifies the downloaded APK, and opens Android's installer.",
            )
        }

        Spacer(Modifier.height(22.dp))
        Text(
            "Nerf $version · Direct transfer\nNo cloud, no relays, no accounts.",
            modifier = Modifier.fillMaxWidth(),
            style = NerfType.caption,
            color = colors.faint,
            textAlign = TextAlign.Center,
        )
    }

    pairTarget?.let { target ->
        val codeValid = pairCode.replace("-", "").replace(" ", "").length == 8
        AlertDialog(
            onDismissRequest = { if (!busy) pairTarget = null },
            containerColor = colors.surface,
            shape = RoundedCornerShape(24.dp),
            tonalElevation = 0.dp,
            titleContentColor = colors.ink,
            textContentColor = colors.muted,
            title = { Text("Pair with ${target.name}", fontSize = 18.sp, fontWeight = FontWeight.Bold, letterSpacing = (-0.3).sp) },
            text = {
                Column {
                    Text(
                        "Enter the 8-character pairing code shown on ${target.name}.",
                        style = NerfType.bodySmall,
                        color = colors.muted,
                    )
                    Spacer(Modifier.height(12.dp))
                    NerfTextField(
                        value = pairCode,
                        onValueChange = { pairCode = it.uppercase(Locale.US).take(9) },
                        modifier = Modifier.fillMaxWidth(),
                        placeholder = "ABCD-EFGH",
                        singleLine = true,
                        enabled = !busy,
                        mono = true,
                        textSize = 16,
                    )
                }
            },
            confirmButton = {
                NerfButton(
                    "Pair",
                    {
                        perform {
                            val device = callNative(
                                "pairWithDevice",
                                JSONObject().put("deviceId", target.id).put("code", pairCode),
                            )
                            pairTarget = null
                            pairCode = ""
                            notify("Paired with ${device?.optString("name") ?: target.name}")
                        }
                    },
                    compact = true,
                    enabled = !busy && codeValid,
                )
            },
            dismissButton = {
                NerfButton("Cancel", { pairTarget = null }, primary = false, compact = true, enabled = !busy)
            },
        )
    }
}
