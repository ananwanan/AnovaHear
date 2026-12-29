package org.anovahear.mobile

import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import java.util.Locale

@Composable
internal fun Devices(app: MainActivity) {
    Heading("音频设备", "仅在前台使用所选设备，连接变化后不会自动恢复。")
    Panel("监测输入") {
        if (app.routes.microphones.isEmpty()) Hint("未检测到可选麦克风")
        app.routes.microphones.forEachIndexed { index, port ->
            val selected = app.selected == index
            FilterChip(selected, { app.select(index) },
                label = { Text((if (selected) "✓  " else "") + port.kind + "  ·  " + (index + 1)) },
                modifier = Modifier.fillMaxWidth(), enabled = !app.active)
        }
        OutlinedButton({ app.refresh() }, Modifier.fillMaxWidth(), enabled = !app.active) {
            Text("重新扫描设备")
        }
    }
    Panel("USB 与蓝牙") {
        for (mode in listOf(Session.USB, Session.SCO, Session.LE)) {
            val available = app.routes.pair(mode) != null
            Field(mode.name + " 双向端口", if (available) "可用" else "缺失或不唯一")
        }
        Field("A2DP 输出数", app.routes.a2dp.toString())
        Hint("A2DP 仅显示连接数量。SCO 和 LE 探测始终输出静音。")
    }
    Panel("隔离台架") {
        Hint("仅 USB 双向声卡可输出受保护的直通信号。不得连接听者或耳机。确认独立限幅和硬件静音后才能开始。")
        if (!app.permission) Action("申请麦克风权限") { app.requestPermission() }
        for ((route, title) in listOf(Session.USB to "USB 受保护直通",
            Session.SCO to "SCO 静默探测", Session.LE to "LE 静默探测")) {
            OutlinedButton({ app.confirmBench(route) }, Modifier.fillMaxWidth(),
                enabled = app.permission && !app.active && app.routes.pair(route) != null) {
                Text(title)
            }
        }
    }
    if (app.report.isNotEmpty()) Panel("最近一次台架报告") {
        Text(app.report, fontFamily = FontFamily.Monospace, fontSize = 13.sp)
        Hint("回调与 DSP 时间单位为纳秒。报告只保留在当前页面会话中。")
    }
    Panel("外部控制") {
        val link = app.companionLink
        Field("树莓派 / MCU", when {
            !link.present -> "未连接专用控制端口"
            link.permitted -> "USB 控制端口已授权"
            else -> "需要授权"
        })
        if (link.present && !link.permitted) {
            Action("授权 USB 控制端口", !app.active) { link.authorize() }
        } else if (link.permitted) {
            val enabled = !app.active && !link.busy
            Action("查询外设状态", enabled) { link.send(false) }
            OutlinedButton({ link.send(true) }, Modifier.fillMaxWidth(), enabled = enabled) {
                Text("请求外设停止")
            }
        }
        if (link.status.isNotBlank()) Text(link.status)
        Hint("仅连接可信的 AnovaHear Control 有线端口。远程停止不能替代台架硬件静音。")
        HorizontalDivider()
        Hint("连接 USB 或蓝牙键盘，按 S 查询状态，按 M 停止并静音。外部按键不能启动采集或解除静音。")
    }
}

@Composable
private fun Choices(options: List<String>, selected: Int, choose: (Int) -> Unit) {
    options.indices.chunked(3).forEach { group ->
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            for (i in group) {
                FilterChip(selected == i, { choose(i) }, label = { Text(options[i], fontSize = 13.sp) },
                    modifier = Modifier.weight(1f).heightIn(min = 43.dp))
            }
        }
    }
}

