package com.nerf.transfer

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp

/** Line icons drawn locally so the Android shell needs no extra icon dependency. */
enum class NerfIcon {
    Home,
    Send,
    Globe,
    Inbox,
    Transfers,
    Clock,
    Settings,
    ChevronRight,
    Check,
    Copy,
    Shield,
    Folder,
    File,
    ArrowUpRight,
    ArrowDownRight,
    Download,
    Upload,
    Wifi,
    Radar,
    Plus,
    Close,
    Pause,
    Play,
    Refresh,
    Menu,
    Monitor,
    Phone,
    Lock,
    Info,
    Sparkles,
    Image,
    Video,
    Apps,
    Clipboard,
}

@Composable
fun NerfIcon(
    kind: NerfIcon,
    tint: Color,
    modifier: Modifier = Modifier,
    size: Dp = 18.dp,
    stroke: Dp = 1.8.dp,
) {
    Canvas(modifier.size(size)) {
        val u = this.size.minDimension / 24f
        val sw = stroke.toPx().coerceAtLeast(1.2f)

        fun pt(x: Float, y: Float) = Offset(x * u, y * u)
        fun line(x1: Float, y1: Float, x2: Float, y2: Float) =
            drawLine(tint, pt(x1, y1), pt(x2, y2), strokeWidth = sw, cap = StrokeCap.Round)

        fun Path.m(x: Float, y: Float) = moveTo(x * u, y * u)
        fun Path.l(x: Float, y: Float) = lineTo(x * u, y * u)
        fun Path.q(cx: Float, cy: Float, x: Float, y: Float) = quadraticBezierTo(cx * u, cy * u, x * u, y * u)

        fun strokePath(path: Path) =
            drawPath(path, tint, style = Stroke(width = sw, cap = StrokeCap.Round, join = StrokeJoin.Round))

        fun fillPath(path: Path) = drawPath(path, tint)

        fun circle(cx: Float, cy: Float, r: Float, fill: Boolean = false) =
            drawCircle(tint, r * u, pt(cx, cy), style = if (fill) androidx.compose.ui.graphics.drawscope.Fill else Stroke(sw))

        fun arc(cx: Float, cy: Float, r: Float, start: Float, sweep: Float) =
            drawArc(
                color = tint,
                startAngle = start,
                sweepAngle = sweep,
                useCenter = false,
                topLeft = pt(cx - r, cy - r),
                size = Size(2 * r * u, 2 * r * u),
                style = Stroke(width = sw, cap = StrokeCap.Round),
            )

        when (kind) {
            NerfIcon.Home -> {
                strokePath(Path().apply { m(3f, 11f); l(12f, 3.2f); l(21f, 11f) })
                strokePath(Path().apply { m(5.4f, 9.4f); l(5.4f, 20f); l(18.6f, 20f); l(18.6f, 9.4f) })
                strokePath(Path().apply { m(10f, 20f); l(10f, 14.2f); l(14f, 14.2f); l(14f, 20f) })
            }
            NerfIcon.Send -> {
                strokePath(Path().apply { m(21f, 3f); l(3f, 10.4f); l(10.4f, 13.6f); l(13.6f, 21f); l(21f, 3f) })
                line(10.4f, 13.6f, 21f, 3f)
            }
            NerfIcon.Globe -> {
                circle(12f, 12f, 9f)
                drawOval(tint, pt(8f, 3f), Size(8f * u, 18f * u), style = Stroke(sw))
                line(3f, 12f, 21f, 12f)
                line(5f, 7.6f, 19f, 7.6f)
                line(5f, 16.4f, 19f, 16.4f)
            }
            NerfIcon.Inbox -> {
                strokePath(Path().apply { m(4f, 13f); l(6.5f, 5f); l(17.5f, 5f); l(20f, 13f); l(20f, 19f); l(4f, 19f); l(4f, 13f) })
                strokePath(Path().apply { m(4f, 13f); l(9f, 13f); l(10.4f, 15.4f); l(13.6f, 15.4f); l(15f, 13f); l(20f, 13f) })
            }
            NerfIcon.Transfers -> {
                line(4f, 8f, 20f, 8f)
                strokePath(Path().apply { m(16f, 4f); l(20f, 8f); l(16f, 12f) })
                line(20f, 16f, 4f, 16f)
                strokePath(Path().apply { m(8f, 12f); l(4f, 16f); l(8f, 20f) })
            }
            NerfIcon.Clock -> {
                circle(12f, 12f, 9f)
                strokePath(Path().apply { m(12f, 7f); l(12f, 12f); l(15.6f, 14.2f) })
            }
            NerfIcon.Settings -> {
                circle(12f, 12f, 6.7f)
                circle(12f, 12f, 2.7f)
                for (i in 0 until 8) {
                    val a = Math.toRadians(i * 45.0)
                    val c = kotlin.math.cos(a).toFloat()
                    val s = kotlin.math.sin(a).toFloat()
                    line(12f + c * 6.9f, 12f + s * 6.9f, 12f + c * 9.4f, 12f + s * 9.4f)
                }
            }
            NerfIcon.ChevronRight -> strokePath(Path().apply { m(9f, 5f); l(16f, 12f); l(9f, 19f) })
            NerfIcon.Check -> strokePath(Path().apply { m(4.6f, 12.4f); l(9.5f, 17.4f); l(19.4f, 6.6f) })
            NerfIcon.Copy -> {
                drawRoundRect(
                    color = tint,
                    topLeft = pt(8.6f, 8.6f),
                    size = Size(11.4f * u, 11.4f * u),
                    cornerRadius = CornerRadius(2.6f * u, 2.6f * u),
                    style = Stroke(sw),
                )
                strokePath(Path().apply {
                    m(5.6f, 15.4f); l(5.2f, 15.4f); q(4f, 15.4f, 4f, 14.2f); l(4f, 5.2f)
                    q(4f, 4f, 5.2f, 4f); l(14.2f, 4f); q(15.4f, 4f, 15.4f, 5.2f); l(15.4f, 5.6f)
                })
            }
            NerfIcon.Shield -> {
                strokePath(Path().apply {
                    m(12f, 3f); l(19f, 5.8f); l(19f, 11.4f)
                    q(19f, 17.4f, 12f, 21f)
                    q(5f, 17.4f, 5f, 11.4f); l(5f, 5.8f); l(12f, 3f)
                })
                strokePath(Path().apply { m(9f, 12f); l(11.2f, 14.2f); l(15.2f, 9.8f) })
            }
            NerfIcon.Folder -> {
                strokePath(Path().apply {
                    m(3f, 7.5f); q(3f, 5.5f, 5f, 5.5f); l(9.2f, 5.5f); l(11.2f, 8f); l(19f, 8f)
                    q(21f, 8f, 21f, 10f); l(21f, 17.5f); q(21f, 19.5f, 19f, 19.5f); l(5f, 19.5f)
                    q(3f, 19.5f, 3f, 17.5f); l(3f, 7.5f)
                })
            }
            NerfIcon.File -> {
                strokePath(Path().apply {
                    m(6.5f, 3f); l(13.5f, 3f); l(18f, 7.5f); l(18f, 20f); q(18f, 21f, 17f, 21f)
                    l(6.5f, 21f); q(5.5f, 21f, 5.5f, 20f); l(5.5f, 4f); q(5.5f, 3f, 6.5f, 3f)
                })
                strokePath(Path().apply { m(13.5f, 3f); l(13.5f, 7.5f); l(18f, 7.5f) })
            }
            NerfIcon.ArrowUpRight -> {
                line(7f, 17f, 17f, 7f)
                strokePath(Path().apply { m(9f, 7f); l(17f, 7f); l(17f, 15f) })
            }
            NerfIcon.ArrowDownRight -> {
                line(7f, 7f, 17f, 17f)
                strokePath(Path().apply { m(17f, 9f); l(17f, 17f); l(9f, 17f) })
            }
            NerfIcon.Download -> {
                line(12f, 3f, 12f, 15f)
                strokePath(Path().apply { m(7f, 10f); l(12f, 15f); l(17f, 10f) })
                line(4f, 20f, 20f, 20f)
            }
            NerfIcon.Upload -> {
                line(12f, 16f, 12f, 4f)
                strokePath(Path().apply { m(7f, 9f); l(12f, 4f); l(17f, 9f) })
                line(4f, 20f, 20f, 20f)
            }
            NerfIcon.Wifi -> {
                arc(12f, 18f, 9f, 225f, 90f)
                arc(12f, 18f, 5.8f, 225f, 90f)
                circle(12f, 18f, 1.2f, fill = true)
            }
            NerfIcon.Radar -> {
                circle(12f, 12f, 9f)
                circle(12f, 12f, 5f)
                circle(12f, 12f, 1.4f, fill = true)
            }
            NerfIcon.Plus -> {
                line(12f, 5f, 12f, 19f)
                line(5f, 12f, 19f, 12f)
            }
            NerfIcon.Close -> {
                line(6f, 6f, 18f, 18f)
                line(18f, 6f, 6f, 18f)
            }
            NerfIcon.Pause -> {
                drawRoundRect(tint, pt(7f, 5f), Size(3.2f * u, 14f * u), CornerRadius(1.6f * u, 1.6f * u))
                drawRoundRect(tint, pt(13.8f, 5f), Size(3.2f * u, 14f * u), CornerRadius(1.6f * u, 1.6f * u))
            }
            NerfIcon.Play -> fillPath(Path().apply { m(8f, 5f); l(19f, 12f); l(8f, 19f); close() })
            NerfIcon.Refresh -> {
                arc(12f, 12f, 8f, -40f, 280f)
                strokePath(Path().apply { m(10.6f, 3.4f); l(8f, 5.1f); l(9.8f, 7.8f) })
            }
            NerfIcon.Menu -> {
                line(4f, 7f, 20f, 7f)
                line(4f, 12f, 20f, 12f)
                line(4f, 17f, 20f, 17f)
            }
            NerfIcon.Monitor -> {
                drawRoundRect(
                    color = tint,
                    topLeft = pt(3f, 4.5f),
                    size = Size(18f * u, 12f * u),
                    cornerRadius = CornerRadius(2.2f * u, 2.2f * u),
                    style = Stroke(sw),
                )
                line(12f, 16.5f, 12f, 20f)
                line(8f, 20f, 16f, 20f)
            }
            NerfIcon.Phone -> {
                drawRoundRect(
                    color = tint,
                    topLeft = pt(7f, 2.5f),
                    size = Size(10f * u, 19f * u),
                    cornerRadius = CornerRadius(2.6f * u, 2.6f * u),
                    style = Stroke(sw),
                )
                line(10.5f, 18.4f, 13.5f, 18.4f)
            }
            NerfIcon.Lock -> {
                drawRoundRect(
                    color = tint,
                    topLeft = pt(5f, 10.6f),
                    size = Size(14f * u, 9.4f * u),
                    cornerRadius = CornerRadius(2.6f * u, 2.6f * u),
                    style = Stroke(sw),
                )
                arc(12f, 10.6f, 4f, 180f, 180f)
                line(12f, 14.2f, 12f, 16.8f)
            }
            NerfIcon.Info -> {
                circle(12f, 12f, 9f)
                line(12f, 11f, 12f, 16.6f)
                circle(12f, 7.6f, 1.1f, fill = true)
            }
            NerfIcon.Sparkles -> fillPath(Path().apply {
                m(12f, 2.5f); l(13.9f, 9.1f); l(20.5f, 11f); l(13.9f, 12.9f)
                l(12f, 19.5f); l(10.1f, 12.9f); l(3.5f, 11f); l(10.1f, 9.1f); close()
            })
            NerfIcon.Image -> {
                drawRoundRect(
                    color = tint,
                    topLeft = pt(3f, 4f),
                    size = Size(18f * u, 16f * u),
                    cornerRadius = CornerRadius(2.8f * u, 2.8f * u),
                    style = Stroke(sw),
                )
                circle(8.2f, 9.2f, 1.5f, fill = true)
                strokePath(Path().apply { m(4f, 17.4f); l(9.2f, 12.4f); l(12.6f, 15.6f); l(15.4f, 12.9f); l(20f, 17.4f) })
            }
            NerfIcon.Video -> {
                drawRoundRect(
                    color = tint,
                    topLeft = pt(3f, 6.5f),
                    size = Size(12.5f * u, 11f * u),
                    cornerRadius = CornerRadius(2.4f * u, 2.4f * u),
                    style = Stroke(sw),
                )
                strokePath(Path().apply { m(15.5f, 10.6f); l(21f, 7.4f); l(21f, 16.6f); l(15.5f, 13.4f) })
            }
            NerfIcon.Apps -> {
                val r = CornerRadius(2f * u, 2f * u)
                for (cy in listOf(4f, 13.5f)) {
                    for (cx in listOf(4f, 13.5f)) {
                        drawRoundRect(
                            color = tint,
                            topLeft = pt(cx, cy),
                            size = Size(6.5f * u, 6.5f * u),
                            cornerRadius = r,
                            style = Stroke(sw),
                        )
                    }
                }
            }
            NerfIcon.Clipboard -> {
                drawRoundRect(
                    color = tint,
                    topLeft = pt(5f, 5f),
                    size = Size(14f * u, 16f * u),
                    cornerRadius = CornerRadius(2.6f * u, 2.6f * u),
                    style = Stroke(sw),
                )
                drawRoundRect(
                    color = tint,
                    topLeft = pt(8.6f, 2.8f),
                    size = Size(6.8f * u, 4.2f * u),
                    cornerRadius = CornerRadius(1.5f * u, 1.5f * u),
                    style = Stroke(sw),
                )
                line(8.5f, 11.4f, 15.5f, 11.4f)
                line(8.5f, 15.2f, 13.6f, 15.2f)
            }
        }
    }
}
