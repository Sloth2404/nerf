package com.nerf.transfer

import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Surface
import androidx.compose.material3.Switch
import androidx.compose.material3.SwitchDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.scale
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.PathEffect
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.rotate
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.delay
import kotlin.math.cos
import kotlin.math.sin

@Composable
fun NerfLogo(size: Dp, modifier: Modifier = Modifier) {
    Image(
        painter = painterResource(id = R.drawable.ic_nerf_mark),
        contentDescription = "Nerf",
        modifier = modifier.size(size),
    )
}

/**
 * The Windows card surface: white, hairline border, large corner radius and a soft lift.
 */
@Composable
fun NerfCard(
    modifier: Modifier = Modifier,
    onClick: (() -> Unit)? = null,
    shape: androidx.compose.ui.graphics.Shape = RoundedCornerShape(24.dp),
    color: Color = LocalNerfColors.current.surface,
    borderColor: Color = LocalNerfColors.current.border,
    elevation: Dp = 5.dp,
    contentPadding: PaddingValues = PaddingValues(18.dp),
    content: @Composable ColumnScope.() -> Unit,
) {
    val base = modifier
        .shadow(
            elevation = elevation,
            shape = shape,
            clip = false,
            ambientColor = Color(0x12000000),
            spotColor = Color(0x1A000000),
        )
        .background(color, shape)
        .border(1.dp, borderColor, shape)
    val interactive = if (onClick != null) {
        base.clip(shape).clickable(role = Role.Button, onClick = onClick)
    } else {
        base
    }
    Column(modifier = interactive.padding(contentPadding), content = content)
}

@Composable
fun IconActionButton(
    icon: NerfIcon,
    contentDescription: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    tint: Color = LocalNerfColors.current.muted,
    size: Dp = 40.dp,
    iconSize: Dp = 20.dp,
) {
    Box(
        modifier = modifier
            .size(size)
            .clip(CircleShape)
            .clickable(role = Role.Button, onClick = onClick)
            .semantics { this.contentDescription = contentDescription },
        contentAlignment = Alignment.Center,
    ) {
        NerfIcon(icon, tint, size = iconSize, stroke = 1.9.dp)
    }
}