@Composable
internal fun Lab() {
    val modes = listOf("直通", "等增益", "压缩", "移频", "降噪")
    var scene by rememberSaveable { mutableIntStateOf(1) }
    var mode by rememberSaveable { mutableIntStateOf(0) }
    Heading("离线实验", "仅处理合成信号，不使用麦克风，不播放声音。")
    Panel("合成场景") {
        Choices(listOf("安静", "对话", "嘈杂"), scene) { scene = it }
        Hint(listOf("低电平 1500 Hz 单音", "750 Hz 与 6000 Hz 双音，模拟低频与高频线索",
            "相同双音叠加固定种子的宽带噪声")[scene])
        HorizontalDivider()
        Text("处理方式", fontWeight = FontWeight.SemiBold)
        Choices(modes, mode) { mode = it }
        Hint(listOf("逐样本复制，保留原始参考。",
            "3000 Hz 分频后以相同增益重构。", "双频段动态压缩，采用固定实验参数。",
            "3000 Hz 以上进行非线性频率压缩。", "按 48 帧估计增益，使用确定性降噪。")[mode])
    }
    key(scene, mode) {
        var data by remember { mutableStateOf<Comparison?>(null) }
        var busy by remember { mutableStateOf(true) }
        LaunchedEffect(Unit) {
            val s = scene
            val m = mode
            data = withContext(Dispatchers.Default) { Comparison.decode(Native.compare(s, m)) }
            busy = false
        }
        Panel("对比结果") {
            val value = data
            if (value == null) {
                Hint(if (busy) "计算中…" else "无法完成比较")
            } else {
                Field("算法对齐偏移", "${value.delay} 帧  ·  " + number(value.delay / 48.0, 3) + " ms")
                Field("平均电平 · 原始 / 处理", number(value.reference.rms) + " / " +
                    number(value.candidate.rms) + " dBFS")
                Field("最大绝对差", String.format(Locale.ROOT, "%.3g FS", value.maxError))
                Hint("绿色为原始信号，橙色为处理结果。两条曲线使用相同刻度。")
                Graph(value.reference, value.candidate, false)
                Graph(value.reference, value.candidate, true)
                Hint("已按算法偏移对齐。偏移不包含设备缓冲，不能用于判断真实听感。")
            }
        }
    }
}

@Composable
internal fun Captions(app: MainActivity) {
    Heading("中文字幕", "普通话  ·  本地离线识别")
    Panel("最近一句") {
        Text(app.caption.ifBlank { when {
            app.session != Session.CAPTION -> "暂无字幕"
            app.inputReady -> "等待语音…"
            else -> "正在加载中文模型…"
        } },
            Modifier.fillMaxWidth().heightIn(min = 126.dp), fontSize = 28.sp, lineHeight = 42.sp)
        HorizontalDivider()
        Hint("新内容替换上一句，5 秒后清除。只在本机内存中显示，不保存语音和文本。")
    }
    if (!app.hasModel) Hint("本安装包不含离线模型，仍可使用字幕演示。")
    else if (!app.permission) Action("申请麦克风权限") { app.requestPermission() }
    else if (!app.active) Action("开始离线字幕", app.routes.microphones.isNotEmpty()) {
        app.start(Session.CAPTION)
    }
    OutlinedButton({ app.demo() }, Modifier.fillMaxWidth(), enabled = !app.active) {
        Text("演示字幕")
    }
    Panel("使用说明") {
        Field("输入", app.routes.microphones.getOrNull(app.selected)?.kind ?: "无可用输入")
        Field("识别模型", if (app.hasModel) "Vosk 中文 0.22" else "未安装")
        Hint("请先征得在场人员同意。开始识别会占用麦克风，离开应用自动停止。识别可能出错，请核实重要信息。")
    }
}

@Composable
internal fun Settings(app: MainActivity, theme: Int, change: (Int) -> Unit) {
    Heading("设置", "AnovaHear  ·  M7.6")
    Panel("外观") { Choices(listOf("跟随系统", "浅色", "深色"), theme, change) }
    Panel("权限与隐私") {
        Field("麦克风权限", if (app.permission) "已授权" else "未授权")
        if (!app.permission) Action("申请麦克风权限") { app.requestPermission() }
        OutlinedButton({ app.settings() }, Modifier.fillMaxWidth()) { Text("打开应用设置") }
        Hint("仅记住主题。音频、字幕、端口地址和分析结果不写入文件，不上传。系统权限变更可能会结束应用。")
    }
    Panel("研究用途") {
        Hint("本应用用于信号分析与隔离台架测试。没有通过听用验证，请勿用于个人助听或推导听力参数。")
    }
}
