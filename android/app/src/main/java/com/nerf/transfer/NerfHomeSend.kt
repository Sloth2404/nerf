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
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import org.json.JSONObject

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
    onRemoveStaged: (StagedFile) -> Unit,
    onClearStaged: () -> Unit,
    onSend: () -> Unit,
) {
    val colors = LocalNerfColors.current
    val selected = devices.firstOrNull { it.id == selectedDeviceId }
    val canSend = staged.isNotEmpty() && selected != null && !busy

    ScreenColumn {
        PageHeader(
            title = "Send files",
            subtitle = "Choose what to share, then pick a nearby device. Files travel directly over your local network — Nerf never uploads them to a cloud.",
        )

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
                        .clickable(role = androidx.compose.ui.semantics.Role.RadioButton) { onSelectDevice(device.id) }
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
                        FileGlyph("file", boxSize = 38.dp)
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
                            Text("${formatBytes(file.size)} · staged", style = NerfType.caption, color = colors.muted)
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
            staged.isEmpty() && selected == null -> "Add at least one file and pick a nearby recipient."
            staged.isEmpty() -> "Add at least one file to send."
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
}
