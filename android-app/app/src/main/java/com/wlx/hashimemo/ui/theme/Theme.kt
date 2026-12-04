package com.wlx.hashimemo.ui.theme

import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Color

private val DarkColors = darkColorScheme(
    primary = Color(0xFFCBA6F7),
    onPrimary = Color(0xFF1E1E2E),
    primaryContainer = Color(0xFF3B2D55),
    onPrimaryContainer = Color(0xFFEADDFF),
    secondary = Color(0xFF89B4FA),
    background = Color(0xFF11111B),
    onBackground = Color(0xFFCDD6F4),
    surface = Color(0xFF1E1E2E),
    onSurface = Color(0xFFCDD6F4),
    surfaceVariant = Color(0xFF313244),
    onSurfaceVariant = Color(0xFFA6ADC8),
)

private val LightColors = lightColorScheme(
    primary = Color(0xFF7C3AED),
    background = Color(0xFFF5F5FA),
    onBackground = Color(0xFF1E1E2E),
    surface = Color(0xFFFFFFFF),
    onSurface = Color(0xFF1E1E2E),
    surfaceVariant = Color(0xFFEDE9FE),
    onSurfaceVariant = Color(0xFF4B5563),
)

@Composable
fun HashiMemoTheme(content: @Composable () -> Unit) {
    MaterialTheme(
        colorScheme = if (isSystemInDarkTheme()) DarkColors else LightColors,
        content = content,
    )
}
