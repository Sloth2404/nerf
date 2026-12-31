package com.nerf.transfer

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import org.json.JSONObject
import java.io.File
import kotlin.math.roundToInt

@Composable
fun TransfersScreen(
    transfers: List<TransferItem>,
    busy: Boolean,
    perform: (suspend () -> Unit) -> Unit,
    notify: (String) -> Unit,
    onSendFiles: () -> Unit,
    onResumeViaInvite: (TransferItem) -> Unit,
) {
    val colors = LocalNerfColors.current
    var filter by remember { mutableStateOf("all") }
    val active = transfers.filter { !isTerminal(it.status) }
    val finished = transfers.filter { isTerminal(it.status) }
    val shown = when (filter) {
        "active" -> active
        "finished" -> finished
        else -> transfers
    }

    ScreenColumn {
        PageHeader(
            title = "Transfers",
            subtitle = "Follow every file in motion — pause, resume, and verify in one quiet place.",
        )

        if (transfers.isEmpty()) {
            EmptyStateCard(
                title = "Nothing in motion",
                body = "Transfers you start or receive appear here with live progress, pause and resume controls, verification status and a retry option if a connection drops.",
                icon = NerfIcon.Transfers,
                action = { NerfButton("Send files", onSendFiles, primary = false, compact = true, icon = NerfIcon.Send) },
            )
        } else {
            SegmentedControl(
                options = listOf(
                    "all" to "All ${transfers.size}",
                    "active" to "Active ${active.size}",
                    "finished" to "Finished ${finished.size}",
                ),
                selected = filter,
                onSelect = { filter = it },
                modifier = Modifier.fillMaxWidth(),
            )
            Spacer(Modifier.height(10.dp))
            Text(
                "This session only. Finished transfers are kept in History on this phone.",
                style = NerfType.caption,
                color = colors.faint,
                modifier = Modifier.fillMaxWidth().padding(horizontal = 4.dp),
            )
            Spacer(Modifier.height(12.dp))
            if (shown.isEmpty()) {
                EmptyStateCard(
                    title = if (filter == "active") "No active transfers" else "Nothing finished yet",
                    body = if (filter == "active") "Everything in this session has finished. Check History for completed transfers." else "Finished transfers will show up here as soon as they complete.",
                    icon = NerfIcon.Transfers,
                )
            } else {
                shown.forEachIndexed { index, transfer ->
                    if (index > 0) Spacer(Modifier.height(12.dp))
                    TransferCard(
                        transfer = transfer,
                        enabled = !busy,
                        onAction = { method, message ->
                            perform {
                                callNative(method, JSONObject().put("transferId", transfer.id))
                                notify(message)
                            }
                        },
                        onResumeViaInvite = { onResumeViaInvite(transfer) },
                    )
                }
            }
        }
    }
}

