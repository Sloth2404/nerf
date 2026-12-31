package com.nerf.transfer

import android.content.Context
import android.content.Intent
import androidx.compose.foundation.Image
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
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Surface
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
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.Dialog
import androidx.core.graphics.drawable.toBitmap
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.json.JSONObject
import java.util.Locale

@Composable
fun HomeScreen(
    bootstrap: JSONObject?,
    engine: JSONObject?,
    devices: List<DeviceItem>,
    incoming: List<IncomingItem>,
    history: List<HistoryItem>,
    onNavigate: (AppScreen) -> Unit,
    onSendTo: (String) -> Unit,
    onCopy: (String, String) -> Unit,
    onOpenSettings: () -> Unit,
) {
    val colors = LocalNerfColors.current
    val app = bootstrap?.optJSONObject("app")
    val identity = bootstrap?.optJSONObject("identity")
    val settings = bootstrap?.optJSONObject("settings")
    val discoveryEnabled = engine?.optBoolean("discoveryEnabled", false) == true
    val listenPort = engine?.optInt("listenPort", 0)
    val platform = platformLabel(app?.optString("platform") ?: "android")
    val version = app?.optString("version") ?: "1.0.0"
    val deviceName = settings?.optString("deviceName") ?: "Android device"
    val deviceId = identity?.optString("deviceId").orEmpty()
    val fingerprint = identity?.optString("fingerprint").orEmpty()

    ScreenColumn {
        // ---- Hero ----------------------------------------------------------
        NerfCard(
            shape = RoundedCornerShape(28.dp),
            contentPadding = androidx.compose.foundation.layout.PaddingValues(20.dp),
        ) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Column(Modifier.weight(1f)) {
                    HeroEyebrow("Private by design · Direct LAN transfer")
                    Spacer(Modifier.height(12.dp))
                    Text("Share files,\nbeautifully.", style = NerfType.heroTitle, color = colors.ink)
                    Spacer(Modifier.height(9.dp))
                    Text(
                        "Nerf moves your files straight from one device to another over your local network — fast, encrypted, and without a cloud in the middle.",
                        fontSize = 12.5.sp,
                        lineHeight = 19.sp,
                        color = colors.muted,
                    )
                }
                Spacer(Modifier.width(10.dp))
                OrbitArt(size = 90.dp)
            }
            Spacer(Modifier.height(16.dp))
            Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                NerfButton(
                    text = "Send files",
                    onClick = { onNavigate(AppScreen.Send) },
                    modifier = Modifier.weight(1f),
                    icon = NerfIcon.ArrowUpRight,
                )
                NerfButton(
                    text = "Receive files",
                    onClick = { onNavigate(AppScreen.Receive) },
                    modifier = Modifier.weight(1f),
                    primary = false,
                    icon = NerfIcon.Inbox,
                )
            }
        }

        // ---- Incoming request banner --------------------------------------
        if (incoming.isNotEmpty()) {
            Spacer(Modifier.height(14.dp))
            NerfCard(
                onClick = { onNavigate(AppScreen.Receive) },
                color = colors.accentSoft,
                borderColor = colors.accent.copy(alpha = 0.28f),
                elevation = 2.dp,
                contentPadding = androidx.compose.foundation.layout.PaddingValues(14.dp),
            ) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Box(
                        modifier = Modifier
                            .size(40.dp)
                            .background(colors.accentSolid, RoundedCornerShape(13.dp)),
                        contentAlignment = Alignment.Center,
                    ) {
                        NerfIcon(NerfIcon.Inbox, Color.White, size = 18.dp, stroke = 1.9.dp)
                    }
                    Spacer(Modifier.width(12.dp))
                    Column(Modifier.weight(1f)) {
                        Text(
                            if (incoming.size == 1) "Transfer request from ${incoming.first().fromName}"
                            else "${incoming.size} transfer requests waiting",
                            style = NerfType.cardTitle,
                            color = colors.ink,
                        )
                        Text("Review who is sending and what they want to share.", style = NerfType.caption, color = colors.muted)
                    }
                    NerfIcon(NerfIcon.ChevronRight, colors.accentInk, size = 16.dp, stroke = 2.dp)
                }
            }
        }

        Spacer(Modifier.height(22.dp))

        // ---- Nearby devices ------------------------------------------------
        SectionHeader(
            title = "Nearby devices",
            subtitle = when {
                !discoveryEnabled -> "Nearby discovery is turned off"
                devices.isNotEmpty() -> "${pluralize(devices.size, "device")} on your network"
                else -> "Scanning your Wi-Fi network"
            },
            trailing = {
                Pill(
                    text = if (discoveryEnabled) "Discovery on" else "Discovery off",
                    tone = if (discoveryEnabled) StatusTone.Success else StatusTone.Neutral,
                    dot = true,
                    onSurface = true,
                )
            },
        )
        when {
            devices.isNotEmpty() -> NerfCard(contentPadding = androidx.compose.foundation.layout.PaddingValues(horizontal = 14.dp, vertical = 4.dp)) {
                devices.forEachIndexed { index, device ->
                    if (index > 0) HorizontalDivider(color = colors.border)
                    NearbyDeviceRow(device = device, onSend = { onSendTo(device.id) })
                }
            }
            discoveryEnabled -> EmptyStateCard(
                title = "Looking for nearby devices",
                body = "Keep Nerf open on another device connected to the same Wi-Fi. If it doesn't appear, allow Nerf through the other device's firewall on private networks.",
                art = true,
            )
            else -> EmptyStateCard(
                title = "Nearby discovery is off",
                body = "Turn it on to let Nerf find other devices on your Wi-Fi and let them find this phone.",
                icon = NerfIcon.Wifi,
                action = { NerfButton("Open network settings", onOpenSettings, compact = true, primary = false) },
            )
        }

        Spacer(Modifier.height(24.dp))

        // ---- This device ---------------------------------------------------
        SectionHeader(
            title = "This device",
            subtitle = "Identity & connection",
            trailing = { Pill(platform, onSurface = true) },
        )
        NerfCard(contentPadding = androidx.compose.foundation.layout.PaddingValues(18.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                DeviceGlyph(platform = "android", boxSize = 48.dp, iconSize = 21.dp)
                Spacer(Modifier.width(12.dp))
                Column(Modifier.weight(1f)) {
                    Text(
                        deviceName,
                        fontSize = 16.sp,
                        fontWeight = FontWeight.SemiBold,
                        letterSpacing = (-0.2).sp,
                        color = colors.ink,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                    Spacer(Modifier.height(2.dp))
                    Text("$platform phone · Nerf $version", style = NerfType.caption, color = colors.muted)
                }
            }
            Spacer(Modifier.height(14.dp))
            val statusShape = RoundedCornerShape(14.dp)
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .background(colors.surface2.copy(alpha = 0.6f), statusShape)
                    .border(1.dp, colors.border, statusShape)
                    .padding(horizontal = 12.dp, vertical = 9.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Box(Modifier.size(6.dp).background(if (discoveryEnabled) colors.success else colors.faint, CircleShape))
                Spacer(Modifier.width(7.dp))
                Text(
                    if (discoveryEnabled) "Direct LAN ready" else "Discovery is off",
                    fontSize = 12.sp,
                    fontWeight = FontWeight.Medium,
                    color = colors.muted,
                    modifier = Modifier.weight(1f),
                )
                Text("port $listenPort", fontFamily = FontFamily.Monospace, fontSize = 10.5.sp, color = colors.faint)
            }
            Spacer(Modifier.height(12.dp))
            val idShape = RoundedCornerShape(15.dp)
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .background(colors.surface2.copy(alpha = 0.6f), idShape)
                    .border(1.dp, colors.border, idShape)
                    .padding(horizontal = 12.dp, vertical = 11.dp),
            ) {
                IdentityValue("Device ID", deviceId.ifBlank { "Unavailable" }, onCopy = { if (deviceId.isNotBlank()) onCopy("Device ID", deviceId) })
                Spacer(Modifier.height(9.dp))
                HorizontalDivider(color = colors.border)
                Spacer(Modifier.height(9.dp))
                IdentityValue("Fingerprint", shortenFingerprint(fingerprint).ifBlank { "Unavailable" })
            }
            Spacer(Modifier.height(14.dp))
            HintRow("Your private key stays sealed with Android Keystore. Transfers are end-to-end encrypted between devices.")
            Spacer(Modifier.height(8.dp))
            LinkButton("Device settings", onOpenSettings)
        }

        Spacer(Modifier.height(24.dp))

        // ---- Recent transfers ----------------------------------------------
        SectionHeader(
            title = "Recent transfers",
            trailing = { LinkButton("View history", { onNavigate(AppScreen.History) }) },
        )
        if (history.isEmpty()) {
            NerfCard(contentPadding = androidx.compose.foundation.layout.PaddingValues(16.dp)) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Box(
                        modifier = Modifier
                            .size(42.dp)
                            .background(colors.surface2, RoundedCornerShape(13.dp))
                            .border(1.dp, colors.border, RoundedCornerShape(13.dp)),
                        contentAlignment = Alignment.Center,
                    ) {
                        NerfIcon(NerfIcon.Clock, colors.muted, size = 18.dp, stroke = 1.8.dp)
                    }
                    Spacer(Modifier.width(12.dp))
                    Column(Modifier.weight(1f)) {
                        Text("Nothing transferred yet", style = NerfType.cardTitle, color = colors.ink)
                        Spacer(Modifier.height(2.dp))
                        Text(
                            "Files you send or receive will appear here, stored only on this phone.",
                            style = NerfType.caption,
                            color = colors.muted,
                        )
                    }
                }
                Spacer(Modifier.height(12.dp))
                NerfButton("Send something", { onNavigate(AppScreen.Send) }, primary = false, compact = true)
            }
        } else {
            NerfCard(
                onClick = { onNavigate(AppScreen.History) },
                contentPadding = androidx.compose.foundation.layout.PaddingValues(0.dp),
            ) {
                history.take(3).forEachIndexed { index, record ->
                    if (index > 0) HorizontalDivider(color = colors.border, modifier = Modifier.padding(horizontal = 16.dp))
                    Row(
                        modifier = Modifier.fillMaxWidth().padding(horizontal = 14.dp, vertical = 11.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        TransferStateGlyph(record.direction, record.status, boxSize = 40.dp)
                        Spacer(Modifier.width(11.dp))
                        Column(Modifier.weight(1f)) {
                            Text(
                                record.itemsTitle,
                                fontSize = 13.sp,
                                fontWeight = FontWeight.SemiBold,
                                color = colors.ink,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                            Spacer(Modifier.height(2.dp))
                            Text(
                                "${if (record.direction == "send") "To" else "From"} ${record.peerName} · ${formatDateTime(record.finishedAtUnixMs)} · ${formatBytes(record.totalBytes)}",
                                style = NerfType.caption,
                                color = colors.muted,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                        }
                        Spacer(Modifier.width(8.dp))
                        Pill(statusLabel(record.status, record.direction), statusTone(record.status), small = true)
                    }
                }
            }
        }
    }
}

@Composable
private fun HeroEyebrow(text: String) {
    val colors = LocalNerfColors.current
    Row(
        modifier = Modifier
            .background(colors.surface2.copy(alpha = 0.7f), CircleShape)
            .border(1.dp, colors.border, CircleShape)
            .padding(start = 3.dp, end = 10.dp, top = 3.dp, bottom = 3.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(
            modifier = Modifier.size(20.dp).background(colors.accentSoft, CircleShape),
            contentAlignment = Alignment.Center,
        ) {
            NerfIcon(NerfIcon.Sparkles, colors.accentInk, size = 10.dp, stroke = 1.2.dp)
        }
        Spacer(Modifier.width(6.dp))
        Text(text, fontSize = 10.5.sp, fontWeight = FontWeight.SemiBold, letterSpacing = (-0.05).sp, color = colors.muted, maxLines = 1)
    }
}

@Composable
private fun NearbyDeviceRow(device: DeviceItem, onSend: () -> Unit) {
    val colors = LocalNerfColors.current
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(12.dp))
            .clickable(role = androidx.compose.ui.semantics.Role.Button, onClick = onSend)
            .padding(vertical = 11.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        DeviceGlyph(device.platform, boxSize = 44.dp)
        Spacer(Modifier.width(11.dp))
        Column(Modifier.weight(1f)) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                Text(
                    device.name,
                    fontSize = 14.sp,
                    fontWeight = FontWeight.SemiBold,
                    letterSpacing = (-0.15).sp,
                    color = colors.ink,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.weight(1f, fill = false),
                )
                Pill("Available", tone = StatusTone.Success, dot = true, onSurface = true, small = true)
            }
            Spacer(Modifier.height(4.dp))
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                Text("${platformLabel(device.platform)} · On your Wi-Fi", style = NerfType.caption, color = colors.muted)
                if (device.trusted) TrustedBadge()
            }
            Spacer(Modifier.height(5.dp))
            MethodChips(device.methods)
        }
        Spacer(Modifier.width(8.dp))
        NerfButton("Send", onSend, primary = false, compact = true, icon = NerfIcon.ArrowUpRight)
    }
}

