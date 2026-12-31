"""Build and verify a locally signed M7 test APK using only the SDK, NDK and JDK."""

import argparse
import os
from pathlib import Path
import platform
import subprocess
import tempfile
import zipfile


def run(*arguments):
    subprocess.run(arguments, check=True)


def build_native(sdk, out, abi, lib, mobile=False):
    source = Path(__file__).resolve().parent
    root = source.parents[1]
    host = platform.system().lower() + "-x86_64"
    ndk = sdk / "ndk/28.2.13676358/toolchains/llvm/prebuilt" / host / "bin"
    target = {"arm64-v8a": "aarch64-linux-android", "x86_64": "x86_64-linux-android"}[abi]
    features = ["--features", "mobile-lab"] if mobile else []
    sources = [source.parent / "android-app/src/main/cpp/monitor.cpp"] if mobile else []
    run("cargo", "build", "--locked", "--release", "--target", target, "--manifest-path",
        root / "Cargo.toml", "-p", "anovahear-ffi", *features, "--target-dir", out / "cargo")
    run(ndk / "clang++", "--target=" + target + "34", "-std=c++17", "-O2",
        "-Wall", "-Wextra", "-Werror", "-fvisibility=hidden", "-shared", "-fPIC",
        "-static-libstdc++", "-Wl,--exclude-libs,ALL,--gc-sections,--no-undefined",
        "-Wl,-z,max-page-size=16384", "-s", "-I", root / "include",
        "-I", root / "src/m2", "-I", root / "src/m7", source / "bench.cpp", *sources,
        root / "src/m2/bridge.cpp", root / "src/m7/mobile.cpp",
        out / "cargo" / target / "release/libanovahear_ffi.a",
        "-laaudio", "-landroid", "-llog", "-ldl", "-o", lib)


def build(emulator):
    source = Path(__file__).resolve().parent
    root = source.parents[1]
    sdk = Path(os.environ["ANDROID_HOME"])
    tools = sdk / "build-tools/35.0.0"
    jar = sdk / "platforms/android-35/android.jar"
    abi = "x86_64" if emulator else "arm64-v8a"
    out = root / "build" / ("m7-android-x86_64" if emulator else "m7-android")
    out.mkdir(parents=True, exist_ok=True)
    signer = ("java", "-jar", tools / "lib/apksigner.jar")
    with tempfile.TemporaryDirectory(dir=out) as work:
        tmp = Path(work)
        classes = tmp / "classes"
        classes.mkdir()
        run("javac", "--release", "11", "-cp", jar, "-d", classes,
            source / "Bench.java", source / "Panel.java", source / "shared/BenchAudio.java")
        run("javac", "--release", "11", "-cp", os.pathsep.join(map(str, [classes, jar])),
            "-d", tmp, source / "PanelTest.java")
        run("java", "-cp", os.pathsep.join(map(str, [tmp, classes])),
            "org.anovahear.bench.PanelTest")
        run("java", "-cp", tools / "lib/d8.jar", "com.android.tools.r8.D8",
            "--lib", jar, "--min-api", "34", "--output", tmp, *classes.rglob("*.class"))

        lib = tmp / "libanovahear_dsp.so"
        build_native(sdk, out, abi, lib)

        base = tmp / "unsigned.apk"
        run(tools / "aapt2", "link", "--manifest", source / "AndroidManifest.xml",
            "-I", jar, "-o", base)
        with zipfile.ZipFile(base, "a", zipfile.ZIP_DEFLATED) as apk:
            apk.write(tmp / "classes.dex", "classes.dex")
            apk.write(lib, f"lib/{abi}/{lib.name}")
        aligned = tmp / "aligned.apk"
        run(tools / "zipalign", "4", base, aligned)
        # Local debug identity only. Never use a release key or distribute this APK.
        key = out / "debug.p12"
        if not key.exists():
            run("keytool", "-genkeypair", "-keyalg", "RSA", "-keysize", "2048",
                "-keystore", key, "-storepass", "android", "-alias", "debug",
                "-dname", "CN=Android Debug", "-validity", "365")
        signed = tmp / "signed.apk"
        run(*signer, "sign", "--ks", key, "--ks-pass", "pass:android", "--out", signed, aligned)
        run(*signer, "verify", "--verbose", signed)
        run(tools / "zipalign", "-c", "4", signed)
        signed.replace(out / "AnovaHear.apk")
    print(f"Verified {abi} APK: {out / 'AnovaHear.apk'}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--emulator", action="store_true", help="build for x86_64 instead of arm64")
    build(parser.parse_args().emulator)