@Composable
private fun TransferCard(
    transfer: TransferItem,
    enabled: Boolean,
    onAction: (String, String) -> Unit,
    onResumeViaInvite: () -> Unit,
) {
    val colors = LocalNerfColors.current
    val terminal = isTerminal(transfer.status)
    val fraction = when {
        transfer.totalBytes > 0 -> (transfer.transferredBytes.toDouble() / transfer.totalBytes).toFloat()
        transfer.status == "completed" -> 1f
        else -> 0f
    }.coerceIn(0f, 1f)
    val tone = statusTone(transfer.status)
    val progressColor = when {
        transfer.status == "failed" || transfer.status == "rejected" -> colors.danger
        transfer.status == "completed" -> colors.success
        transfer.status == "paused" -> colors.warning
        else -> colors.accentSolid
    }
    val percent = (fraction * 100f).roundToInt()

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
            if (transfer.canResume && transfer.direction == "send" && transfer.route != "internet") {
                actions += "retryTransfer" to "Retry"
            }
            if (transfer.canResume && transfer.direction == "receive") {
                actions += "discardPartial" to "Discard partial"
            }
        }
    }
    val resumeViaInvite = transfer.status == "failed" && transfer.canResume &&
        transfer.direction == "send" && transfer.route == "internet"

    NerfCard(contentPadding = PaddingValues(16.dp)) {
        Row(verticalAlignment = Alignment.Top) {
            TransferStateGlyph(transfer.direction, transfer.status, boxSize = 44.dp)
            Spacer(Modifier.width(12.dp))
            Column(Modifier.weight(1f)) {
                Text(
                    transfer.itemsTitle,
                    fontSize = 15.sp,
                    fontWeight = FontWeight.SemiBold,
                    letterSpacing = (-0.2).sp,
                    color = colors.ink,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                Spacer(Modifier.height(3.dp))
                Text(
                    "${if (transfer.direction == "send") "To" else "From"} ${transfer.peerName} · ${platformLabel(transfer.peerPlatform)}",
                    style = NerfType.caption,
                    color = colors.muted,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
            Spacer(Modifier.width(8.dp))
            Column(horizontalAlignment = Alignment.End) {
                Pill(statusLabel(transfer.status, transfer.direction, transfer.pausedBy), tone, small = true)
                Spacer(Modifier.height(5.dp))
                TransportPills(transfer.connectionMethod, transfer.route)
            }
        }

        Spacer(Modifier.height(12.dp))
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
                    .fillMaxHeight()
                    .clip(RoundedCornerShape(50))
                    .background(progressColor),
            )
        }
        Spacer(Modifier.height(8.dp))
        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.Top) {
            Column(Modifier.weight(1f)) {
                Text(
                    "${formatBytes(transfer.transferredBytes)} of ${formatBytes(transfer.totalBytes)}",
                    fontSize = 11.5.sp,
                    lineHeight = 16.sp,
                    fontWeight = FontWeight.Medium,
                    color = colors.muted,
                )
                val detail = transfer.message ?: when {
                    transfer.status == "completed" && transfer.direction == "receive" && !transfer.saveDir.isNullOrBlank() ->
                        "Saved to ${transfer.saveDir}"
                    transfer.status == "completed" && transfer.direction == "receive" -> "Verified and saved on this phone."
                    transfer.status == "completed" -> "Delivered and verified by the recipient."
                    transfer.status == "failed" -> "The connection dropped. Verified chunks are kept for resume."
                    else -> null
                }
                if (detail != null) {
                    Spacer(Modifier.height(2.dp))
                    Text(
                        detail,
                        fontSize = 11.5.sp,
                        lineHeight = 17.sp,
                        color = if (transfer.status == "failed" || transfer.status == "rejected") colors.danger else colors.muted,
                    )
                }
            }
            Spacer(Modifier.width(10.dp))
            Column(horizontalAlignment = Alignment.End) {
                Text(
                    "${transfer.completedFiles} of ${transfer.totalFiles} files",
                    style = NerfType.caption,
                    color = colors.muted,
                )
                Spacer(Modifier.height(1.dp))
                Text("$percent%", style = NerfType.caption, color = colors.faint)
                if (transfer.status == "transferring" && transfer.speed > 0) {
                    Spacer(Modifier.height(1.dp))
                    Text("${formatBytes(transfer.speed)}/s", style = NerfType.caption, color = colors.faint)
                }
            }
        }

        if (actions.isNotEmpty() || resumeViaInvite) {
            Spacer(Modifier.height(10.dp))
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(8.dp, Alignment.End),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                actions.forEach { (method, label) ->
                    val message = when (method) {
                        "pauseTransfer" -> "Transfer paused"
                        "resumeTransfer" -> "Transfer resumed"
                        "cancelTransfer" -> "Transfer canceled"
                        "retryTransfer" -> "Retrying from the last verified chunk"
                        "discardPartial" -> "Partial files discarded"
                        else -> label
                    }
                    val primaryAction = method == "resumeTransfer" || method == "retryTransfer"
                    NerfButton(
                        text = label,
                        onClick = { onAction(method, message) },
                        enabled = enabled,
                        primary = primaryAction,
                        compact = true,
                        icon = when (method) {
                            "pauseTransfer" -> NerfIcon.Pause
                            "resumeTransfer" -> NerfIcon.Play
                            "retryTransfer" -> NerfIcon.Refresh
                            else -> null
                        },
                    )
                }
                if (resumeViaInvite) {
                    NerfButton(
                        text = "Resume via invitation",
                        onClick = onResumeViaInvite,
                        enabled = enabled,
                        primary = false,
                        compact = true,
                        icon = NerfIcon.Globe,
                    )
                }
            }
        }
    }
}

