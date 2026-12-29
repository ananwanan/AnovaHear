package org.anovahear.mobile

import android.content.Context
import java.io.File
import java.io.IOException
import java.util.zip.ZipInputStream
import kotlinx.coroutines.*
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import org.json.JSONObject
import org.vosk.LibVosk
import org.vosk.Model
import org.vosk.Recognizer

// Model setup and inference are serialized on a worker. Every session owns
// its model and recognizer until inference finishes, including cancellation.
internal object Mandarin {
    const val NAME = "vosk-model-small-cn-0.22"
    private val lock = Mutex()

    private fun unpack(context: Context): File {
        val folder = File(context.noBackupFilesDir, NAME)
        val marker = File(folder, ".complete")
        if (marker.isFile) return folder
        val prefix = folder.canonicalPath + File.separator
        ZipInputStream(context.assets.open("$NAME.zip")).use { zip ->
            while (true) {
                val entry = zip.nextEntry ?: break
                if (entry.isDirectory) continue
                val target = File(context.noBackupFilesDir, entry.name)
                if (!target.canonicalPath.startsWith(prefix)) throw IOException()
                target.parentFile?.mkdirs()
                target.outputStream().buffered().use { zip.copyTo(it) }
            }
        }
        if (!File(folder, "am/final.mdl").isFile) throw IOException()
        marker.createNewFile()
        return folder
    }

    suspend fun use(context: Context, task: suspend (Recognizer) -> Unit) {
        lock.withLock {
            val folder = unpack(context)
            currentCoroutineContext().ensureActive()
            LibVosk.vosk_set_log_level(-1)
            Model(folder.path).use { model ->
                Recognizer(model, RATE.toFloat()).use { recognizer ->
                    currentCoroutineContext().ensureActive()
                    task(recognizer)
                }
            }
        }
    }
}

internal class LocalCaptions(
    private val context: Context,
    private val scope: CoroutineScope,
    private val onReady: () -> Unit,
    private val update: (String) -> Unit,
    private val failed: (String) -> Unit
) {
    private val input = Channel<ShortArray>(2)
    private var job: Job? = null

    fun start() {
        job = scope.launch(Dispatchers.IO) {
            try {
                Mandarin.use(context) { engine ->
                    withContext(Dispatchers.Main) { onReady() }
                    var previous = ""
                    for (packet in input) {
                        ensureActive()
                        val end = engine.acceptWaveForm(packet, packet.size)
                        val text = if (end) JSONObject(engine.result).optString("text")
                            else JSONObject(engine.partialResult).optString("partial")
                        if (text.isNotBlank() && text != previous) {
                            val line = text.replace(" ", "")
                            withContext(Dispatchers.Main) { update(line) }
                        }
                        previous = if (end) "" else text
                    }
                }
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (_: Exception) {
                withContext(Dispatchers.Main) { failed("本地中文模型缺失或加载失败") }
            } catch (_: LinkageError) {
                withContext(Dispatchers.Main) { failed("此设备无法运行本地识别引擎") }
            }
        }
    }

    fun accept(packet: ShortArray) = input.trySend(packet).isSuccess

    fun stop() {
        job?.cancel()
        input.cancel()
    }
}
