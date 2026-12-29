package org.anovahear.mobile

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.*
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.scale
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.core.view.WindowCompat
import java.util.Locale
import kotlin.math.*

private val mint = Color(0xFF94F3C9)
private val deep = Color(0xFF09373A)
private val light = lightColorScheme(
    primary = Color(0xFF00695B), onPrimary = Color.White,
    primaryContainer = Color(0xFFBAF3DC), onPrimaryContainer = deep,
    secondaryContainer = Color(0xFFCBF4E4), onSecondaryContainer = deep,
    background = Color(0xFFF0F5F3), surface = Color.White,
    onSurface = Color(0xFF102F31), onSurfaceVariant = Color(0xFF506966),
    outline = Color(0xFF708782), outlineVariant = Color(0xFFDCE7E3)
)
private val dark = darkColorScheme(
    primary = mint, onPrimary = deep, primaryContainer = Color(0xFF18534C),
    onPrimaryContainer = mint, secondaryContainer = Color(0xFF18534C),
    onSecondaryContainer = mint, background = Color(0xFF091818),
    surface = Color(0xFF142828), onSurface = Color(0xFFF1FAF8),
    onSurfaceVariant = Color(0xFFABBFBD), outlineVariant = Color(0xFF274543)
)
private val tabs = listOf("监测", "设备", "实验", "字幕", "设置")
private val colors @Composable get() = MaterialTheme.colorScheme
internal fun number(x: Number, decimals: Int = 1) =
    String.format(Locale.ROOT, "%." + decimals + "f", x.toDouble())

@Composable
internal fun App(app: MainActivity, theme: Int, changeTheme: (Int) -> Unit) {
    val night = theme == 2 || (theme == 0 && isSystemInDarkTheme())
    SideEffect {
        val window = app.window
        val controller = WindowCompat.getInsetsController(window, window.decorView)
        controller.isAppearanceLightStatusBars = !night
        controller.isAppearanceLightNavigationBars = !night
    }
    var page by rememberSaveable { mutableIntStateOf(0) }
    BackHandler(page != 0) { page = 0 }
    MaterialTheme(colorScheme = if (night) dark else light) {
        Scaffold(containerColor = colors.background, topBar = {
            Column(Modifier.statusBarsPadding().padding(horizontal = 20.dp)) {
                Row(Modifier.fillMaxWidth().heightIn(min = 64.dp),
                    verticalAlignment = Alignment.CenterVertically) {
                    Equalizer(colors.primary, Modifier.size(28.dp))
                    Text("AnovaHear", Modifier.padding(start = 8.dp).weight(1f),
                        fontWeight = FontWeight.Bold, fontSize = 21.sp, color = colors.onSurface)
                    if (app.active) {
                        Button({ app.stop() }, colors = ButtonDefaults.buttonColors(
                            containerColor = colors.error, contentColor = colors.onError)) {
                            Text("停止并静音")
                        }
                    } else {
                        Surface(shape = CircleShape, color = colors.secondaryContainer) {
                            Text("已静音", Modifier.padding(horizontal = 14.dp, vertical = 7.dp),
                                fontSize = 13.sp, color = colors.onSecondaryContainer)
                        }
                    }
                }
                if (app.active || app.message.isNotBlank()) {
                    Text(if (app.active) app.session.title + "  ·  " + (app.elapsed / 60).toString()
                        .padStart(2, '0') + ":" + (app.elapsed % 60).toString().padStart(2, '0')
                        else app.message, fontSize = 14.sp, color = colors.primary,
                        modifier = Modifier.padding(bottom = 10.dp))
                }
            }
        }, bottomBar = {
            NavigationBar(containerColor = colors.surface, tonalElevation = 0.dp) {
                tabs.forEachIndexed { i, title ->
                    NavigationBarItem(selected = i == page, onClick = { page = i },
                        colors = NavigationBarItemDefaults.colors(
                            selectedTextColor = colors.primary, selectedIconColor = colors.primary,
                            indicatorColor = colors.secondaryContainer),
                        icon = { TabIcon(i) }, label = { Text(title) })
                }
            }
        }) { padding ->
            Box(Modifier.padding(padding).fillMaxSize(), contentAlignment = Alignment.TopCenter) {
                key(page) {
                    Column(Modifier.widthIn(max = 640.dp).fillMaxWidth()
                        .verticalScroll(rememberScrollState()).padding(18.dp, 6.dp, 18.dp, 24.dp),
                        verticalArrangement = Arrangement.spacedBy(14.dp)) {
                        when (page) {
                            0 -> Monitor(app) { page = it }
                            1 -> Devices(app)
                            2 -> Lab()
                            3 -> Captions(app)
                            4 -> Settings(app, theme, changeTheme)
                        }
                    }
                }
            }
        }
        app.pending?.let { route ->
            AlertDialog(onDismissRequest = { app.confirmBench(null) },
                title = { Text(if (route == Session.USB) "确认开启 USB 输出" else "确认静默探测") },
                text = { Text("仅限隔离测试台。确认信号来自发生器，所有输出已接隔离负载，独立限幅与静音均已验证，无人佩戴耳机。设备变化或中断将结束本次运行。") },
                confirmButton = { TextButton({ app.start(route) }) { Text("已核验，开始") } },
                dismissButton = { TextButton({ app.confirmBench(null) }) { Text("取消") } })
        }
    }
}

