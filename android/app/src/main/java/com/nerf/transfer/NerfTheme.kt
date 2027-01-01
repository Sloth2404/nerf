package com.nerf.transfer

import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.sp

/**
 * Nerf's Android theme mirrors the Windows shell tokens (desktop/src/styles/index.css):
 * the same light canvas, white rounded cards, soft hairline borders, blue accent and
 * supporting palette, plus a dark theme and the five accent choices.
 */
data class NerfColors(
    val isDark: Boolean,
    val bg: Color,
    val topBar: Color,
    val surface: Color,
    val surface2: Color,
    val ink: Color,
    val muted: Color,
    val faint: Color,
    val border: Color,
    val borderStrong: Color,
    val hover: Color,
    val switchOff: Color,
    val accent: Color,
    val accentInk: Color,
    val accentSolid: Color,
    val accentSolidHover: Color,
    val accentSoft: Color,
    val accentSoftStrong: Color,
    val success: Color,
    val successSoft: Color,
    val successInk: Color,
    val danger: Color,
    val dangerSoft: Color,
    val dangerBorder: Color,
    val warning: Color,
    val warningSoft: Color,
    val warningInk: Color,
)

private data class AccentSpec(
    val light: Color,
    val lightInk: Color,
    val lightSolid: Color,
    val lightHover: Color,
    val dark: Color,
    val darkInk: Color,
    val darkSolid: Color,
    val darkHover: Color,
)

private val ACCENTS: Map<String, AccentSpec> = mapOf(
    "blue" to AccentSpec(
        Color(0xFF007AFF), Color(0xFF0066D6), Color(0xFF0058B8), Color(0xFF004C9E),
        Color(0xFF0A84FF), Color(0xFF66B5FF), Color(0xFF075FB8), Color(0xFF064E99),
    ),
    "violet" to AccentSpec(
        Color(0xFF6C5CE7), Color(0xFF5848D6), Color(0xFF4E42A6), Color(0xFF433993),
        Color(0xFF8B7CFF), Color(0xFFB3A9FF), Color(0xFF6458B8), Color(0xFF564CA0),
    ),
    "rose" to AccentSpec(
        Color(0xFFE0447A), Color(0xFFC72E64), Color(0xFFA13158), Color(0xFF8B2A4C),
        Color(0xFFFF5C8D), Color(0xFFFF8AAE), Color(0xFFB84266), Color(0xFF9F3858),
    ),
    "orange" to AccentSpec(
        Color(0xFFE36A00), Color(0xFFC25A00), Color(0xFFA34C00), Color(0xFF8E4200),
        Color(0xFFFF9F0A), Color(0xFFFFB84D), Color(0xFFB87207), Color(0xFFA16206),
    ),
    "graphite" to AccentSpec(
        Color(0xFF4A4A4F), Color(0xFF37373C), Color(0xFF353539), Color(0xFF2E2E31),
        Color(0xFF7C7C82), Color(0xFFC7C7CC), Color(0xFF59595E), Color(0xFF4D4D52),
    ),
)

val ACCENT_SWATCHES: List<Pair<String, Color>> = listOf(
    "blue" to Color(0xFF0A84FF),
    "violet" to Color(0xFF7C6BFF),
    "rose" to Color(0xFFF0508A),
    "orange" to Color(0xFFFF9500),
    "graphite" to Color(0xFF8E8E93),
)

fun accentLabel(key: String): String = when (key) {
    "violet" -> "Violet"
    "rose" -> "Rose"
    "orange" -> "Orange"
    "graphite" -> "Graphite"
    else -> "Blue"
}

