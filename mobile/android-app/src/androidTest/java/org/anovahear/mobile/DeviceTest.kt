package org.anovahear.mobile

import androidx.test.platform.app.InstrumentationRegistry
import java.nio.ByteBuffer
import java.nio.ByteOrder
import kotlinx.coroutines.runBlocking
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Assume.assumeTrue
import org.junit.Test

// No device I/O or microphone permission. Exercise the actual packaged JNI
// and speech runtime. Never include recognition content in failure output.
class DeviceTest {
    private val app = InstrumentationRegistry.getInstrumentation().targetContext

    @Test fun nativeComparisonsAndRejection() {
        for (scene in 0..2) {
            for (mode in 0..4) {
                val result = requireNotNull(Comparison.decode(Native.compare(scene, mode)))
                if (mode == 0) assertEquals(0f, result.maxError, 0f)
                if (mode == 1) assertTrue(result.maxError <= 1e-6f)
                if (scene == 0) assertEquals(1500f, result.reference.dominantHz, 0f)
            }
        }
        assertNull(Native.compare(-1, 0))
        assertNull(Native.compare(0, 5))
        assertFalse(Native.openInput(1, false, false))
        assertFalse(Native.openInput(0, true, true))
        assertFalse(Native.speech(ShortArray(1)))
        assertEquals(-1, Native.snapshot(FloatArray(0), LongArray(0)))
        assertTrue(Native.closeInput())
    }

    @Test fun modelAcceptsSilence() = runBlocking {
        assumeTrue(app.assets.list("")!!.contains(Mandarin.NAME + ".zip"))
        Mandarin.use(app) { recognizer ->
            val silence = ShortArray(4800)
            repeat(12) { recognizer.acceptWaveForm(silence, silence.size) }
            assertTrue(JSONObject(recognizer.finalResult).optString("text").isBlank())
        }
    }

    @Test fun optionalGeneratedMandarin() = runBlocking {
        val assets = InstrumentationRegistry.getInstrumentation().context.assets
        assumeTrue(assets.list("")!!.contains("generated.pcm"))
        val bytes = assets.open("generated.pcm").use { it.readBytes() }
        val pcm = ByteBuffer.wrap(bytes).order(ByteOrder.LITTLE_ENDIAN).asShortBuffer()
        Mandarin.use(app) { engine ->
            val packet = ShortArray(4800)
            val results = StringBuilder()
            while (pcm.hasRemaining()) {
                val n = minOf(pcm.remaining(), packet.size)
                pcm.get(packet, 0, n)
                if (engine.acceptWaveForm(packet, n)) results.append(JSONObject(engine.result).optString("text"))
            }
            results.append(JSONObject(engine.finalResult).optString("text"))
            assertTrue(results.toString().replace(" ", "").contains("图书馆"))
        }
    }
}