@Composable
fun SendScreen(
    devices: List<DeviceItem>,
    staged: List<StagedFile>,
    selectedDeviceId: String?,
    busy: Boolean,
    onSelectDevice: (String) -> Unit,
    onAddFiles: () -> Unit,
    onPickMedia: () -> Unit,
    onPickFolder: () -> Unit,
    onPasteClipboard: () -> Unit,
    onStageText: (String) -> Unit,
    onStageApp: (InstalledApp) -> Unit,
    onRemoveStaged: (StagedFile) -> Unit,
    onClearStaged: () -> Unit,
    notify: (String) -> Unit,
    onSend: () -> Unit,
) {
    val colors = LocalNerfColors.current
    val context = LocalContext.current
    val selected = devices.firstOrNull { it.id == selectedDeviceId }
    val canSend = staged.isNotEmpty() && selected != null && !busy

    var showTextDialog by remember { mutableStateOf(false) }
    var textDraft by remember { mutableStateOf("") }
    var showAppPicker by remember { mutableStateOf(false) }
    var installedApps by remember { mutableStateOf<List<InstalledApp>>(emptyList()) }
    var appsLoading by remember { mutableStateOf(false) }

    LaunchedEffect(showAppPicker) {
        if (showAppPicker) {
            appsLoading = true
            installedApps = withContext(Dispatchers.IO) { loadInstalledApps(context) }
            appsLoading = false
        }
    }

    ScreenColumn {
        PageHeader(
            title = "Send files",
            subtitle = "Choose what to share, then pick a nearby device. Files travel directly over your local network — Nerf never uploads them to a cloud.",
        )

        // ---- Quick share: media, text, apps, folders and clipboard paste ----
        NerfCard(contentPadding = androidx.compose.foundation.layout.PaddingValues(horizontal = 10.dp, vertical = 14.dp)) {
            Column(Modifier.padding(horizontal = 8.dp)) {
                Text("Quick share", style = NerfType.cardTitle, color = colors.ink)
                Spacer(Modifier.height(3.dp))
                Text(
                    "Send photos and videos, text, an installed app, a folder — or paste text straight from your clipboard.",
                    style = NerfType.caption,
                    color = colors.muted,
                )
            }
            Spacer(Modifier.height(12.dp))
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(2.dp)) {
                QuickAction("Media", NerfIcon.Image, Modifier.weight(1f), enabled = !busy, onClick = onPickMedia)
                QuickAction("Text", NerfIcon.File, Modifier.weight(1f), enabled = !busy, onClick = { showTextDialog = true })
                QuickAction("App", NerfIcon.Apps, Modifier.weight(1f), enabled = !busy, onClick = { showAppPicker = true })
                QuickAction("Folder", NerfIcon.Folder, Modifier.weight(1f), enabled = !busy, onClick = onPickFolder)
                QuickAction("Paste", NerfIcon.Clipboard, Modifier.weight(1f), enabled = !busy, highlighted = true, onClick = onPasteClipboard)
            }
        }

        Spacer(Modifier.height(22.dp))

        SectionHeader(
            title = "Recipient",
            subtitle = if (devices.isEmpty()) "No nearby devices discovered yet" else "${pluralize(devices.size, "device")} on your network",
            trailing = {
                Pill(
                    text = if (devices.isEmpty()) "None nearby" else "${devices.size} nearby",
                    tone = if (devices.isEmpty()) StatusTone.Neutral else StatusTone.Success,
                    dot = true,
                    onSurface = true,
                )
            },
        )
        if (devices.isEmpty()) {
            NerfCard(contentPadding = androidx.compose.foundation.layout.PaddingValues(15.dp)) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Box(
                        modifier = Modifier
                            .size(42.dp)
                            .background(colors.surface2, RoundedCornerShape(13.dp))
                            .border(1.dp, colors.border, RoundedCornerShape(13.dp)),
                        contentAlignment = Alignment.Center,
                    ) {
                        NerfIcon(NerfIcon.Radar, colors.muted, size = 19.dp, stroke = 1.8.dp)
                    }
                    Spacer(Modifier.width(12.dp))
                    Column(Modifier.weight(1f)) {
                        Text("Keep Nerf open on the other device", style = NerfType.cardTitle, color = colors.ink)
                        Spacer(Modifier.height(2.dp))
                        Text("Both devices need to be on the same Wi-Fi. Discovery can take a few seconds.", style = NerfType.caption, color = colors.muted)
                    }
                }
            }
        } else {
            NerfCard(contentPadding = androidx.compose.foundation.layout.PaddingValues(8.dp)) {
                devices.forEach { device ->
                    val isSelected = device.id == selectedDeviceId
                    val rowShape = RoundedCornerShape(16.dp)
                    val rowModifier = Modifier
                        .fillMaxWidth()
                        .padding(vertical = 2.dp)
                        .clip(rowShape)
                        .background(if (isSelected) colors.accentSoft else Color.Transparent, rowShape)
                        .then(if (isSelected) Modifier.border(1.5.dp, colors.accent, rowShape) else Modifier)
                        .clickable(role = Role.RadioButton) { onSelectDevice(device.id) }
                        .padding(horizontal = 10.dp, vertical = 10.dp)
                    Row(modifier = rowModifier, verticalAlignment = Alignment.CenterVertically) {
                        DeviceGlyph(device.platform, boxSize = 40.dp, iconSize = 18.dp)
                        Spacer(Modifier.width(10.dp))
                        Column(Modifier.weight(1f)) {
                            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                                Text(
                                    device.name,
                                    fontSize = 14.sp,
                                    fontWeight = FontWeight.SemiBold,
                                    color = colors.ink,
                                    maxLines = 1,
                                    overflow = TextOverflow.Ellipsis,
                                    modifier = Modifier.weight(1f, fill = false),
                                )
                                if (device.trusted) TrustedBadge()
                            }
                            Spacer(Modifier.height(3.dp))
                            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(5.dp)) {
                                Text(platformLabel(device.platform), style = NerfType.caption, color = colors.muted)
                                MethodChips(device.methods)
                            }
                        }
                        Spacer(Modifier.width(8.dp))
                        if (isSelected) {
                            Box(
                                modifier = Modifier.size(22.dp).background(colors.accentSolid, CircleShape),
                                contentAlignment = Alignment.Center,
                            ) {
                                NerfIcon(NerfIcon.Check, Color.White, size = 13.dp, stroke = 2.4.dp)
                            }
                        } else {
                            Box(Modifier.size(22.dp).border(1.5.dp, colors.borderStrong, CircleShape))
                        }
                    }
                }
            }
        }

        Spacer(Modifier.height(22.dp))

        SectionHeader(
            title = "Ready to send",
            subtitle = if (staged.isEmpty()) "Nothing staged yet" else "${pluralize(staged.size, "item")} · ${formatBytes(staged.sumOf { it.size })}",
            trailing = {
                if (staged.isNotEmpty()) {
                    LinkButton("Clear all", onClearStaged, icon = null)
                }
            },
        )
        NerfCard(contentPadding = androidx.compose.foundation.layout.PaddingValues(14.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Box(
                    modifier = Modifier
                        .size(44.dp)
                        .background(colors.accentSoft, RoundedCornerShape(13.dp))
                        .border(1.dp, colors.accent.copy(alpha = 0.16f), RoundedCornerShape(13.dp)),
                    contentAlignment = Alignment.Center,
                ) {
                    NerfIcon(NerfIcon.Upload, colors.accentInk, size = 20.dp, stroke = 1.9.dp)
                }
                Spacer(Modifier.width(12.dp))
                Column(Modifier.weight(1f)) {
                    Text("Add files to send", style = NerfType.cardTitle, color = colors.ink)
                    Spacer(Modifier.height(2.dp))
                    Text("Picked files are copied to a private staging area; nothing leaves this phone until you send.", style = NerfType.caption, color = colors.muted)
                }
                Spacer(Modifier.width(10.dp))
                NerfButton("Add files", onAddFiles, primary = false, compact = true, icon = NerfIcon.Plus, enabled = !busy)
            }
        }

        if (staged.isNotEmpty()) {
            Spacer(Modifier.height(10.dp))
            NerfCard(contentPadding = androidx.compose.foundation.layout.PaddingValues(horizontal = 14.dp, vertical = 2.dp)) {
                staged.forEachIndexed { index, file ->
                    if (index > 0) HorizontalDivider(color = colors.border)
                    Row(
                        modifier = Modifier.fillMaxWidth().padding(vertical = 9.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        FileGlyph(file.kind, boxSize = 38.dp)
                        Spacer(Modifier.width(10.dp))
                        Column(Modifier.weight(1f)) {
                            Text(
                                file.displayName,
                                fontSize = 13.sp,
                                fontWeight = FontWeight.SemiBold,
                                color = colors.ink,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                            Spacer(Modifier.height(1.dp))
                            Text(stagedKindLabel(file), style = NerfType.caption, color = colors.muted)
                        }
                        IconActionButton(
                            icon = NerfIcon.Close,
                            contentDescription = "Remove ${file.displayName}",
                            onClick = { onRemoveStaged(file) },
                            size = 32.dp,
                            iconSize = 15.dp,
                        )
                    }
                }
            }
        }

        Spacer(Modifier.height(18.dp))
        NerfButton(
            text = when {
                staged.isEmpty() -> "Send files"
                else -> "Send ${pluralize(staged.size, "item")}${if (selected != null) " to ${selected.name}" else ""}"
            },
            onClick = onSend,
            enabled = canSend,
            icon = NerfIcon.Send,
            modifier = Modifier.fillMaxWidth(),
        )
        val hint = when {
            staged.isEmpty() && selected == null -> "Add something to send and pick a nearby recipient."
            staged.isEmpty() -> "Add something to send first."
            selected == null -> if (selectedDeviceId != null) "The selected device is no longer nearby. Pick another recipient." else "Pick a nearby recipient."
            else -> null
        }
        if (hint != null) {
            Spacer(Modifier.height(8.dp))
            Text(hint, style = NerfType.caption, color = colors.muted, modifier = Modifier.padding(horizontal = 4.dp))
        }
        Spacer(Modifier.height(12.dp))
        HintRow("Files travel directly over your local Wi-Fi. The recipient must approve before anything is saved.")
    }

    if (showTextDialog) {
        Dialog(onDismissRequest = { if (!busy) showTextDialog = false }) {
            Surface(
                shape = RoundedCornerShape(24.dp),
                color = colors.surface,
                contentColor = colors.ink,
                shadowElevation = 12.dp,
                tonalElevation = 0.dp,
            ) {
                Column(Modifier.fillMaxWidth().padding(18.dp)) {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Box(
                            modifier = Modifier.size(40.dp).background(colors.accentSoft, RoundedCornerShape(12.dp)),
                            contentAlignment = Alignment.Center,
                        ) {
                            NerfIcon(NerfIcon.File, colors.accentInk, size = 18.dp, stroke = 1.9.dp)
                        }
                        Spacer(Modifier.width(10.dp))
                        Column(Modifier.weight(1f)) {
                            Text("Send text", fontSize = 18.sp, fontWeight = FontWeight.Bold, letterSpacing = (-0.3).sp, color = colors.ink)
                            Text("Sent as a .txt file so any device can open it.", style = NerfType.caption, color = colors.muted)
                        }
                        IconActionButton(NerfIcon.Close, "Close text editor", { if (!busy) showTextDialog = false }, size = 34.dp, iconSize = 16.dp)
                    }
                    Spacer(Modifier.height(14.dp))
                    NerfTextField(
                        value = textDraft,
                        onValueChange = { textDraft = it },
                        modifier = Modifier.fillMaxWidth(),
                        placeholder = "Type or paste text here...",
                        enabled = !busy,
                        singleLine = false,
                        minLines = 5,
                        maxLines = 8,
                    )
                    Spacer(Modifier.height(12.dp))
                    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        NerfButton(
                            text = "Paste clipboard",
                            onClick = {
                                val clip = readClipboardText(context)
                                if (clip != null) {
                                    textDraft = clip
                                    notify("Pasted from clipboard")
                                } else {
                                    notify("Clipboard doesn't contain text.")
                                }
                            },
                            enabled = !busy,
                            primary = false,
                            compact = true,
                            icon = NerfIcon.Clipboard,
                            modifier = Modifier.weight(1f),
                        )
                        NerfButton(
                            text = "Stage text",
                            onClick = {
                                onStageText(textDraft)
                                textDraft = ""
                                showTextDialog = false
                            },
                            enabled = !busy && textDraft.isNotBlank(),
                            compact = true,
                            icon = NerfIcon.Plus,
                            modifier = Modifier.weight(1f),
                        )
                    }
                }
            }
        }
    }

    if (showAppPicker) {
        Dialog(onDismissRequest = { showAppPicker = false }) {
            Surface(
                shape = RoundedCornerShape(24.dp),
                color = colors.surface,
                contentColor = colors.ink,
                shadowElevation = 12.dp,
                tonalElevation = 0.dp,
            ) {
                Column(Modifier.fillMaxWidth().padding(16.dp)) {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Box(
                            modifier = Modifier.size(40.dp).background(colors.accentSoft, RoundedCornerShape(12.dp)),
                            contentAlignment = Alignment.Center,
                        ) {
                            NerfIcon(NerfIcon.Apps, colors.accentInk, size = 18.dp, stroke = 1.9.dp)
                        }
                        Spacer(Modifier.width(10.dp))
                        Column(Modifier.weight(1f)) {
                            Text("Send an app", fontSize = 18.sp, fontWeight = FontWeight.Bold, letterSpacing = (-0.3).sp, color = colors.ink)
                            Text("Choose an installed app to copy as its APK file.", style = NerfType.caption, color = colors.muted)
                        }
                        IconActionButton(NerfIcon.Close, "Close app picker", { showAppPicker = false }, size = 34.dp, iconSize = 16.dp)
                    }
                    Spacer(Modifier.height(10.dp))
                    when {
                        appsLoading -> Row(
                            modifier = Modifier.fillMaxWidth().padding(vertical = 28.dp),
                            horizontalArrangement = Arrangement.Center,
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            CircularProgressIndicator(Modifier.size(18.dp), color = colors.accentSolid, strokeWidth = 2.dp)
                            Spacer(Modifier.width(9.dp))
                            Text("Loading installed apps...", style = NerfType.caption, color = colors.muted)
                        }
                        installedApps.isEmpty() -> Text(
                            "No installed apps were found on this phone.",
                            style = NerfType.bodySmall,
                            color = colors.muted,
                            modifier = Modifier.padding(vertical = 20.dp),
                        )
                        else -> LazyColumn(Modifier.fillMaxWidth().heightIn(max = 430.dp)) {
                            items(installedApps, key = { it.packageName }) { app ->
                                Row(
                                    modifier = Modifier
                                        .fillMaxWidth()
                                        .clip(RoundedCornerShape(12.dp))
                                        .clickable(enabled = !busy) {
                                            showAppPicker = false
                                            onStageApp(app)
                                        }
                                        .padding(horizontal = 6.dp, vertical = 8.dp),
                                    verticalAlignment = Alignment.CenterVertically,
                                ) {
                                    if (app.icon != null) {
                                        Image(
                                            bitmap = app.icon,
                                            contentDescription = null,
                                            modifier = Modifier.size(38.dp).clip(RoundedCornerShape(10.dp)),
                                        )
                                    } else {
                                        Box(
                                            modifier = Modifier.size(38.dp).background(colors.accentSoft, RoundedCornerShape(10.dp)),
                                            contentAlignment = Alignment.Center,
                                        ) {
                                            Text(app.label.take(1).uppercase(Locale.US), fontWeight = FontWeight.Bold, color = colors.accentInk)
                                        }
                                    }
                                    Spacer(Modifier.width(10.dp))
                                    Column(Modifier.weight(1f)) {
                                        Text(
                                            app.label,
                                            fontSize = 13.5.sp,
                                            fontWeight = FontWeight.SemiBold,
                                            color = colors.ink,
                                            maxLines = 1,
                                            overflow = TextOverflow.Ellipsis,
                                        )
                                        val meta = if (app.versionName.isNotBlank()) "${app.packageName} · v${app.versionName}" else app.packageName
                                        Text(meta, style = NerfType.caption, color = colors.muted, maxLines = 1, overflow = TextOverflow.Ellipsis)
                                    }
                                    Spacer(Modifier.width(6.dp))
                                    NerfIcon(NerfIcon.Plus, colors.accentInk, size = 16.dp, stroke = 2.dp)
                                }
                            }
                        }
                    }
                    Spacer(Modifier.height(8.dp))
                    Text(
                        "Only the base APK is copied. Apps that rely on split APKs may need all of their splits to install on another device.",
                        style = NerfType.tiny,
                        color = colors.faint,
                    )
                }
            }
        }
    }
}

