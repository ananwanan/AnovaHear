package org.anovahear.mobile

import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.hardware.usb.*
import android.hardware.usb.UsbConstants.*
import androidx.compose.runtime.*
import kotlinx.coroutines.*

// Status and stop only. An echoed ticket rejects a delayed response, but is
// not authentication. Use a trusted, dedicated, point-to-point cable.
internal object ControlFrame {
    fun request(stop: Boolean, ticket: UInt): ByteArray =
        ("AH1" + (if (stop) "M" else "S") + ticket.toString(16).padStart(8, '0') + "\n")
            .toByteArray(Charsets.US_ASCII)

    fun parse(request: ByteArray, reply: ByteArray): Char? {
        if (request.size != 13 || reply.size != 13 ||
            request.indices.any { it != 3 && request[it] != reply[it] }) return null
        val op = request[3].toInt().toChar()
        val answer = reply[3].toInt().toChar()
        return answer.takeIf { (op == 'S' && it in "RX") || (op == 'M' && it in "TX") }
    }
}

internal class CompanionLink(private val context: Context, private val scope: CoroutineScope) {
    private val manager = context.getSystemService(UsbManager::class.java)
    private var selected: UsbDevice? = null
    private var operation: Job? = null
    var present by mutableStateOf(false)
        private set
    var permitted by mutableStateOf(false)
        private set
    var busy by mutableStateOf(false)
        private set
    var status by mutableStateOf("")
        private set

    private fun device() = manager?.deviceList?.values?.singleOrNull {
        it.productName == "AnovaHear Control" && it.interfaceCount == 2 &&
            it.getInterface(0).interfaceClass == USB_CLASS_COMM &&
            it.getInterface(0).interfaceSubclass == 2 &&
            it.getInterface(1).interfaceClass == USB_CLASS_CDC_DATA
    }

    fun reset(scan: Boolean) {
        operation?.cancel()
        busy = false
        selected = if (scan) runCatching { device() }.getOrNull() else null
        present = selected != null
        permitted = selected?.let { manager.hasPermission(it) } == true
        status = ""
    }

    fun authorize() {
        val peer = selected ?: return
        // A grant never sends a command. Recheck the permission on resume.
        val intent = Intent("org.anovahear.mobile.USB_CONTROL").setPackage(context.packageName)
        val reply = PendingIntent.getBroadcast(context, 0, intent, PendingIntent.FLAG_IMMUTABLE)
        try {
            manager.requestPermission(peer, reply)
        } catch (_: RuntimeException) {
            status = "无法申请 USB 权限，请重新扫描"
        }
    }

    fun send(stop: Boolean) {
        val peer = selected ?: return
        if (!permitted || busy) return
        busy = true
        status = "等待设备应答…"
        operation = scope.launch {
            val answer = withContext(Dispatchers.IO) {
                try {
                    exchange(peer, stop)
                } catch (_: RuntimeException) {
                    null
                }
            }
            status = when (answer) {
                'R' -> "设备进程存在，输出状态未知"
                'T' -> "设备收到停止请求，请在台架核实静音"
                'X' -> "设备进程已退出，仍需核实静音"
                else -> "未收到有效应答，请使用独立硬件静音"
            }
            busy = false
        }
    }

    private fun exchange(peer: UsbDevice, stop: Boolean): Char? {
        if (device() != peer || !manager.hasPermission(peer)) return null
        val control = peer.getInterface(0)
        val data = peer.getInterface(1)
        val endpoints = (0 until data.endpointCount).map { data.getEndpoint(it) }
            .filter { it.type == USB_ENDPOINT_XFER_BULK }
        val rx = endpoints.singleOrNull { it.direction == USB_DIR_IN } ?: return null
        val tx = endpoints.singleOrNull { it.direction == USB_DIR_OUT } ?: return null
        val link = manager.openDevice(peer) ?: return null
        try {
            // Never force a driver off a busy interface. Assert CDC DTR for
            // this short exchange. Closing releases all claimed interfaces.
            if (!link.claimInterface(control, false) || !link.claimInterface(data, false) ||
                link.controlTransfer(0x21, 0x22, 1, control.id, null, 0, 250) != 0) return null
            val frame = ControlFrame.request(stop, System.nanoTime().toUInt())
            if (link.bulkTransfer(tx, frame, frame.size, 250) != frame.size) return null
            val buffer = ByteArray(64)
            val count = link.bulkTransfer(rx, buffer, buffer.size, 750)
            if (count != frame.size) return null
            return ControlFrame.parse(frame, buffer.copyOf(count))
        } finally {
            link.close()
        }
    }
}
