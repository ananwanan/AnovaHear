package org.anovahear.mobile

import kotlin.math.*

internal object Native {
    init { System.loadLibrary("anovahear_dsp") }

    external fun compare(scene: Int, mode: Int): FloatArray?
    external fun openInput(id: Int, permission: Boolean, captions: Boolean): Boolean
    external fun speech(samples: ShortArray): Boolean
    external fun closeInput(): Boolean
    external fun snapshot(samples: FloatArray, counters: LongArray): Int
}

internal const val SIZE = 1024
internal const val RATE = 48000
internal const val FLOOR = -96f

internal data class Analysis(
    val wave: FloatArray,
    val spectrum: FloatArray,
    val rms: Float,
    val peak: Float,
    val dominantHz: Float
)

internal data class Comparison(
    val reference: Analysis, val candidate: Analysis, val delay: Int, val maxError: Float
) {
    companion object {
        fun decode(data: FloatArray?): Comparison? {
            if (data == null || data.size != 1 + 2 * SIZE || data.any { !it.isFinite() } ||
                data[0] !in listOf(0f, 32f, 512f)) return null
            val reference = data.copyOfRange(1, 1 + SIZE)
            val candidate = data.copyOfRange(1 + SIZE, data.size)
            return Comparison(analyze(reference), analyze(candidate), data[0].toInt(),
                reference.indices.maxOf { abs(reference[it] - candidate[it]) })
        }
    }
}

private fun db(x: Double) = max(FLOOR, (20 * log10(x)).toFloat())

// Display analysis on a worker only. Periodic Hann, one-sided peak amplitude
// with coherent gain compensation. Preserve normalized full-scale readings.
internal fun analyze(samples: FloatArray): Analysis {
    require(samples.size == SIZE && samples.all { it.isFinite() })
    var peak = 0f
    var energy = 0.0
    val real = DoubleArray(SIZE)
    val imag = DoubleArray(SIZE)
    for (i in samples.indices) {
        val x = samples[i]
        peak = max(peak, abs(x))
        energy += x.toDouble() * x
        val reversed = Integer.reverse(i) ushr (32 - Integer.numberOfTrailingZeros(SIZE))
        real[reversed] = x * (0.5 - 0.5 * cos(2 * PI * i / SIZE))
    }
    var stride = 2
    while (stride <= SIZE) {
        for (j in 0 until stride / 2) {
            val angle = -2 * PI * j / stride
            val c = cos(angle)
            val s = sin(angle)
            for (a in j until SIZE step stride) {
                val b = a + stride / 2
                val r = real[b] * c - imag[b] * s
                val v = real[b] * s + imag[b] * c
                real[b] = real[a] - r
                imag[b] = imag[a] - v
                real[a] += r
                imag[a] += v
            }
        }
        stride *= 2
    }
    val spectrum = FloatArray(SIZE / 2 + 1) { k ->
        val scale = if (k == 0 || k == SIZE / 2) 2.0 else 4.0
        db(hypot(real[k], imag[k]) * scale / SIZE)
    }
    val top = spectrum.indices.maxBy { spectrum[it] }
    return Analysis(samples, spectrum, db(sqrt(energy / SIZE)), db(peak.toDouble()),
        top * RATE.toFloat() / SIZE)
}