@Composable
private fun Equalizer(color: Color, modifier: Modifier) {
    Canvas(modifier) {
        listOf(0.25f, 0.63f, 0.91f, 0.48f, 0.23f).forEachIndexed { i, h ->
            val x = (i + 0.5f) * size.width / 5
            drawLine(color, Offset(x, center.y * (1 - h)), Offset(x, center.y * (1 + h)),
                size.width / 9, StrokeCap.Round)
        }
    }
}

@Composable
private fun TabIcon(index: Int) {
    val color = LocalContentColor.current
    when (index) {
        0 -> Equalizer(color, Modifier.size(23.dp))
        4 -> Icon(Icons.Default.Settings, null)
        else -> Canvas(Modifier.size(24.dp)) {
            scale(size.width / 24, pivot = Offset.Zero) {
                val stroke = Stroke(1.9f, cap = StrokeCap.Round, join = StrokeJoin.Round)
                fun line(a: Float, b: Float, c: Float, d: Float) =
                    drawLine(color, Offset(a, b), Offset(c, d), 1.9f, StrokeCap.Round)
                when (index) {
                    1 -> {
                        drawRoundRect(color, Offset(8.5f, 2f), androidx.compose.ui.geometry.Size(7f, 13f),
                            androidx.compose.ui.geometry.CornerRadius(3.5f), style = stroke)
                        drawArc(color, 0f, 180f, false, Offset(5f, 5f),
                            androidx.compose.ui.geometry.Size(14f, 14f), style = stroke)
                        line(12f, 19f, 12f, 22f)
                    }
                    2 -> listOf(9f, 16f, 7f).forEachIndexed { i, x ->
                        val y = 5f + 7 * i
                        line(3f, y, x - 2, y)
                        line(x + 2, y, 21f, y)
                        drawCircle(color, 2.3f, Offset(x, y), style = stroke)
                    }
                    else -> {
                        drawRoundRect(color, Offset(2f, 4f), androidx.compose.ui.geometry.Size(20f, 16f),
                            androidx.compose.ui.geometry.CornerRadius(3f), style = stroke)
                        line(6f, 11f, 9f, 11f)
                        line(13f, 11f, 18f, 11f)
                        line(6f, 15f, 15f, 15f)
                    }
                }
            }
        }
    }
}

@Composable
internal fun Heading(title: String, detail: String) {
    Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
        Text(title, fontSize = 26.sp, fontWeight = FontWeight.Bold, color = colors.onSurface)
        Hint(detail)
    }
}

@Composable
internal fun Panel(title: String, content: @Composable ColumnScope.() -> Unit) {
    Surface(shape = RoundedCornerShape(22.dp), modifier = Modifier.fillMaxWidth()) {
        Column(Modifier.padding(18.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
            Text(title, fontWeight = FontWeight.Bold, fontSize = 18.sp)
            content()
        }
    }
}

@Composable
internal fun Hint(text: String) {
    Text(text, color = colors.onSurfaceVariant, fontSize = 14.sp, lineHeight = 21.sp)
}

@Composable
internal fun Field(title: String, value: String) {
    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
        Text(title, Modifier.weight(1f), color = colors.onSurfaceVariant, fontSize = 14.sp)
        Text(value, fontSize = 14.sp, fontWeight = FontWeight.Medium, color = colors.onSurface)
    }
}

@Composable
internal fun Action(text: String, enabled: Boolean = true, action: () -> Unit) {
    Button(action, Modifier.fillMaxWidth().heightIn(min = 50.dp), enabled = enabled,
        shape = RoundedCornerShape(15.dp)) { Text(text, fontSize = 16.sp) }
}

