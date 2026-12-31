package com.nerf.transfer

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

@Composable
fun NerfTopBar(version: String, onMenu: () -> Unit) {
    val colors = LocalNerfColors.current
    Column(Modifier.fillMaxWidth().background(colors.topBar)) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .statusBarsPadding()
                .height(56.dp)
                .padding(horizontal = 10.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            IconActionButton(
                icon = NerfIcon.Menu,
                contentDescription = "Open navigation",
                onClick = onMenu,
                size = 40.dp,
                iconSize = 20.dp,
            )
            Spacer(Modifier.width(4.dp))
            NerfLogo(27.dp)
            Spacer(Modifier.width(8.dp))
            Text(
                "Nerf",
                fontSize = 17.sp,
                fontWeight = FontWeight.Bold,
                letterSpacing = (-0.4).sp,
                color = colors.ink,
            )
            Spacer(Modifier.weight(1f))
            Box(
                modifier = Modifier
                    .background(colors.surface2.copy(alpha = 0.72f), CircleShape)
                    .border(1.dp, colors.border, CircleShape)
                    .padding(horizontal = 10.dp, vertical = 5.dp),
            ) {
                Text(
                    "Nerf $version · Direct transfer",
                    fontSize = 10.sp,
                    lineHeight = 13.sp,
                    fontWeight = FontWeight.SemiBold,
                    letterSpacing = 0.1.sp,
                    color = colors.muted,
                    maxLines = 1,
                )
            }
        }
        HorizontalDivider(color = colors.border)
    }
}

@Composable
fun NerfDrawer(
    current: AppScreen,
    deviceName: String,
    version: String,
    incomingCount: Int,
    activeCount: Int,
    onSelect: (AppScreen) -> Unit,
    onDeviceFooter: () -> Unit,
) {
    val colors = LocalNerfColors.current
    Column(
        modifier = Modifier
            .fillMaxHeight()
            .background(colors.bg)
            .statusBarsPadding()
            .navigationBarsPadding()
            .padding(horizontal = 14.dp, vertical = 12.dp),
    ) {
        Row(
            modifier = Modifier.fillMaxWidth().padding(start = 6.dp, end = 6.dp, top = 4.dp, bottom = 14.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            NerfLogo(40.dp)
            Spacer(Modifier.width(11.dp))
            Column(Modifier.weight(1f)) {
                Text("Nerf", fontSize = 21.sp, fontWeight = FontWeight.Bold, letterSpacing = (-0.5).sp, color = colors.ink)
                Text("Direct transfer · v$version", style = NerfType.caption, color = colors.faint)
            }
        }

        val primary = listOf(AppScreen.Home, AppScreen.Send, AppScreen.Internet, AppScreen.Receive, AppScreen.Transfers, AppScreen.History)
        primary.forEach { item ->
            val badge = when (item) {
                AppScreen.Receive -> incomingCount
                AppScreen.Transfers -> activeCount
                else -> 0
            }
            DrawerItem(item = item, active = item == current, badge = badge, onClick = { onSelect(item) })
        }
        HorizontalDivider(
            modifier = Modifier.padding(horizontal = 6.dp, vertical = 10.dp),
            color = colors.border,
            thickness = 1.dp,
        )
        DrawerItem(item = AppScreen.Settings, active = current == AppScreen.Settings, badge = 0, onClick = { onSelect(AppScreen.Settings) })

        Spacer(Modifier.weight(1f))

        NerfCard(
            onClick = onDeviceFooter,
            shape = RoundedCornerShape(16.dp),
            elevation = 3.dp,
            contentPadding = PaddingValues(10.dp),
        ) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Box(
                    modifier = Modifier
                        .size(36.dp)
                        .background(colors.surface2, RoundedCornerShape(11.dp))
                        .border(1.dp, colors.border, RoundedCornerShape(11.dp)),
                    contentAlignment = Alignment.Center,
                ) {
                    NerfIcon(NerfIcon.Phone, colors.muted, size = 17.dp, stroke = 1.8.dp)
                }
                Spacer(Modifier.width(10.dp))
                Column(Modifier.weight(1f)) {
                    Text(
                        deviceName.ifBlank { "Android device" },
                        fontSize = 12.5.sp,
                        fontWeight = FontWeight.SemiBold,
                        color = colors.ink,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                    Text("Android phone · Settings", fontSize = 10.5.sp, lineHeight = 14.sp, color = colors.faint, maxLines = 1)
                }
                Spacer(Modifier.width(6.dp))
                NerfIcon(NerfIcon.ChevronRight, colors.faint, size = 14.dp, stroke = 2.dp)
            }
        }
        Spacer(Modifier.height(10.dp))
        Text(
            "Rust core · Android Keystore sealed",
            modifier = Modifier.fillMaxWidth(),
            fontSize = 10.sp,
            lineHeight = 13.sp,
            color = colors.faint,
        )
    }
}

@Composable
private fun DrawerItem(item: AppScreen, active: Boolean, badge: Int, onClick: () -> Unit) {
    val colors = LocalNerfColors.current
    val shape = RoundedCornerShape(12.dp)
    val base = Modifier
        .fillMaxWidth()
        .padding(vertical = 2.dp)
        .clip(shape)
    val withSurface = if (active) {
        base
            .shadow(3.dp, shape, clip = false, ambientColor = Color(0x12000000), spotColor = Color(0x18000000))
            .background(colors.surface, shape)
            .border(1.dp, colors.border, shape)
    } else {
        base.background(Color.Transparent, shape)
    }
    Row(
        modifier = withSurface
            .clickable(role = Role.Tab, onClick = onClick)
            .padding(horizontal = 12.dp, vertical = 11.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        NerfIcon(
            kind = item.icon,
            tint = if (active) colors.accentInk else colors.faint,
            size = 18.dp,
            stroke = if (active) 2.dp else 1.8.dp,
        )
        Spacer(Modifier.width(12.dp))
        Text(
            text = item.label,
            modifier = Modifier.weight(1f),
            fontSize = 14.sp,
            lineHeight = 18.sp,
            fontWeight = if (active) FontWeight.SemiBold else FontWeight.Medium,
            color = if (active) colors.ink else colors.muted,
        )
        if (badge > 0) {
            val isRequest = item == AppScreen.Receive
            Box(
                modifier = Modifier
                    .background(if (isRequest) colors.accentSolid else colors.surface2, CircleShape)
                    .padding(horizontal = 7.dp, vertical = 2.dp),
            ) {
                Text(
                    badge.toString(),
                    fontSize = 10.sp,
                    lineHeight = 12.sp,
                    fontWeight = FontWeight.Bold,
                    color = if (isRequest) Color.White else colors.muted,
                )
            }
        }
    }
}
