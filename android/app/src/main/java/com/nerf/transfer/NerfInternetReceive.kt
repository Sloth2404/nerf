package com.nerf.transfer

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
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
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import org.json.JSONObject

@Composable
fun InternetScreen(
    outgoing: JSONObject?,
    joining: JSONObject?,
    resumable: List<TransferItem>,
    busy: Boolean,
    perform: (suspend () -> Unit) -> Unit,
    onPickFiles: () -> Unit,
    onCopy: (String, String) -> Unit,
    notify: (String) -> Unit,
) {
    val colors = LocalNerfColors.current
    var inviteInput by remember { mutableStateOf("") }
    var responseInput by remember { mutableStateOf("") }

    ScreenColumn {
        PageHeader(
            title = "Internet transfer",
            subtitle = "Send directly to another PC across the internet — no account, no server, no relay. Nerf swaps signed connection codes through any channel you already trust.",
        )

        if (outgoing != null) {
            val code = outgoing.optString("code")
            val expiresAt = outgoing.optLong("expiresAtUnixMs", 0)
            val publicAddress = outgoing.optText("publicAddress")
            NerfCard(contentPadding = PaddingValues(18.dp)) {
                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                    Pill("Outgoing invitation", tone = StatusTone.Accent, dot = true)
                    Spacer(Modifier.weight(1f))
                    if (expiresAt > 0) CountdownText(expiresAt)
                }
                Spacer(Modifier.height(14.dp))
                Text("Step 1 · Send this invitation", style = NerfType.sectionTitle, color = colors.ink)
                Spacer(Modifier.height(5.dp))
                Text(
                    "Send this signed code to the other device through any channel you already trust (chat, email, etc.).",
                    style = NerfType.caption,
                    color = colors.muted,
                )
                Spacer(Modifier.height(10.dp))
                CodePanel(code = code, onCopy = { onCopy("Invitation code", code) }, label = "NERF4-INVITE-1")
                Spacer(Modifier.height(8.dp))
                HintRow(
                    text = if (publicAddress != null) {
                        "Reflexive address found via STUN: $publicAddress"
                    } else {
                        "No public address was found via STUN — this may only work on the same network."
                    },
                    icon = NerfIcon.Globe,
                    tint = colors.muted,
                )
                Spacer(Modifier.height(14.dp))
                HorizontalDivider(color = colors.border)
                Spacer(Modifier.height(14.dp))
                Text("Step 2 · Paste the response", style = NerfType.sectionTitle, color = colors.ink)
                Spacer(Modifier.height(5.dp))
                Text(
                    "On the other device, accept the invitation and send its NERF4-RESPONSE-1 code back to you.",
                    style = NerfType.caption,
                    color = colors.muted,
                )
                Spacer(Modifier.height(10.dp))
                NerfTextField(
                    value = responseInput,
                    onValueChange = { responseInput = it },
                    modifier = Modifier.fillMaxWidth(),
                    placeholder = "Paste the NERF4-RESPONSE-1 code here…",
                    enabled = !busy,
                    singleLine = false,
                    minLines = 3,
                    maxLines = 5,
                    mono = true,
                )
                Spacer(Modifier.height(12.dp))
                Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                    NerfButton(
                        text = "Connect & send",
                        onClick = {
                            perform {
                                callNative("completeInternetInvite", JSONObject().put("responseCode", responseInput.trim()))
                                responseInput = ""
                                notify("Connecting directly…")
                            }
                        },
                        enabled = !busy && responseInput.isNotBlank(),
                        icon = NerfIcon.ArrowUpRight,
                        modifier = Modifier.weight(1f),
                    )
                    NerfButton(
                        text = "Cancel invitation",
                        onClick = { perform { callNative("cancelInternetInvite") } },
                        enabled = !busy,
                        primary = false,
                    )
                }
            }
        } else if (joining != null) {
            val code = joining.optString("code")
            val expiresAt = joining.optLong("expiresAtUnixMs", 0)
            NerfCard(contentPadding = PaddingValues(18.dp)) {
                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                    Pill("Response ready", tone = StatusTone.Success, dot = true)
                    Spacer(Modifier.weight(1f))
                    if (expiresAt > 0) CountdownText(expiresAt)
                }
                Spacer(Modifier.height(14.dp))
                Text("Step 2 · Send this response back", style = NerfType.sectionTitle, color = colors.ink)
                Spacer(Modifier.height(5.dp))
                Text(
                    "Copy this response code and send it back to the device that invited you. Keep Nerf open while it connects.",
                    style = NerfType.caption,
                    color = colors.muted,
                )
                Spacer(Modifier.height(10.dp))
                CodePanel(code = code, onCopy = { onCopy("Response code", code) }, label = "NERF4-RESPONSE-1")
                Spacer(Modifier.height(10.dp))
                HintRow("The other device connects directly over QUIC. If it isn't paired, approve its request on Receive.", icon = NerfIcon.Shield, tint = colors.success)
                Spacer(Modifier.height(12.dp))
                NerfButton(
                    text = "Cancel waiting",
                    onClick = { perform { callNative("cancelInternetInvite") } },
                    enabled = !busy,
                    primary = false,
                    modifier = Modifier.fillMaxWidth(),
                )
            }
        } else {
            NerfCard(contentPadding = PaddingValues(18.dp)) {
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                    Box(
                        modifier = Modifier
                            .size(40.dp)
                            .background(colors.accentSoft, RoundedCornerShape(13.dp))
                            .border(1.dp, colors.accent.copy(alpha = 0.16f), RoundedCornerShape(13.dp)),
                        contentAlignment = Alignment.Center,
                    ) {
                        NerfIcon(NerfIcon.Globe, colors.accentInk, size = 19.dp, stroke = 1.8.dp)
                    }
                    Column {
                        Text("Send across the internet", style = NerfType.cardTitle, color = colors.ink)
                        Text("Direct P2P · no server", style = NerfType.caption, color = colors.faint)
                    }
                }
                Spacer(Modifier.height(12.dp))
                Text(
                    "Pick files, create a signed invitation, and send the code to the other device. Files stay on this phone until the other side returns its response code.",
                    style = NerfType.bodySmall,
                    color = colors.muted,
                )
                Spacer(Modifier.height(14.dp))
                NerfButton(
                    text = "Choose files & create invitation",
                    onClick = onPickFiles,
                    enabled = !busy,
                    icon = NerfIcon.Upload,
                    modifier = Modifier.fillMaxWidth(),
                )
            }

            Spacer(Modifier.height(12.dp))

            NerfCard(contentPadding = PaddingValues(18.dp)) {
                Text("Have an invitation?", style = NerfType.cardTitle, color = colors.ink)
                Spacer(Modifier.height(4.dp))
                Text(
                    "Paste the NERF4-INVITE-1 code from the other device to accept it and get a response code to send back.",
                    style = NerfType.bodySmall,
                    color = colors.muted,
                )
                Spacer(Modifier.height(10.dp))
                NerfTextField(
                    value = inviteInput,
                    onValueChange = { inviteInput = it },
                    modifier = Modifier.fillMaxWidth(),
                    placeholder = "Paste the NERF4-INVITE-1 code here…",
                    enabled = !busy,
                    singleLine = false,
                    minLines = 3,
                    maxLines = 5,
                    mono = true,
                )
                Spacer(Modifier.height(12.dp))
                NerfButton(
                    text = "Accept invitation",
                    onClick = {
                        perform {
                            callNative("acceptInternetInvite", JSONObject().put("code", inviteInput.trim()))
                            inviteInput = ""
                            notify("Response code ready — send it back")
                        }
                    },
                    enabled = !busy && inviteInput.isNotBlank(),
                    primary = false,
                    icon = NerfIcon.ArrowDownRight,
                    modifier = Modifier.fillMaxWidth(),
                )
            }
        }

        if (resumable.isNotEmpty()) {
            Spacer(Modifier.height(24.dp))
            SectionHeader(
                title = "Resume an interrupted transfer",
                subtitle = "A fresh invite and response exchange continues from verified chunks.",
            )
            NerfCard(contentPadding = PaddingValues(horizontal = 14.dp, vertical = 4.dp)) {
                resumable.forEachIndexed { index, transfer ->
                    if (index > 0) HorizontalDivider(color = colors.border)
                    Row(
                        modifier = Modifier.fillMaxWidth().padding(vertical = 10.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        TransferStateGlyph(transfer.direction, transfer.status, boxSize = 40.dp)
                        Spacer(Modifier.width(11.dp))
                        Column(Modifier.weight(1f)) {
                            Text(
                                transfer.itemsTitle,
                                fontSize = 13.sp,
                                fontWeight = FontWeight.SemiBold,
                                color = colors.ink,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                            Spacer(Modifier.height(2.dp))
                            Text(
                                "To ${transfer.peerName} · ${formatBytes(transfer.totalBytes)} · interrupted",
                                style = NerfType.caption,
                                color = colors.muted,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                        }
                        Spacer(Modifier.width(8.dp))
                        NerfButton(
                            text = "Resume",
                            onClick = {
                                perform {
                                    callNative("createInternetResumeInvite", JSONObject().put("transferId", transfer.id))
                                    notify("Resume invitation ready")
                                }
                            },
                            enabled = !busy && outgoing == null,
                            primary = false,
                            compact = true,
                        )
                    }
                }
            }
        }

        Spacer(Modifier.height(20.dp))
        HintRow(
            "Connection codes contain only device identity and network addresses — never file names or contents. They expire after 10 minutes.",
            icon = NerfIcon.Lock,
            tint = colors.muted,
            modifier = Modifier.padding(horizontal = 4.dp),
        )
    }
}

@Composable
fun ReceiveScreen(
    incoming: List<IncomingItem>,
    files: List<SavedFileItem>,
    downloadDir: String,
    engine: JSONObject?,
    busy: Boolean,
    perform: (suspend () -> Unit) -> Unit,
    notify: (String) -> Unit,
    onOpenSettings: () -> Unit,
) {
    val colors = LocalNerfColors.current
    val discoveryEnabled = engine?.optBoolean("discoveryEnabled", false) == true
    val listenPort = engine?.optInt("listenPort", 0)

    ScreenColumn {
        PageHeader(
            title = "Receive files",
            subtitle = "When someone sends to this phone, you'll see exactly who is sending and what they want to share before anything is saved.",
        )

        if (incoming.isEmpty()) {
            if (discoveryEnabled) {
                EmptyStateCard(
                    title = "Ready when someone sends",
                    body = "Keep Nerf open on this phone. When someone nearby sends files, you'll see who is sending and what they want to share before anything is saved.",
                    art = true,
                )
                Spacer(Modifier.height(12.dp))
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.Center,
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Box(Modifier.size(6.dp).background(colors.success, CircleShape))
                    Spacer(Modifier.width(6.dp))
                    Text("Listening on port $listenPort · local Wi-Fi", style = NerfType.caption, color = colors.faint)
                }
            } else {
                EmptyStateCard(
                    title = "Nearby discovery is off",
                    body = "Turn it on so other devices can find this phone and Nerf can listen for incoming transfers.",
                    icon = NerfIcon.Wifi,
                    action = { NerfButton("Open network settings", onOpenSettings, compact = true, primary = false) },
                )
            }
        } else {
            incoming.forEachIndexed { index, request ->
                if (index > 0) Spacer(Modifier.height(14.dp))
                IncomingRequestCard(
                    request = request,
                    downloadDir = downloadDir,
                    enabled = !busy,
                    onDecline = {
                        perform {
                            callNative("respondToRequest", JSONObject().put("requestId", request.id).put("accept", false))
                            notify("Request declined")
                        }
                    },
                    onAccept = {
                        perform {
                            callNative("respondToRequest", JSONObject().put("requestId", request.id).put("accept", true))
                            notify("Saving files to Downloads/Nerf…")
                        }
                    },
                )
            }
        }

        Spacer(Modifier.height(24.dp))
        SectionHeader(
            title = "Saved files",
            subtitle = downloadDir,
            trailing = { Pill(pluralize(files.size, "file"), onSurface = true) },
        )
        if (files.isEmpty()) {
            NerfCard(contentPadding = PaddingValues(16.dp)) {
                Text(
                    "Nothing received yet. Accepted files are saved here after every chunk and the whole file verify.",
                    style = NerfType.bodySmall,
                    color = colors.muted,
                )
            }
        } else {
            NerfCard(contentPadding = PaddingValues(horizontal = 14.dp, vertical = 4.dp)) {
                files.forEachIndexed { index, file ->
                    if (index > 0) HorizontalDivider(color = colors.border)
                    Row(
                        modifier = Modifier.fillMaxWidth().padding(vertical = 9.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        FileGlyph("file", boxSize = 36.dp, tinted = false)
                        Spacer(Modifier.width(10.dp))
                        Text(
                            file.name,
                            modifier = Modifier.weight(1f),
                            fontSize = 13.sp,
                            fontWeight = FontWeight.Medium,
                            color = colors.ink,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                        Spacer(Modifier.width(8.dp))
                        Text(formatBytes(file.size), style = NerfType.caption, color = colors.muted)
                    }
                }
            }
        }
        Spacer(Modifier.height(12.dp))
        HintRow("Received files are verified end-to-end and stay on this phone. Nothing is uploaded to a cloud.")
    }
}

@Composable
private fun IncomingRequestCard(
    request: IncomingItem,
    downloadDir: String,
    enabled: Boolean,
    onDecline: () -> Unit,
    onAccept: () -> Unit,
) {
    val colors = LocalNerfColors.current
    val visibleItems = request.items.take(4)
    val extraItems = request.items.size - visibleItems.size
    val summary = itemsSummaryLine(request.items, request.totalFiles, request.folderCount, request.totalBytes)

    NerfCard(contentPadding = PaddingValues(18.dp)) {
        Row(verticalAlignment = Alignment.Top) {
            DeviceGlyph(request.fromPlatform, boxSize = 48.dp, iconSize = 21.dp)
            Spacer(Modifier.width(12.dp))
            Column(Modifier.weight(1f)) {
                Text("TRANSFER REQUEST", style = NerfType.eyebrow, color = colors.accentInk)
                Spacer(Modifier.height(3.dp))
                Text(
                    request.fromName,
                    fontSize = 19.sp,
                    lineHeight = 24.sp,
                    fontWeight = FontWeight.SemiBold,
                    letterSpacing = (-0.4).sp,
                    color = colors.ink,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                Spacer(Modifier.height(2.dp))
                Text("${platformLabel(request.fromPlatform)} · $summary", style = NerfType.caption, color = colors.muted)
            }
            Spacer(Modifier.width(8.dp))
            Pill("Local network", tone = StatusTone.Accent, dot = true, small = true)
        }

        Spacer(Modifier.height(14.dp))
        val listShape = RoundedCornerShape(16.dp)
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .background(colors.surface2.copy(alpha = 0.5f), listShape)
                .border(1.dp, colors.border, listShape)
                .padding(6.dp),
        ) {
            visibleItems.forEach { item ->
                Row(
                    modifier = Modifier.fillMaxWidth().padding(horizontal = 6.dp, vertical = 6.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Box(
                        modifier = Modifier
                            .size(32.dp)
                            .background(colors.surface, RoundedCornerShape(9.dp))
                            .border(1.dp, colors.border, RoundedCornerShape(9.dp)),
                        contentAlignment = Alignment.Center,
                    ) {
                        NerfIcon(
                            if (item.kind == "folder") NerfIcon.Folder else NerfIcon.File,
                            colors.muted,
                            size = 15.dp,
                            stroke = 1.8.dp,
                        )
                    }
                    Spacer(Modifier.width(9.dp))
                    Text(
                        item.name,
                        modifier = Modifier.weight(1f),
                        fontSize = 12.5.sp,
                        fontWeight = FontWeight.Medium,
                        color = colors.ink,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                    Spacer(Modifier.width(8.dp))
                    Text(
                        if (item.kind == "folder") "Folder" else formatBytes(item.sizeBytes),
                        style = NerfType.caption,
                        color = colors.muted,
                    )
                }
            }
            if (extraItems > 0) {
                Text(
                    "+ ${pluralize(extraItems, "more item")}",
                    style = NerfType.caption,
                    color = colors.faint,
                    modifier = Modifier.padding(start = 8.dp, top = 2.dp, bottom = 4.dp),
                )
            }
        }

        Spacer(Modifier.height(12.dp))
        Row(verticalAlignment = Alignment.Top) {
            NerfIcon(NerfIcon.Folder, colors.muted, size = 14.dp, stroke = 1.8.dp, modifier = Modifier.padding(top = 2.dp))
            Spacer(Modifier.width(7.dp))
            Text(
                buildString {
                    append("Will be saved to ")
                    append(downloadDir)
                },
                fontSize = 12.sp,
                lineHeight = 17.sp,
                color = colors.muted,
            )
        }

        Spacer(Modifier.height(14.dp))
        Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            NerfButton("Decline", onDecline, enabled = enabled, primary = false, modifier = Modifier.weight(1f))
            NerfButton("Accept & save", onAccept, enabled = enabled, icon = NerfIcon.Check, modifier = Modifier.weight(1f))
        }
        Spacer(Modifier.height(10.dp))
        HintRow("Nothing is saved until you accept. Accepted files are verified before they appear.", icon = NerfIcon.Shield, tint = colors.success)
    }
}
