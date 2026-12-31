package org.anovahear.bench;

// Shared by the M7 experiment and the M7.6 app. Each APK owns its process.
public final class BenchAudio {
    private BenchAudio() {}

    static { System.loadLibrary("anovahear_dsp"); }

    // All JNI calls are serialized by the main looper. No Activity or Java
    // reference is retained on the native side.
    public static native boolean start(int input, int output, boolean wireless,
                                        boolean permission, boolean isolated);
    public static native boolean poll();
    public static native String stop(int reason);
}