@Composable
fun HistoryScreen(
    history: List<HistoryItem>,
    onSendAgain: (HistoryItem) -> Unit,
    onSendFiles: () -> Unit,
) {
    val colors = LocalNerfColors.current
    var filter by remember { mutableStateOf("all") }
    val sentCount = history.count { it.direction == "send" }
    val receivedCount = history.size - sentCount
    val shown = history.filter {
        when (filter) {
            "sent" -> it.direction == "send"
            "received" -> it.direction == "receive"
            else -> true
        }
    }

    ScreenColumn {
        PageHeader(
            title = "History",
            subtitle = "A private record of files you've sent and received, kept only on this phone.",
        )

        if (history.isEmpty()) {
            EmptyStateCard(
                title = "No history yet",
                body = "Files you send or receive will appear here, stored only on this phone.",
                icon = NerfIcon.Clock,
                action = { NerfButton("Send files", onSendFiles, primary = false, compact = true, icon = NerfIcon.Send) },
            )
        } else {
            SegmentedControl(
                options = listOf(
                    "all" to "All ${history.size}",
                    "sent" to "Sent $sentCount",
                    "received" to "Received $receivedCount",
                ),
                selected = filter,
                onSelect = { filter = it },
                modifier = Modifier.fillMaxWidth(),
            )
            Spacer(Modifier.height(10.dp))
            Text(
                "Stored only on this phone · ${pluralize(history.size, "transfer")}",
                style = NerfType.caption,
                color = colors.faint,
                modifier = Modifier.fillMaxWidth().padding(horizontal = 4.dp),
            )
            Spacer(Modifier.height(12.dp))
            if (shown.isEmpty()) {
                EmptyStateCard(
                    title = if (filter == "sent") "Nothing sent yet" else "Nothing received yet",
                    body = "Transfers that finish on this phone will show up here.",
                    icon = NerfIcon.Clock,
                )
            } else {
                shown.forEachIndexed { index, record ->
                    if (index > 0) Spacer(Modifier.height(12.dp))
                    HistoryCard(record = record, onSendAgain = { onSendAgain(record) })
                }
            }
            Spacer(Modifier.height(16.dp))
            HintRow(
                "History is stored locally and never uploaded. “Send again” re-stages the original files if they are still on this phone.",
                icon = NerfIcon.Shield,
                tint = colors.success,
                modifier = Modifier.padding(horizontal = 4.dp),
            )
        }
    }
}

@Composable
private fun HistoryCard(record: HistoryItem, onSendAgain: () -> Unit) {
    val colors = LocalNerfColors.current
    val hasSources = record.direction == "send" && record.sourcePaths.any { path -> File(path).exists() }
    NerfCard(contentPadding = PaddingValues(16.dp)) {
        Row(verticalAlignment = Alignment.Top) {
            TransferStateGlyph(record.direction, record.status, boxSize = 42.dp)
            Spacer(Modifier.width(12.dp))
            Column(Modifier.weight(1f)) {
                Text(
                    record.itemsTitle,
                    fontSize = 14.5.sp,
                    fontWeight = FontWeight.SemiBold,
                    letterSpacing = (-0.2).sp,
                    color = colors.ink,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                Spacer(Modifier.height(3.dp))
                Text(
                    "${if (record.direction == "send") "To" else "From"} ${record.peerName} · ${platformLabel(record.peerPlatform)}",
                    style = NerfType.caption,
                    color = colors.muted,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
            Spacer(Modifier.width(8.dp))
            Pill(statusLabel(record.status, record.direction), statusTone(record.status), small = true)
        }
        Spacer(Modifier.height(10.dp))
        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
            Text(
                "${formatDateTime(record.finishedAtUnixMs)} · ${formatBytes(record.totalBytes)} · ${pluralize(record.totalFiles, "file")}",
                style = NerfType.caption,
                color = colors.faint,
                modifier = Modifier.weight(1f),
            )
            Spacer(Modifier.width(8.dp))
            TransportPills(record.connectionMethod, record.route)
        }
        if (!record.message.isNullOrBlank() && record.status != "completed") {
            Spacer(Modifier.height(6.dp))
            Text(record.message, style = NerfType.caption, color = if (record.status == "failed" || record.status == "rejected") colors.danger else colors.muted)
        }
        if (hasSources) {
            Spacer(Modifier.height(10.dp))
            NerfButton(
                text = "Send again",
                onClick = onSendAgain,
                primary = false,
                compact = true,
                icon = NerfIcon.Refresh,
            )
        }
    }
}