private fun stagedKindLabel(file: StagedFile): String = when (file.kind) {
    "folder" -> if (file.size > 0) "Folder · ${formatBytes(file.size)}" else "Folder"
    "app" -> "App · APK · ${formatBytes(file.size)}"
    "text" -> "Text · ${formatBytes(file.size)}"
    "image" -> "Photo · ${formatBytes(file.size)}"
    "video" -> "Video · ${formatBytes(file.size)}"
    else -> "${formatBytes(file.size)} · staged"
}

@Composable
private fun QuickAction(
    label: String,
    icon: NerfIcon,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
    highlighted: Boolean = false,
    onClick: () -> Unit,
) {
    val colors = LocalNerfColors.current
    val tileShape = RoundedCornerShape(15.dp)
    val tileBg = when {
        !enabled -> colors.surface2
        highlighted -> colors.accentSolid
        else -> colors.accentSoft
    }
    val tileFg = when {
        !enabled -> colors.faint
        highlighted -> Color.White
        else -> colors.accentInk
    }
    Column(
        modifier = modifier
            .clip(RoundedCornerShape(14.dp))
            .clickable(enabled = enabled, role = Role.Button, onClick = onClick)
            .padding(vertical = 4.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Box(
            modifier = Modifier
                .size(46.dp)
                .background(tileBg, tileShape)
                .then(
                    if (!highlighted && enabled) Modifier.border(1.dp, colors.accent.copy(alpha = 0.16f), tileShape)
                    else Modifier,
                ),
            contentAlignment = Alignment.Center,
        ) {
            NerfIcon(icon, tileFg, size = 21.dp, stroke = 1.9.dp)
        }
        Spacer(Modifier.height(6.dp))
        Text(
            label,
            fontSize = 10.5.sp,
            lineHeight = 13.sp,
            fontWeight = FontWeight.SemiBold,
            color = if (!enabled) colors.faint else if (highlighted) colors.accentInk else colors.muted,
            maxLines = 1,
        )
    }
}

private fun loadInstalledApps(context: Context): List<InstalledApp> {
    val pm = context.packageManager
    val intent = Intent(Intent.ACTION_MAIN).addCategory(Intent.CATEGORY_LAUNCHER)
    val resolved = runCatching { pm.queryIntentActivities(intent, 0) }.getOrDefault(emptyList())
    val seen = HashSet<String>()
    val result = ArrayList<InstalledApp>()
    for (entry in resolved) {
        val activityInfo = entry.activityInfo ?: continue
        val packageName = activityInfo.packageName ?: continue
        if (packageName == context.packageName || !seen.add(packageName)) continue
        val appInfo = activityInfo.applicationInfo ?: continue
        val label = runCatching { appInfo.loadLabel(pm).toString() }.getOrDefault(packageName)
        val version = runCatching { pm.getPackageInfo(packageName, 0).versionName.orEmpty() }.getOrDefault("")
        val icon = runCatching { appInfo.loadIcon(pm).toBitmap(96, 96).asImageBitmap() }.getOrNull()
        result += InstalledApp(label = label, packageName = packageName, versionName = version, icon = icon)
    }
    return result.sortedBy { it.label.lowercase(Locale.US) }
}
