package org.anovahear.mobile

import android.media.AudioDeviceInfo.*

internal enum class Session(val title: String) {
    IDLE("已静音"), MONITOR("监测中"), CAPTION("字幕识别中"),
    USB("USB 台架运行中"), SCO("SCO 静默探测"), LE("LE 静默探测");

    val bench get() = this == USB || this == SCO || this == LE
}

// Ephemeral platform identifiers. Never include addresses or IDs in UI or diagnostics.
internal class Port(val type: Int, val id: Int, val input: Boolean, val output: Boolean,
                    private val address: String) {
    val kind get() = when (type) {
        TYPE_BUILTIN_MIC -> "内置麦克风"
        TYPE_USB_DEVICE -> "USB 声卡"
        TYPE_USB_HEADSET -> "USB 耳麦"
        TYPE_WIRED_HEADSET -> "有线耳麦"
        else -> "其他设备"
    }
    val monitorable get() = input && id > 0 && type in listOf(
        TYPE_BUILTIN_MIC, TYPE_USB_DEVICE, TYPE_USB_HEADSET, TYPE_WIRED_HEADSET)
    fun same(other: Port) = id == other.id && type == other.type && input == other.input &&
        output == other.output && address == other.address
    fun paired(other: Port) = id > 0 && other.id > 0 && id != other.id &&
        type == other.type && address.isNotBlank() && address == other.address
}

internal class Routes(private val all: List<Port> = emptyList()) {
    val microphones = all.filter { it.monitorable }
    val a2dp = all.count { it.type == TYPE_BLUETOOTH_A2DP && it.output }
    fun pair(route: Session): Pair<Port, Port>? {
        val type = when (route) {
            Session.USB -> TYPE_USB_DEVICE
            Session.SCO -> TYPE_BLUETOOTH_SCO
            Session.LE -> TYPE_BLE_HEADSET
            else -> return null
        }
        val input = all.singleOrNull { it.type == type && it.input } ?: return null
        val output = all.singleOrNull { it.type == type && it.output } ?: return null
        return if (input.paired(output)) input to output else null
    }

    fun verified(route: Session, current: Routes): Pair<Port, Port>? {
        val before = pair(route) ?: return null
        val now = current.pair(route) ?: return null
        return now.takeIf { before.first.same(now.first) && before.second.same(now.second) }
    }
}

internal class CaptionLine {
    private var text = ""
    private var expires = 0L

    fun update(value: String, now: Long) {
        text = value.trim().take(160)
        expires = now + 5000
    }
    fun read(now: Long): String {
        if (now >= expires) clear()
        return text
    }
    fun clear() {
        text = ""
        expires = 0L
    }
}