fun nerfPalette(dark: Boolean, accentKey: String): NerfColors {
    val spec = ACCENTS[accentKey] ?: ACCENTS.getValue("blue")
    return if (dark) {
        val accent = spec.dark
        NerfColors(
            isDark = true,
            bg = Color(0xFF0E0E10),
            topBar = Color(0xFF141416),
            surface = Color(0xFF1B1B1E),
            surface2 = Color(0xFF29292D),
            ink = Color(0xFFF5F5F7),
            muted = Color(0xFFB4B4BC),
            faint = Color(0xFF96969F),
            border = Color(0xFF2C2C31),
            borderStrong = Color(0xFF3E3E45),
            hover = Color(0xFF232327),
            switchOff = Color(0xFF3A3A3E),
            accent = accent,
            accentInk = spec.darkInk,
            accentSolid = spec.darkSolid,
            accentSolidHover = spec.darkHover,
            accentSoft = accent.copy(alpha = 0.20f),
            accentSoftStrong = accent.copy(alpha = 0.30f),
            success = Color(0xFF30D158),
            successSoft = Color(0xFF163A23),
            successInk = Color(0xFF6EE787),
            danger = Color(0xFFFF6961),
            dangerSoft = Color(0xFF3A1B1A),
            dangerBorder = Color(0xFF5A2725),
            warning = Color(0xFFFFB340),
            warningSoft = Color(0xFF3B2C16),
            warningInk = Color(0xFFFFC66B),
        )
    } else {
        val accent = spec.light
        NerfColors(
            isDark = false,
            bg = Color(0xFFF5F5F7),
            topBar = Color(0xFFFAFAFC),
            surface = Color(0xFFFFFFFF),
            surface2 = Color(0xFFF0F0F3),
            ink = Color(0xFF1D1D1F),
            muted = Color(0xFF57575E),
            faint = Color(0xFF65656D),
            border = Color(0xFFE3E3E8),
            borderStrong = Color(0xFFD1D1D6),
            hover = Color(0xFFEDEDF0),
            switchOff = Color(0xFFE3E3E8),
            accent = accent,
            accentInk = spec.lightInk,
            accentSolid = spec.lightSolid,
            accentSolidHover = spec.lightHover,
            accentSoft = accent.copy(alpha = 0.10f),
            accentSoftStrong = accent.copy(alpha = 0.18f),
            success = Color(0xFF248A3D),
            successSoft = Color(0xFFE9F6ED),
            successInk = Color(0xFF1B7035),
            danger = Color(0xFFD70015),
            dangerSoft = Color(0xFFFFF1F0),
            dangerBorder = Color(0xFFFFD5D1),
            warning = Color(0xFFB25E00),
            warningSoft = Color(0xFFFFF4E5),
            warningInk = Color(0xFF8F4A00),
        )
    }
}

val LocalNerfColors = staticCompositionLocalOf { nerfPalette(dark = false, accentKey = "blue") }
val LocalNerfReduceMotion = staticCompositionLocalOf { false }

@Suppress("unused")
fun NerfColors.toMaterialColorScheme() = if (isDark) {
    darkColorScheme(
        primary = accentSolid,
        onPrimary = Color.White,
        primaryContainer = accentSoft,
        onPrimaryContainer = accentInk,
        background = bg,
        onBackground = ink,
        surface = surface,
        onSurface = ink,
        surfaceVariant = surface2,
        onSurfaceVariant = muted,
        outline = borderStrong,
        outlineVariant = border,
        error = danger,
        onError = Color.White,
        errorContainer = dangerSoft,
        onErrorContainer = danger,
    )
} else {
    lightColorScheme(
        primary = accentSolid,
        onPrimary = Color.White,
        primaryContainer = accentSoft,
        onPrimaryContainer = accentInk,
        background = bg,
        onBackground = ink,
        surface = surface,
        onSurface = ink,
        surfaceVariant = surface2,
        onSurfaceVariant = muted,
        outline = borderStrong,
        outlineVariant = border,
        error = danger,
        onError = Color.White,
        errorContainer = dangerSoft,
        onErrorContainer = danger,
    )
}

/** Type scale adapted from the Windows shell for phone reading sizes. */
object NerfType {
    val pageTitle = TextStyle(fontSize = 30.sp, lineHeight = 34.sp, fontWeight = FontWeight.Bold, letterSpacing = (-1.1).sp)
    val pageSubtitle = TextStyle(fontSize = 13.5.sp, lineHeight = 20.sp, fontWeight = FontWeight.Normal)
    val heroTitle = TextStyle(fontSize = 31.sp, lineHeight = 34.sp, fontWeight = FontWeight.Bold, letterSpacing = (-1.1).sp)
    val sectionTitle = TextStyle(fontSize = 17.sp, lineHeight = 22.sp, fontWeight = FontWeight.SemiBold, letterSpacing = (-0.4).sp)
    val cardTitle = TextStyle(fontSize = 15.sp, lineHeight = 20.sp, fontWeight = FontWeight.SemiBold, letterSpacing = (-0.2).sp)
    val body = TextStyle(fontSize = 13.5.sp, lineHeight = 20.sp)
    val bodySmall = TextStyle(fontSize = 12.5.sp, lineHeight = 18.sp)
    val caption = TextStyle(fontSize = 12.sp, lineHeight = 17.sp)
    val tiny = TextStyle(fontSize = 11.sp, lineHeight = 15.sp)
    val eyebrow = TextStyle(fontSize = 11.sp, lineHeight = 14.sp, fontWeight = FontWeight.SemiBold, letterSpacing = 0.9.sp)
    val button = TextStyle(fontSize = 13.5.sp, fontWeight = FontWeight.SemiBold, letterSpacing = (-0.1).sp)
    val mono = TextStyle(fontSize = 11.sp, lineHeight = 16.sp, fontFamily = FontFamily.Monospace)
    val code = TextStyle(fontSize = 10.5.sp, lineHeight = 16.sp, fontFamily = FontFamily.Monospace)
}
