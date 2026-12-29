package org.anovahear.mobile

import android.Manifest.permission.RECORD_AUDIO
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager.PERMISSION_GRANTED
import android.media.*
import android.net.Uri
import android.os.*
import android.provider.Settings
import android.view.KeyEvent
import android.view.WindowManager.LayoutParams.*
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts.RequestPermission
import androidx.compose.runtime.*
import androidx.datastore.preferences.core.edit
import androidx.datastore.preferences.core.intPreferencesKey
import androidx.datastore.preferences.preferencesDataStore
import androidx.lifecycle.lifecycleScope
import kotlinx.coroutines.*
import kotlinx.coroutines.flow.catch
import kotlinx.coroutines.flow.map
import org.anovahear.bench.BenchAudio

private val Context.preferences by preferencesDataStore("appearance")
private val themeKey = intPreferencesKey("theme")

internal data class Counters(
    val frames: Long = 0, val worstNs: Long = 0, val misses: Long = 0,
    val xruns: Long = 0, val skipped: Long = 0
)
internal data class Resources(
    val cpu: Long = 0, val heapMb: Long = 0, val battery: Int = -1,
    val currentUa: Int = Int.MIN_VALUE, val thermal: Int = -1
)

internal class MainActivity : ComponentActivity() {
    private val audio by lazy { getSystemService(AudioManager::class.java) }
    private val main = Handler(Looper.getMainLooper())
    val companionLink by lazy { CompanionLink(this, lifecycleScope) }
    private val focus by lazy {
        AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN)
            .setAudioAttributes(AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_MEDIA)
                .setContentType(AudioAttributes.CONTENT_TYPE_SPEECH).build())
            .setWillPauseWhenDucked(true)
            .setOnAudioFocusChangeListener({ if (it < 0 && active) stop("音频焦点丢失", 3) }, main)
            .build()
    }
    private val changes = object : AudioDeviceCallback() {
        override fun onAudioDevicesAdded(devices: Array<out AudioDeviceInfo>) = refresh()
        override fun onAudioDevicesRemoved(devices: Array<out AudioDeviceInfo>) = refresh()
    }
    private val request = registerForActivityResult(RequestPermission()) { granted ->
        permission = granted && permitted()
        message = if (permission) "已授权，请手动开始" else "麦克风未授权，仍可使用离线实验"
    }
    private var foreground = false
    private companion object {
        // A failed close must survive Activity recreation in the same process.
        var quarantined = false
    }
    private var monitoring: Job? = null
    private var telemetry: Job? = null
    private var speech: LocalCaptions? = null
    var inputReady by mutableStateOf(false)
        private set
    val hasModel by lazy { assets.list("")?.contains(Mandarin.NAME + ".zip") == true }
    private val line = CaptionLine()
    private var demoIndex = 0
    private val expiry = Runnable { caption = line.read(SystemClock.elapsedRealtime()) }

    var session by mutableStateOf(Session.IDLE)
        private set
    val active get() = session != Session.IDLE
    var permission by mutableStateOf(false)
        private set
    var routes by mutableStateOf(Routes())
        private set
    var selected by mutableIntStateOf(0)
        private set
    var pending by mutableStateOf<Session?>(null)
        private set
    var message by mutableStateOf("")
        private set
    var caption by mutableStateOf("")
        private set
    var analysis by mutableStateOf<Analysis?>(null)
        private set
    var counters by mutableStateOf(Counters())
        private set
    var usage by mutableStateOf(Resources())
        private set
    var report by mutableStateOf("")
        private set
    var elapsed by mutableLongStateOf(0L)
        private set

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        val appearance = preferences.data.map { it[themeKey] ?: 0 }.catch { emit(0) }
        setContent {
            val theme by appearance.collectAsState(initial = 0)
            App(this, theme) { value ->
                lifecycleScope.launch {
                    try {
                        preferences.edit { it[themeKey] = value }
                    } catch (_: java.io.IOException) {
                        message = "无法保存主题"
                    }
                }
            }
        }
    }

    override fun onResume() {
        super.onResume()
        foreground = true
        permission = permitted()
        refresh()
        audio.registerAudioDeviceCallback(changes, main)
        telemetry = lifecycleScope.launch {
            val battery = getSystemService(BatteryManager::class.java)
            val power = getSystemService(PowerManager::class.java)
            val runtime = Runtime.getRuntime()
            var cpu = android.os.Process.getElapsedCpuTime()
            var time = SystemClock.elapsedRealtime()
            while (isActive) {
                delay(1000)
                val now = SystemClock.elapsedRealtime()
                val spent = android.os.Process.getElapsedCpuTime()
                usage = Resources((spent - cpu) * 100 / (now - time).coerceAtLeast(1),
                    (runtime.totalMemory() - runtime.freeMemory()) / 1048576,
                    battery.getIntProperty(BatteryManager.BATTERY_PROPERTY_CAPACITY),
                    battery.getIntProperty(BatteryManager.BATTERY_PROPERTY_CURRENT_NOW),
                    power.currentThermalStatus)
                cpu = spent
                time = now
            }
        }
    }

    override fun onPause() {
        foreground = false
        companionLink.reset(false)
        stop(if (active) "已离开前台，请重新开始" else "", 5)
        telemetry?.cancel()
        audio.unregisterAudioDeviceCallback(changes)
        super.onPause()
    }

    override fun onKeyDown(keyCode: Int, event: KeyEvent): Boolean {
        when (keyCode) {
            KeyEvent.KEYCODE_M -> stop("外部静音指令已执行", 1)
            KeyEvent.KEYCODE_S -> message = "当前状态 · " + session.title
            else -> return super.onKeyDown(keyCode, event)
        }
        return true
    }

    fun requestPermission() {
        if (!active && foreground) request.launch(RECORD_AUDIO)
    }

    fun settings() {
        stop()
        startActivity(Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS,
            Uri.fromParts("package", packageName, null)))
    }

    private fun permitted() = checkSelfPermission(RECORD_AUDIO) == PERMISSION_GRANTED

    private fun scan() = Routes(audio.getDevices(
        AudioManager.GET_DEVICES_INPUTS or AudioManager.GET_DEVICES_OUTPUTS).map {
        Port(it.type, it.id, it.isSource, it.isSink, it.address.orEmpty())
    })

    fun refresh() {
        if (!foreground) return
        companionLink.reset(true)
        if (active || pending != null) stop("设备已变化，请重新选择", 4)
        routes = scan()
        selected = routes.microphones.indexOfFirst {
            it.type == AudioDeviceInfo.TYPE_BUILTIN_MIC
        }.coerceAtLeast(0)
    }

    fun select(index: Int) {
        if (!active && index in routes.microphones.indices) selected = index
    }

    fun confirmBench(route: Session?) {
        if (!active && (route == null || routes.pair(route) != null)) pending = route
    }

    fun start(mode: Session) {
        if (active || !foreground || mode == Session.IDLE || companionLink.busy) return
        val confirmed = pending == mode
        pending = null
        if (quarantined) {
            message = "关闭设备失败，请保持独立静音并终止应用"
            return
        }
        permission = permitted()
        if (!permission || audio.isMicrophoneMute) {
            message = "请检查麦克风权限与系统静音开关"
            return
        }
        val current = scan()
        val input = routes.microphones.getOrNull(selected)
        val pair = routes.verified(mode, current)
        if ((mode.bench && (!confirmed || pair == null)) ||
            (!mode.bench && (input == null || current.microphones.none { it.same(input) }))) {
            refresh()
            message = "设备不可用或已变化，请重新选择"
            return
        }
        if (audio.requestAudioFocus(focus) != AudioManager.AUDIOFOCUS_REQUEST_GRANTED) {
            message = "未获得音频焦点"
            return
        }
        window.addFlags(FLAG_SECURE)
        session = mode
        message = ""
        elapsed = 0
        clearCaption()
        val origin = SystemClock.elapsedRealtime()
        try {
            when (mode) {
                Session.MONITOR -> openInput(requireNotNull(input))
                Session.CAPTION -> {
                    speech = LocalCaptions(applicationContext, lifecycleScope,
                        { openInput(requireNotNull(input)) }, ::showCaption) { stop(it, 6) }
                    speech?.start()
                }
                else -> {
                    val (source, sink) = requireNotNull(pair)
                    report = ""
                    if (!BenchAudio.start(source.id, sink.id, mode != Session.USB,
                            permitted(), confirmed)) stop("台架启动失败，请查看报告", 6)
                }
            }
        } catch (_: SecurityException) {
            stop("麦克风访问受限", 2)
        }
        if (!active) return
        window.addFlags(FLAG_KEEP_SCREEN_ON)
        monitoring = lifecycleScope.launch {
            val stats = LongArray(5)
            var packet = ShortArray(4800)
            while (isActive && active) {
                permission = permitted()
                elapsed = (SystemClock.elapsedRealtime() - origin) / 1000
                if (!permission || audio.isMicrophoneMute) {
                    stop("麦克风访问已中断", 2)
                } else if (mode.bench && !BenchAudio.poll()) {
                    stop("台架已停止，请查看报告", 6)
                } else if (inputReady) {
                    val pcm = FloatArray(SIZE)
                    val result = Native.snapshot(pcm, stats)
                    counters = Counters(stats[0], stats[1], stats[2], stats[3], stats[4])
                    if (result < 0) stop(when (result) {
                        -2 -> if (stats[0] == 0L) "麦克风启动超时" else "输入停滞超过 100 ms"
                        -3 -> "输入数据格式异常"
                        -4 -> "字幕缓冲区已满"
                        -5 -> "输入回调超时"
                        -6 -> "输入缓冲异常或计数器不可用"
                        -7 -> "输入设备已改变"
                        else -> "输入设备中断"
                    } + "，已停止", 6)
                    if (mode == Session.CAPTION && result >= 0 && Native.speech(packet)) {
                        if (speech?.accept(packet) != true) stop("字幕识别跟不上输入，已停止", 6)
                        packet = ShortArray(4800)
                    }
                    if (result == 1) analysis = withContext(Dispatchers.Default) { analyze(pcm) }
                }
                delay(if (mode.bench) 25 else 50)
            }
        }
    }

    private fun openInput(input: Port) {
        if (!foreground || !active || !permitted() || audio.isMicrophoneMute ||
            scan().microphones.none { it.same(input) }) {
            stop("输入设备或权限已变化", 4)
            return
        }
        counters = Counters()
        inputReady = Native.openInput(input.id, permitted(), session == Session.CAPTION)
        if (!inputReady) stop("无法打开所选输入，请检查 48 kHz 单声道支持", 6)
    }

    fun stop(reason: String = "已停止并静音", code: Int = 0) {
        val before = session
        session = Session.IDLE
        pending = null
        monitoring?.cancel()
        analysis = null
        if (before.bench) {
            report = BenchAudio.stop(code)
            quarantined = report.startsWith("Close failed")
        } else if (before == Session.MONITOR || before == Session.CAPTION) {
            inputReady = false
            quarantined = !Native.closeInput()
            speech?.stop()
            speech = null
        }
        if (before != Session.IDLE) audio.abandonAudioFocusRequest(focus)
        window.clearFlags(FLAG_KEEP_SCREEN_ON or FLAG_SECURE)
        clearCaption()
        message = if (quarantined) "关闭设备失败，请保持独立静音并终止应用" else reason
    }

    fun demo() {
        if (!active) {
            val examples = listOf("演示 · 下午三点在图书馆见。", "演示 · 我会带上那本书。")
            showCaption(examples[demoIndex++ % examples.size])
        }
    }

    private fun showCaption(text: String) {
        val now = SystemClock.elapsedRealtime()
        line.update(text, now)
        caption = line.read(now)
        main.removeCallbacks(expiry)
        main.postDelayed(expiry, 5000)
    }

    private fun clearCaption() {
        main.removeCallbacks(expiry)
        line.clear()
        caption = ""
    }
}
