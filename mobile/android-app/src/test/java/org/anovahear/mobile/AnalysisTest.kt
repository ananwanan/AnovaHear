package org.anovahear.mobile

import android.media.AudioDeviceInfo.*
import kotlin.math.PI
import kotlin.math.sin
import org.junit.Assert.*
import org.junit.Test

class AnalysisTest {
    @Test fun controlRejectsStaleTruncatedAndUnexpectedReplies() {
        val query = ControlFrame.request(false, 0xcafeu)
        val stop = ControlFrame.request(true, 0xcafeu)
        assertEquals("AH1S0000cafe\n", query.decodeToString())
        assertEquals("AH1M0000cafe\n", stop.decodeToString())
        val running = "AH1R0000cafe\n".toByteArray()
        val stopping = "AH1T0000cafe\n".toByteArray()
        assertEquals('R', ControlFrame.parse(query, running))
        assertEquals('T', ControlFrame.parse(stop, stopping))
        assertNull(ControlFrame.parse(query, stopping))
        assertNull(ControlFrame.parse(stop, running))
        assertNull(ControlFrame.parse(query, running.copyOf(12)))
        assertNull(ControlFrame.parse(ControlFrame.request(false, 42u), running))
    }

    @Test fun alignedToneAndSilence() {
        val tone = analyze(FloatArray(SIZE) { (0.5 * sin(2 * PI * 1500 * it / RATE)).toFloat() })
        assertEquals(1500f, tone.dominantHz, 0f)
        assertEquals(-6.0206f, tone.spectrum[32], 0.001f)
        assertEquals(-6.0206f, tone.peak, 0.001f)
        assertEquals(-9.0309f, tone.rms, 0.001f)
        val silent = analyze(FloatArray(SIZE))
        assertTrue(silent.spectrum.all { it == FLOOR })
        assertEquals(FLOOR, silent.rms, 0f)
        assertEquals(0f, silent.dominantHz, 0f)
    }

    @Test fun invalidSamplesAndLabPackets() {
        assertThrows(IllegalArgumentException::class.java) { analyze(FloatArray(0)) }
        assertThrows(IllegalArgumentException::class.java) { analyze(FloatArray(SIZE) { Float.NaN }) }
        assertNull(Comparison.decode(null))
        assertNull(Comparison.decode(FloatArray(2 * SIZE)))
        val data = FloatArray(2 * SIZE + 1)
        data[0] = 1f
        assertNull(Comparison.decode(data))
        data[0] = 32f
        data[1] = Float.POSITIVE_INFINITY
        assertNull(Comparison.decode(data))
        data[1] = 0.25f
        assertEquals(0.25f, Comparison.decode(data)!!.maxError, 0f)
    }

    @Test fun onlyTheSameUniqueDuplexPairCanArm() {
        fun port(id: Int, address: String, source: Boolean, type: Int = TYPE_USB_DEVICE) =
            Port(type, id, source, !source, address)
        val input = port(1, "a", true)
        val output = port(2, "a", false)
        val seen = Routes(listOf(input, output))
        assertNotNull(seen.verified(Session.USB, seen))
        assertNull(seen.pair(Session.SCO))
        for (ports in listOf(listOf(input), listOf(input, output, output),
            listOf(input, port(1, "a", false)), listOf(input, port(2, "b", false)),
            listOf(port(1, "", true), port(2, "", false)),
            listOf(port(1, "b", true), port(2, "b", false)),
            listOf(input, port(3, "a", false)),
            listOf(input, port(2, "a", false, TYPE_USB_HEADSET)))) {
            assertNull(seen.verified(Session.USB, Routes(ports)))
        }
        val wireless = Routes(listOf(port(1, "a", true, TYPE_BLE_HEADSET),
            port(2, "a", false, TYPE_BLE_HEADSET), port(3, "b", false, TYPE_BLUETOOTH_A2DP)))
        assertTrue(wireless.microphones.isEmpty())
        assertNotNull(wireless.pair(Session.LE))
        assertEquals(1, wireless.a2dp)
        assertNull(wireless.pair(Session.USB))
    }

    @Test fun latestOnlyAndBoundedLifetime() {
        val line = CaptionLine()
        line.update("a", 0)
        line.update("b".repeat(200), 10)
        assertEquals("b".repeat(160), line.read(5009))
        assertEquals("", line.read(5010))
        line.update("c", 5100)
        line.clear()
        assertEquals("", line.read(5101))
    }
}