@Composable
fun NerfButton(
    text: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    primary: Boolean = true,
    enabled: Boolean = true,
    icon: NerfIcon? = null,
    compact: Boolean = false,
    width: Dp? = null,
) {
    val colors = LocalNerfColors.current
    val shape = RoundedCornerShape(50)
    val container = when {
        primary && enabled -> colors.accentSolid
        primary -> colors.surface2
        else -> colors.surface
    }
    val content = when {
        primary && enabled -> Color.White
        !enabled -> colors.faint
        else -> colors.ink
    }
    val height = if (compact) 34.dp else 44.dp
    val horizontal = if (compact) 13.dp else 18.dp
    Surface(
        onClick = onClick,
        enabled = enabled,
        modifier = modifier.then(if (width != null) Modifier.width(width) else Modifier).height(height),
        shape = shape,
        color = container,
        contentColor = content,
        border = if (primary) null else BorderStroke(1.dp, colors.border),
        tonalElevation = 0.dp,
        shadowElevation = when {
            !enabled -> 0.dp
            primary -> 2.dp
            else -> 1.dp
        },
    ) {
        Row(
            modifier = Modifier.fillMaxHeight().padding(horizontal = horizontal),
            horizontalArrangement = Arrangement.Center,
            verticalAlignment = Alignment.CenterVertically,
        ) {
            if (icon != null) {
                NerfIcon(icon, content, size = if (compact) 14.dp else 16.dp, stroke = 2.dp)
                Spacer(Modifier.width(6.dp))
            }
            Text(
                text = text,
                fontSize = if (compact) 12.5.sp else 13.5.sp,
                fontWeight = FontWeight.SemiBold,
                letterSpacing = (-0.1).sp,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
    }
}

@Composable
fun LinkButton(
    text: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    icon: NerfIcon? = NerfIcon.ChevronRight,
    enabled: Boolean = true,
) {
    val colors = LocalNerfColors.current
    val fg = if (enabled) colors.accentInk else colors.faint
    Row(
        modifier = modifier
            .clip(RoundedCornerShape(8.dp))
            .clickable(enabled = enabled, role = Role.Button, onClick = onClick)
            .padding(horizontal = 4.dp, vertical = 4.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(2.dp),
    ) {
        Text(text, fontSize = 12.5.sp, fontWeight = FontWeight.SemiBold, color = fg)
        if (icon != null) NerfIcon(icon, fg, size = 13.dp, stroke = 2.dp)
    }
}

private fun toneColors(tone: StatusTone, colors: NerfColors): Pair<Color, Color> = when (tone) {
    StatusTone.Success -> colors.successSoft to colors.successInk
    StatusTone.Accent -> colors.accentSoft to colors.accentInk
    StatusTone.Danger -> colors.dangerSoft to colors.danger
    StatusTone.Warning -> colors.warningSoft to colors.warningInk
    StatusTone.Neutral -> colors.surface2 to colors.muted
}

private fun toneDot(tone: StatusTone, colors: NerfColors): Color = when (tone) {
    StatusTone.Success -> colors.success
    StatusTone.Accent -> colors.accent
    StatusTone.Danger -> colors.danger
    StatusTone.Warning -> colors.warning
    StatusTone.Neutral -> colors.faint
}

@Composable
fun Pill(
    text: String,
    tone: StatusTone = StatusTone.Neutral,
    modifier: Modifier = Modifier,
    dot: Boolean = false,
    onSurface: Boolean = false,
    small: Boolean = false,
) {
    val colors = LocalNerfColors.current
    val (bg, fg) = if (onSurface) colors.surface to colors.muted else toneColors(tone, colors)
    val shape = RoundedCornerShape(50)
    Row(
        modifier = modifier
            .background(bg, shape)
            .border(1.dp, colors.border, shape)
            .padding(horizontal = if (small) 8.dp else 10.dp, vertical = if (small) 3.dp else 5.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(5.dp),
    ) {
        if (dot) {
            Box(Modifier.size(6.dp).background(toneDot(tone, colors), CircleShape))
        }
        Text(
            text = text,
            fontSize = if (small) 10.sp else 10.5.sp,
            lineHeight = if (small) 12.sp else 13.sp,
            fontWeight = FontWeight.SemiBold,
            letterSpacing = 0.1.sp,
            color = fg,
            maxLines = 1,
        )
    }
}

@Composable
fun TrustedBadge(modifier: Modifier = Modifier) {
    val colors = LocalNerfColors.current
    Row(
        modifier = modifier
            .background(colors.successSoft, RoundedCornerShape(50))
            .border(1.dp, colors.success.copy(alpha = 0.22f), RoundedCornerShape(50))
            .padding(horizontal = 8.dp, vertical = 3.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        NerfIcon(NerfIcon.Shield, colors.successInk, size = 11.dp, stroke = 2.2.dp)
        Text("Trusted", fontSize = 10.sp, fontWeight = FontWeight.SemiBold, color = colors.successInk, maxLines = 1)
    }
}

@Composable
fun MethodChip(text: String, modifier: Modifier = Modifier) {
    val colors = LocalNerfColors.current
    Text(
        text = text.uppercase(),
        modifier = modifier
            .background(colors.surface2, RoundedCornerShape(6.dp))
            .border(1.dp, colors.border, RoundedCornerShape(6.dp))
            .padding(horizontal = 5.dp, vertical = 2.dp),
        fontSize = 9.5.sp,
        lineHeight = 11.sp,
        fontWeight = FontWeight.SemiBold,
        letterSpacing = 0.3.sp,
        color = colors.muted,
        maxLines = 1,
    )
}

@Composable
fun MethodChips(methods: List<String>, modifier: Modifier = Modifier) {
    val labels = methods.map { it.uppercase() }.ifEmpty { listOf("LAN") }
    Row(modifier = modifier, horizontalArrangement = Arrangement.spacedBy(4.dp)) {
        labels.forEach { MethodChip(it) }
    }
}

@Composable
fun TransportPills(method: String?, route: String, modifier: Modifier = Modifier) {
    Row(modifier = modifier, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
        val label = methodLabel(method)
        if (label != null) {
            Pill(label, tone = StatusTone.Success, dot = true, small = true)
        }
        if (route == "internet") {
            Pill("Internet", tone = StatusTone.Accent, dot = true, small = true)
        }
    }
}

@Composable
fun SegmentedControl(
    options: List<Pair<String, String>>,
    selected: String,
    onSelect: (String) -> Unit,
    modifier: Modifier = Modifier,
) {
    val colors = LocalNerfColors.current
    val outer = RoundedCornerShape(12.dp)
    Row(
        modifier = modifier
            .background(colors.surface2, outer)
            .border(1.dp, colors.border, outer)
            .padding(3.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        options.forEach { (value, label) ->
            val active = value == selected
            val shape = RoundedCornerShape(9.dp)
            Box(
                modifier = Modifier
                    .weight(1f)
                    .height(32.dp)
                    .clip(shape)
                    .background(if (active) colors.surface else Color.Transparent)
                    .then(if (active) Modifier.border(1.dp, colors.border, shape) else Modifier)
                    .clickable(role = Role.Tab) { onSelect(value) },
                contentAlignment = Alignment.Center,
            ) {
                Text(
                    text = label,
                    fontSize = 12.sp,
                    fontWeight = if (active) FontWeight.SemiBold else FontWeight.Medium,
                    color = if (active) colors.ink else colors.muted,
                    maxLines = 1,
                )
            }
        }
    }
}

@Composable
fun NerfTextField(
    value: String,
    onValueChange: (String) -> Unit,
    modifier: Modifier = Modifier,
    placeholder: String = "",
    enabled: Boolean = true,
    singleLine: Boolean = true,
    minLines: Int = 1,
    maxLines: Int = if (singleLine) 1 else 6,
    mono: Boolean = false,
    textSize: Int = 13,
) {
    val colors = LocalNerfColors.current
    val shape = RoundedCornerShape(14.dp)
    val textStyle = TextStyle(
        color = colors.ink,
        fontSize = textSize.sp,
        lineHeight = (textSize + 6).sp,
        fontFamily = if (mono) FontFamily.Monospace else FontFamily.Default,
    )
    BasicTextField(
        value = value,
        onValueChange = onValueChange,
        enabled = enabled,
        singleLine = singleLine,
        minLines = minLines,
        maxLines = maxLines,
        textStyle = textStyle,
        cursorBrush = SolidColor(colors.accent),
        modifier = modifier,
        decorationBox = { inner ->
            Box(
                modifier = Modifier
                    .fillMaxWidth()
                    .background(colors.surface2.copy(alpha = 0.72f), shape)
                    .border(1.dp, colors.border, shape)
                    .padding(horizontal = 13.dp, vertical = if (singleLine) 11.dp else 10.dp),
            ) {
                if (value.isEmpty() && placeholder.isNotEmpty()) {
                    Text(
                        text = placeholder,
                        color = colors.faint,
                        fontSize = textSize.sp,
                        lineHeight = (textSize + 6).sp,
                        fontFamily = if (mono) FontFamily.Monospace else FontFamily.Default,
                        maxLines = if (singleLine) 1 else 2,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
                inner()
            }
        },
    )
}

@Composable
fun NerfSwitch(
    checked: Boolean,
    onCheckedChange: (Boolean) -> Unit,
    enabled: Boolean = true,
    modifier: Modifier = Modifier,
) {
    val colors = LocalNerfColors.current
    Switch(
        checked = checked,
        onCheckedChange = onCheckedChange,
        enabled = enabled,
        modifier = modifier,
        colors = SwitchDefaults.colors(
            checkedThumbColor = Color.White,
            checkedTrackColor = colors.accentSolid,
            checkedBorderColor = colors.accentSolid,
            uncheckedThumbColor = Color.White,
            uncheckedTrackColor = colors.switchOff,
            uncheckedBorderColor = colors.switchOff,
            disabledCheckedTrackColor = colors.accentSolid.copy(alpha = 0.5f),
            disabledUncheckedTrackColor = colors.surface2,
        ),
    )
}

@Composable
fun PageHeader(
    title: String,
    subtitle: String,
    modifier: Modifier = Modifier,
) {
    val colors = LocalNerfColors.current
    Column(modifier = modifier.padding(top = 14.dp, bottom = 18.dp)) {
        Text(title, style = NerfType.pageTitle, color = colors.ink)
        Spacer(Modifier.height(6.dp))
        Text(subtitle, style = NerfType.pageSubtitle, color = colors.muted)
    }
}

@Composable
fun SectionHeader(
    title: String,
    modifier: Modifier = Modifier,
    subtitle: String? = null,
    trailing: (@Composable RowScope.() -> Unit)? = null,
) {
    val colors = LocalNerfColors.current
    Row(
        modifier = modifier.fillMaxWidth().padding(bottom = 10.dp),
        verticalAlignment = Alignment.Bottom,
    ) {
        Column(Modifier.weight(1f)) {
            Text(title, style = NerfType.sectionTitle, color = colors.ink)
            if (subtitle != null) {
                Spacer(Modifier.height(2.dp))
                Text(subtitle, style = NerfType.caption, color = colors.faint)
            }
        }
        if (trailing != null) {
            Row(verticalAlignment = Alignment.CenterVertically, content = trailing)
        }
    }
}

@Composable
fun DeviceGlyph(
    platform: String,
    modifier: Modifier = Modifier,
    boxSize: Dp = 44.dp,
    iconSize: Dp = 20.dp,
) {
    val colors = LocalNerfColors.current
    val shape = RoundedCornerShape(14.dp)
    val icon = when (platform.lowercase()) {
        "android", "ios" -> NerfIcon.Phone
        else -> NerfIcon.Monitor
    }
    Box(
        modifier = modifier
            .size(boxSize)
            .background(colors.surface2, shape)
            .border(1.dp, colors.border, shape),
        contentAlignment = Alignment.Center,
    ) {
        NerfIcon(icon, colors.muted, size = iconSize, stroke = 1.8.dp)
    }
}

@Composable
fun FileGlyph(
    kind: String = "file",
    modifier: Modifier = Modifier,
    boxSize: Dp = 38.dp,
    tinted: Boolean = true,
) {
    val colors = LocalNerfColors.current
    val shape = RoundedCornerShape(11.dp)
    val bg = if (tinted) colors.accentSoft else colors.surface2
    val fg = if (tinted) colors.accentInk else colors.muted
    val icon = when (kind) {
        "folder" -> NerfIcon.Folder
        "image" -> NerfIcon.Image
        "video" -> NerfIcon.Video
        "app" -> NerfIcon.Apps
        "text" -> NerfIcon.File
        else -> NerfIcon.File
    }
    Box(
        modifier = modifier
            .size(boxSize)
            .background(bg, shape)
            .border(1.dp, if (tinted) colors.accent.copy(alpha = 0.16f) else colors.border, shape),
        contentAlignment = Alignment.Center,
    ) {
        NerfIcon(icon, fg, size = boxSize * 0.45f, stroke = 1.8.dp)
    }
}

@Composable
fun TransferStateGlyph(
    direction: String,
    status: String,
    modifier: Modifier = Modifier,
    boxSize: Dp = 44.dp,
) {
    val colors = LocalNerfColors.current
    val tone = statusTone(status)
    val (bg, fg) = toneColors(tone, colors)
    val shape = RoundedCornerShape(14.dp)
    val icon = when (status) {
        "completed" -> if (direction == "send") NerfIcon.ArrowUpRight else NerfIcon.ArrowDownRight
        "failed", "rejected" -> NerfIcon.Close
        "paused" -> NerfIcon.Pause
        else -> if (direction == "send") NerfIcon.ArrowUpRight else NerfIcon.ArrowDownRight
    }
    Box(
        modifier = modifier
            .size(boxSize)
            .background(bg, shape)
            .border(1.dp, fg.copy(alpha = 0.18f), shape),
        contentAlignment = Alignment.Center,
    ) {
        NerfIcon(icon, fg, size = boxSize * 0.42f, stroke = 2.dp)
    }
}

private data class OrbitMotion(val orbit: Float, val reverse: Float, val pulse: Float, val ripple: Float)

@Composable
private fun rememberOrbitMotion(animate: Boolean): OrbitMotion {
    if (!animate) return OrbitMotion(orbit = 0f, reverse = 300f, pulse = 0f, ripple = 0.35f)
    val transition = rememberInfiniteTransition(label = "orbit-art")
    val orbit by transition.animateFloat(
        initialValue = 0f,
        targetValue = 360f,
        animationSpec = infiniteRepeatable(tween(durationMillis = 17000, easing = LinearEasing), RepeatMode.Restart),
        label = "orbit-angle",
    )
    val reverse by transition.animateFloat(
        initialValue = 360f,
        targetValue = 0f,
        animationSpec = infiniteRepeatable(tween(durationMillis = 28000, easing = LinearEasing), RepeatMode.Restart),
        label = "orbit-reverse",
    )
    val pulse by transition.animateFloat(
        initialValue = 0f,
        targetValue = 1f,
        animationSpec = infiniteRepeatable(tween(durationMillis = 2200, easing = FastOutSlowInEasing), RepeatMode.Reverse),
        label = "orbit-pulse",
    )
    val ripple by transition.animateFloat(
        initialValue = 0f,
        targetValue = 1f,
        animationSpec = infiniteRepeatable(tween(durationMillis = 3400, easing = LinearEasing), RepeatMode.Restart),
        label = "orbit-ripple",
    )
    return OrbitMotion(orbit = orbit, reverse = reverse, pulse = pulse, ripple = ripple)
}

/**
 * An orbital illustration with the Nerf mark at its centre (Windows SignalArt, phone-sized).
 * The rings, scanner arcs, orbiting particles and beacon pulse are animated unless the user
 * turns on Reduce motion in Settings.
 */
@Composable
fun OrbitArt(size: Dp, modifier: Modifier = Modifier, showLogo: Boolean = true) {
    val colors = LocalNerfColors.current
    val animate = !LocalNerfReduceMotion.current
    val motion = rememberOrbitMotion(animate)
    val logoScale = if (showLogo) 1f + 0.03f * motion.pulse else 1f

    Box(modifier = modifier.size(size), contentAlignment = Alignment.Center) {
        Canvas(Modifier.fillMaxSize()) {
            val r = this.size.minDimension / 2f
            val c = Offset(r, r)
            val baseWidth = 1.1.dp.toPx()

            fun point(radiusFraction: Float, angleDegrees: Float): Offset {
                val angle = Math.toRadians(angleDegrees.toDouble())
                return Offset(
                    c.x + r * radiusFraction * cos(angle).toFloat(),
                    c.y + r * radiusFraction * sin(angle).toFloat(),
                )
            }

            // Static orbit guide rings.
            drawCircle(colors.border, radius = r * 0.96f, center = c, style = Stroke(width = baseWidth))
            drawCircle(colors.border, radius = r * 0.50f, center = c, style = Stroke(width = baseWidth))

            // Slowly rotating dashed ring.
            rotate(degrees = motion.reverse, pivot = c) {
                drawCircle(
                    color = colors.borderStrong,
                    radius = r * 0.72f,
                    center = c,
                    style = Stroke(
                        width = baseWidth,
                        pathEffect = PathEffect.dashPathEffect(floatArrayOf(4.dp.toPx(), 5.dp.toPx())),
                    ),
                )
            }

            // Orbiting scanner arcs on the outer ring (two overlapping strokes form a soft comet tail).
            fun scannerArc(start: Float, sweep: Float, alpha: Float, width: Float) {
                drawArc(
                    color = colors.accent.copy(alpha = alpha),
                    startAngle = start,
                    sweepAngle = sweep,
                    useCenter = false,
                    topLeft = Offset(c.x - r * 0.96f, c.y - r * 0.96f),
                    size = Size(2f * r * 0.96f, 2f * r * 0.96f),
                    style = Stroke(width = width, cap = StrokeCap.Round),
                )
            }
            scannerArc(motion.orbit, 46f, 0.72f, 2.dp.toPx())
            scannerArc(motion.orbit - 26f, 22f, 0.24f, 2.dp.toPx())

            // Orbiting particles on each ring.
            drawCircle(colors.accent, radius = r * 0.048f, center = point(0.96f, motion.orbit + 215f))
            drawCircle(
                colors.faint.copy(alpha = 0.75f),
                radius = r * 0.036f,
                center = point(0.72f, motion.reverse + 25f),
            )
            drawCircle(
                colors.accentInk.copy(alpha = 0.75f),
                radius = r * 0.036f,
                center = point(0.50f, motion.orbit * 2f + 140f),
            )

            if (showLogo) {
                // Gentle breathing halo behind the logo tile.
                drawCircle(
                    color = colors.accent.copy(alpha = 0.08f + 0.10f * motion.pulse),
                    radius = r * (0.37f + 0.055f * motion.pulse),
                    center = c,
                )
                if (animate) {
                    for (index in 0 until 2) {
                        val progress = (motion.ripple + index * 0.5f) % 1f
                        drawCircle(
                            color = colors.accent.copy(alpha = (1f - progress) * 0.16f),
                            radius = r * (0.30f + 0.30f * progress),
                            center = c,
                            style = Stroke(width = 1.1.dp.toPx()),
                        )
                    }
                }
            } else {
                if (animate) {
                    // Sonar-like ripples from the centre beacon for the waiting/scanning states.
                    for (index in 0 until 2) {
                        val progress = (motion.ripple + index * 0.5f) % 1f
                        drawCircle(
                            color = colors.accent.copy(alpha = (1f - progress) * 0.30f),
                            radius = r * (0.13f + 0.43f * progress),
                            center = c,
                            style = Stroke(width = 1.3.dp.toPx()),
                        )
                    }
                }
                // Pulsing beacon dot in the middle of the rings.
                drawCircle(
                    color = colors.accent.copy(alpha = 0.16f + 0.12f * motion.pulse),
                    radius = r * (0.11f + 0.025f * motion.pulse),
                    center = c,
                )
                drawCircle(colors.accentSolid, radius = r * 0.055f, center = c)
            }
        }
        if (showLogo) {
            Box(
                modifier = Modifier
                    .size(size * 0.52f)
                    .scale(logoScale)
                    .shadow(6.dp, CircleShape, clip = false, ambientColor = Color(0x1A000000), spotColor = Color(0x22000000))
                    .background(colors.surface, CircleShape)
                    .border(1.dp, colors.border, CircleShape),
                contentAlignment = Alignment.Center,
            ) {
                NerfLogo(size * 0.45f)
            }
        }
    }
}

@Composable
fun EmptyStateCard(
    title: String,
    body: String,
    modifier: Modifier = Modifier,
    icon: NerfIcon? = null,
    art: Boolean = false,
    action: (@Composable () -> Unit)? = null,
) {
    val colors = LocalNerfColors.current
    NerfCard(modifier = modifier.fillMaxWidth(), contentPadding = PaddingValues(horizontal = 22.dp, vertical = 26.dp)) {
        Column(modifier = Modifier.fillMaxWidth(), horizontalAlignment = Alignment.CenterHorizontally) {
            if (art) {
                OrbitArt(size = 74.dp, showLogo = false)
            } else if (icon != null) {
                Box(
                    modifier = Modifier
                        .size(52.dp)
                        .background(colors.surface2, RoundedCornerShape(16.dp))
                        .border(1.dp, colors.border, RoundedCornerShape(16.dp)),
                    contentAlignment = Alignment.Center,
                ) {
                    NerfIcon(icon, colors.muted, size = 22.dp, stroke = 1.8.dp)
                }
            }
            Spacer(Modifier.height(14.dp))
            Text(title, fontSize = 14.5.sp, fontWeight = FontWeight.SemiBold, letterSpacing = (-0.2).sp, color = colors.ink, textAlign = TextAlign.Center)
            Spacer(Modifier.height(6.dp))
            Text(body, style = NerfType.bodySmall, color = colors.muted, textAlign = TextAlign.Center, modifier = Modifier.widthIn(max = 300.dp))
            if (action != null) {
                Spacer(Modifier.height(16.dp))
                action()
            }
        }
    }
}

@Composable
fun ErrorBanner(message: String, onDismiss: () -> Unit, modifier: Modifier = Modifier) {
    val colors = LocalNerfColors.current
    val shape = RoundedCornerShape(14.dp)
    Row(
        modifier = modifier
            .fillMaxWidth()
            .padding(horizontal = 16.dp, vertical = 8.dp)
            .background(colors.dangerSoft, shape)
            .border(1.dp, colors.dangerBorder, shape)
            .padding(start = 14.dp, end = 6.dp, top = 8.dp, bottom = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        NerfIcon(NerfIcon.Info, colors.danger, size = 16.dp, stroke = 2.dp)
        Spacer(Modifier.width(8.dp))
        Text(message, modifier = Modifier.weight(1f), fontSize = 12.5.sp, lineHeight = 18.sp, color = colors.danger)
        IconActionButton(NerfIcon.Close, "Dismiss", onDismiss, tint = colors.danger, size = 32.dp, iconSize = 15.dp)
    }
}

@Composable
fun CodePanel(
    code: String,
    onCopy: () -> Unit,
    modifier: Modifier = Modifier,
    label: String = "Connection code",
) {
    val colors = LocalNerfColors.current
    val shape = RoundedCornerShape(14.dp)
    Column(
        modifier = modifier
            .fillMaxWidth()
            .background(colors.surface2.copy(alpha = 0.72f), shape)
            .border(1.dp, colors.border, shape)
            .padding(horizontal = 12.dp, vertical = 10.dp),
    ) {
        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
            Text(label.uppercase(), style = NerfType.eyebrow, color = colors.faint, modifier = Modifier.weight(1f))
            Row(
                modifier = Modifier
                    .clip(RoundedCornerShape(8.dp))
                    .clickable(role = Role.Button, onClick = onCopy)
                    .padding(horizontal = 6.dp, vertical = 3.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(4.dp),
            ) {
                NerfIcon(NerfIcon.Copy, colors.accentInk, size = 13.dp, stroke = 1.9.dp)
                Text("Copy", fontSize = 11.5.sp, fontWeight = FontWeight.SemiBold, color = colors.accentInk)
            }
        }
        Spacer(Modifier.height(6.dp))
        SelectionContainer {
            Text(
                text = code,
                style = NerfType.code,
                color = colors.muted,
                modifier = Modifier
                    .heightIn(max = 150.dp)
                    .verticalScroll(rememberScrollState()),
            )
        }
    }
}

@Composable
fun NerfSnackbar(hostState: SnackbarHostState) {
    val colors = LocalNerfColors.current
    SnackbarHost(hostState = hostState) { data ->
        Box(Modifier.padding(horizontal = 16.dp, vertical = 10.dp)) {
            Surface(
                shape = RoundedCornerShape(14.dp),
                color = if (colors.isDark) colors.surface2 else colors.ink,
                contentColor = if (colors.isDark) colors.ink else Color(0xFFF5F5F7),
                shadowElevation = 6.dp,
            ) {
                Text(
                    text = data.visuals.message,
                    modifier = Modifier.padding(horizontal = 16.dp, vertical = 12.dp),
                    fontSize = 13.sp,
                    lineHeight = 18.sp,
                    fontWeight = FontWeight.Medium,
                )
            }
        }
    }
}

@Composable
fun GroupDivider() {
    HorizontalDivider(
        modifier = Modifier.padding(horizontal = 18.dp),
        thickness = 1.dp,
        color = LocalNerfColors.current.border,
    )
}

@Composable
fun SettingsGroup(
    title: String,
    modifier: Modifier = Modifier,
    footer: String? = null,
    footerIcon: NerfIcon = NerfIcon.Shield,
    content: @Composable ColumnScope.() -> Unit,
) {
    val colors = LocalNerfColors.current
    Column(modifier = modifier.fillMaxWidth()) {
        Text(
            text = title.uppercase(),
            style = NerfType.eyebrow,
            color = colors.faint,
            modifier = Modifier.padding(start = 6.dp, bottom = 9.dp),
        )
        NerfCard(shape = RoundedCornerShape(22.dp), contentPadding = PaddingValues(0.dp)) {
            content()
        }
        if (footer != null) {
            Row(
                modifier = Modifier.padding(start = 8.dp, end = 8.dp, top = 9.dp),
                verticalAlignment = Alignment.Top,
            ) {
                NerfIcon(footerIcon, colors.success, size = 15.dp, stroke = 1.9.dp, modifier = Modifier.padding(top = 1.dp))
                Spacer(Modifier.width(8.dp))
                Text(footer, fontSize = 11.5.sp, lineHeight = 17.sp, color = colors.muted)
            }
        }
    }
}

@Composable
fun SettingRow(
    title: String,
    modifier: Modifier = Modifier,
    description: String? = null,
    control: (@Composable () -> Unit)? = null,
) {
    val colors = LocalNerfColors.current
    Column(modifier = modifier.fillMaxWidth().padding(horizontal = 18.dp, vertical = 14.dp)) {
        Text(title, fontSize = 14.sp, lineHeight = 19.sp, fontWeight = FontWeight.SemiBold, letterSpacing = (-0.15).sp, color = colors.ink)
        if (description != null) {
            Spacer(Modifier.height(3.dp))
            Text(description, style = NerfType.caption, color = colors.muted)
        }
        if (control != null) {
            Spacer(Modifier.height(11.dp))
            control()
        }
    }
}

@Composable
fun ToggleRow(
    title: String,
    description: String,
    checked: Boolean,
    enabled: Boolean,
    onCheckedChange: (Boolean) -> Unit,
    modifier: Modifier = Modifier,
) {
    val colors = LocalNerfColors.current
    Row(
        modifier = modifier.fillMaxWidth().padding(horizontal = 18.dp, vertical = 14.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(Modifier.weight(1f)) {
            Text(title, fontSize = 14.sp, lineHeight = 19.sp, fontWeight = FontWeight.SemiBold, letterSpacing = (-0.15).sp, color = colors.ink)
            Spacer(Modifier.height(3.dp))
            Text(description, style = NerfType.caption, color = colors.muted)
        }
        Spacer(Modifier.width(12.dp))
        NerfSwitch(checked = checked, onCheckedChange = onCheckedChange, enabled = enabled)
    }
}

@Composable
fun CountdownText(expiresAtMs: Long, modifier: Modifier = Modifier) {
    val colors = LocalNerfColors.current
    val now by produceState(initialValue = System.currentTimeMillis(), expiresAtMs) {
        while (true) {
            value = System.currentTimeMillis()
            delay(1000)
        }
    }
    Text(formatCountdown(expiresAtMs, now), style = NerfType.caption, color = colors.muted, modifier = modifier)
}

/** A label/value row used in identity cards, with an optional copy action. */
@Composable
fun IdentityValue(
    label: String,
    value: String,
    modifier: Modifier = Modifier,
    onCopy: (() -> Unit)? = null,
    copyLabel: String = "Copy",
) {
    val colors = LocalNerfColors.current
    Column(modifier = modifier.fillMaxWidth()) {
        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
            Text(label.uppercase(), style = NerfType.eyebrow, color = colors.faint, modifier = Modifier.weight(1f))
            if (onCopy != null) {
                Row(
                    modifier = Modifier
                        .clip(RoundedCornerShape(8.dp))
                        .clickable(role = Role.Button, onClick = onCopy)
                        .padding(horizontal = 6.dp, vertical = 3.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(4.dp),
                ) {
                    NerfIcon(NerfIcon.Copy, colors.muted, size = 12.dp, stroke = 1.9.dp)
                    Text(copyLabel, fontSize = 11.5.sp, fontWeight = FontWeight.SemiBold, color = colors.muted)
                }
            }
        }
        Spacer(Modifier.height(5.dp))
        Text(
            text = value,
            fontFamily = FontFamily.Monospace,
            fontSize = 11.sp,
            lineHeight = 16.sp,
            color = colors.muted,
        )
    }
}

/** Windows-style footer note in settings and dialogs. */
@Composable
fun HintRow(
    text: String,
    modifier: Modifier = Modifier,
    icon: NerfIcon = NerfIcon.Shield,
    tint: Color = LocalNerfColors.current.success,
) {
    val colors = LocalNerfColors.current
    Row(modifier = modifier, verticalAlignment = Alignment.Top) {
        NerfIcon(icon, tint, size = 14.dp, stroke = 1.9.dp, modifier = Modifier.padding(top = 1.dp))
        Spacer(Modifier.width(7.dp))
        Text(text, fontSize = 11.5.sp, lineHeight = 17.sp, color = colors.muted)
    }
}

/** Scrollable page container with the same 16dp side gutters on every screen. */
@Composable
fun ScreenColumn(
    modifier: Modifier = Modifier,
    content: @Composable ColumnScope.() -> Unit,
) {
    Column(
        modifier = modifier
            .fillMaxSize()
            .verticalScroll(rememberScrollState())
            .padding(start = 16.dp, end = 16.dp, top = 4.dp, bottom = 28.dp),
        content = content,
    )
}