@Composable
private fun Monitor(app: MainActivity, go: (Int) -> Unit) {
    val mic = app.routes.microphones.getOrNull(app.selected)
    val sample = app.analysis
    val running = app.session == Session.MONITOR
    Surface(color = deep, contentColor = Color.White, shape = RoundedCornerShape(26.dp)) {
        Column(Modifier.fillMaxWidth().padding(20.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text("输入电平", Modifier.weight(1f), fontSize = 15.sp, color = mint)
                Text(if (running) "48 kHz   /   MONO" else "仅分析  ·  无回放",
                    color = Color(0xFFC7DFDA), fontSize = 13.sp)
            }
            Row(verticalAlignment = Alignment.Bottom) {
                Text(sample?.let { number(it.rms) } ?: "—", fontWeight = FontWeight.Medium,
                    fontSize = 48.sp, letterSpacing = (-1).sp)
                Text("  dBFS", Modifier.padding(bottom = 7.dp), color = mint)
            }
            Canvas(Modifier.fillMaxWidth().height(24.dp)) {
                val level = (((sample?.rms ?: FLOOR) + 72f) / 72f).coerceIn(0f, 1f)
                val step = size.width / 44
                for (i in 0 until 44) {
                    val color = when {
                        i >= level * 44 -> Color(0xFF346064)
                        i >= 40 -> Color(0xFFFFAF82)
                        else -> mint
                    }
                    drawRoundRect(color, Offset(i * step, 0f), androidx.compose.ui.geometry.Size(
                        step * 0.65f, size.height), androidx.compose.ui.geometry.CornerRadius(3f))
                }
            }
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
                listOf("−72", "−54", "−36", "−18", "0").forEach {
                    Text(it, color = Color(0xFFBDDAD3), fontSize = 12.sp)
                }
            }
            HorizontalDivider(color = Color.White.copy(alpha = 0.15f))
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(mic?.kind ?: "未找到输入", Modifier.weight(1f), fontWeight = FontWeight.Medium)
                TextButton({ go(1) }) { Text("切换设备  ›", color = mint) }
            }
            if (!app.active) {
                Button({ if (app.permission) app.start(Session.MONITOR) else app.requestPermission() },
                    Modifier.fillMaxWidth().heightIn(min = 52.dp),
                    enabled = !app.permission || mic != null, shape = RoundedCornerShape(14.dp),
                    colors = ButtonDefaults.buttonColors(containerColor = mint, contentColor = deep)) {
                    Icon(Icons.Default.PlayArrow, null)
                    Spacer(Modifier.width(6.dp))
                    Text(if (app.permission) "开始监测" else "允许麦克风访问",
                        fontWeight = FontWeight.Bold, fontSize = 16.sp)
                }
            }
        }
    }
    if (app.session == Session.CAPTION) {
        Panel("最近一句") { Text(app.caption.ifBlank { "等待语音…" }, fontSize = 24.sp) }
    } else if (app.session.bench) {
        Panel("独立台架") { Hint("当前运行台架测试，停止后到设备页查看回调和处理时间。") }
    } else {
        Panel("实时信号") {
            if (sample != null) {
                Graph(sample, spectrum = false)
                Graph(sample, spectrum = true)
                Field("峰值", number(sample.peak) + " dBFS")
                Field("主频", number(sample.dominantHz, 0) + " Hz")
            } else {
                Hint(if (running) "正在等待输入…" else "开始监测后显示波形和频谱。也可以用合成信号试验不同算法。")
                OutlinedButton({ go(2) }, Modifier.fillMaxWidth()) { Text("打开离线实验") }
            }
        }
    }
    Diagnostics(app)
}

@Composable
private fun Diagnostics(app: MainActivity) {
    val u = app.usage
    val c = app.counters
    Panel("运行指标") {
        Field("进程 CPU · 单核基准", u.cpu.toString() + " %")
        Field("已用 Java 堆", u.heapMb.toString() + " MiB")
        Field("电池电量", if (u.battery in 0..100) u.battery.toString() + " %" else "不可用")
        Field("电池瞬时电流", if (u.currentUa == Int.MIN_VALUE) "不可用" else
            number(u.currentUa / 1000.0) + " mA")
        Field("系统温控等级", if (u.thermal < 0) "—" else u.thermal.toString())
        HorizontalDivider()
        Text("最近一次输入监测", fontWeight = FontWeight.SemiBold)
        Field("采集帧数", c.frames.toString())
        Field("最慢回调", if (c.frames == 0L) "—" else number(c.worstNs / 1000.0) + " µs")
        Field("超时 / 设备溢出", "${c.misses} / ${c.xruns}")
        Field("跳过的显示窗口", c.skipped.toString())
        Hint("显示降采样不计为音频丢帧。端到端延迟需用外部仪器测量。")
    }
}

@Composable
internal fun Graph(first: Analysis, second: Analysis? = null, spectrum: Boolean) {
    val title = if (spectrum) "频谱" else "波形"
    Field(title, if (spectrum) "0 – 24 kHz" else "21.33 ms")
    val primary = colors.primary
    val grid = colors.outlineVariant
    val secondary = if (colors.surface.luminance() > 0.5) Color(0xFFC15C23) else Color(0xFFFFAD73)
    Canvas(Modifier.fillMaxWidth().height(112.dp).semantics { contentDescription = title }) {
        for (i in 0..4) {
            val y = size.height * i / 4
            drawLine(grid, Offset(0f, y), Offset(size.width, y))
        }
        val limit = max(0.001f, max(first.wave.maxOf { abs(it) },
            second?.wave?.maxOf { abs(it) } ?: 0f))
        fun plot(data: Analysis, color: Color) {
            val points = if (spectrum) data.spectrum else data.wave
            val path = Path()
            for ((i, point) in points.withIndex()) {
                val x = i * size.width / points.lastIndex
                val y = if (spectrum) (point / FLOOR).coerceIn(0f, 1f) * size.height
                    else center.y * (1 - 0.92f * point / limit)
                if (i == 0) path.moveTo(x, y) else path.lineTo(x, y)
            }
            drawPath(path, color, style = Stroke(1.4.dp.toPx(), join = StrokeJoin.Round))
        }
        plot(first, primary)
        if (second != null) plot(second, secondary.copy(alpha = 0.83f))
    }
}
