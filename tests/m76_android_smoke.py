"""Run only on an isolated, disposable, audio-disabled API 35 emulator."""

import os
from pathlib import Path
import re
import subprocess
import time
import xml.etree.ElementTree as ET

CI = os.environ.get("GITHUB_ACTIONS") == "true"
DEVICE = "emulator-5554" if CI else "emulator-5566"
APP = "org.anovahear.mobile"
OUT = Path("mobile/android-app/build/outputs/apk")


def adb(*args):
    return subprocess.check_output(["adb", "-s", DEVICE, *args],
                                   encoding="utf-8", timeout=120).strip()


def find(label):
    # Keep the dump on the disposable emulator. Never print the UI hierarchy.
    path = "/data/local/tmp/m76-ui.xml"
    for _ in range(5):
        if "dumped to" in adb("shell", "uiautomator", "dump", path):
            xml = adb("exec-out", "cat", path)
            start, end = xml.find("<hierarchy"), xml.find("</hierarchy>")
            if 0 <= start < end:
                for node in ET.fromstring(xml[start:end + len("</hierarchy>")]).iter("node"):
                    if (node.get("text") == label or
                            node.get("resource-id", "").endswith("/" + label)):
                        return node.get("bounds")
        time.sleep(0.4)
    raise SystemExit(f"Missing app control or state ({label})")


def tap(label):
    x0, y0, x1, y1 = map(int, re.findall(r"\d+", find(label)))
    adb("shell", "input", "tap", str((x0 + x1) // 2), str((y0 + y1) // 2))
    time.sleep(0.25)


def main():
    if adb("emu", "avd", "name").splitlines()[0] != ("m7" if CI else "m76"):
        raise SystemExit("Expected the disposable M7 or M7.6 emulator")
    if adb("shell", "getprop", "ro.build.version.sdk") != "35":
        raise SystemExit("Expected API 35")
    adb("install", "-r", OUT / "debug/AnovaHear-debug.apk")
    adb("install", "-r", OUT / "androidTest/debug/AnovaHear-debug-androidTest.apk")
    # Reset only the package on this test emulator, including prior grants.
    adb("shell", "pm", "clear", APP)
    result = adb("shell", "am", "instrument", "-w",
                 APP + ".test/androidx.test.runner.AndroidJUnitRunner")
    if "OK (" not in result or "FAILURES" in result:
        raise SystemExit("Device tests failed. Run the instrumentation command locally.")
    adb("shell", "am", "start", "-W", "-n", APP + "/.MainActivity")
    find("已静音")
    tap("允许麦克风访问")
    tap("permission_deny_button")
    find("麦克风未授权，仍可使用离线实验")
    tap("实验")
    tap("压缩")
    find("32 帧  ·  0.667 ms")
    tap("设备")
    find("USB 与蓝牙")
    tap("字幕")
    tap("演示字幕")
    find("演示 · 下午三点在图书馆见。")
    adb("shell", "input", "keyevent", "KEYCODE_M")
    find("外部静音指令已执行")
    find("暂无字幕")
    tap("设置")
    tap("深色")
    adb("shell", "input", "keyevent", "KEYCODE_S")
    find("当前状态 · 已静音")
    print("M7.6 device tests, denial, offline lab, inventory, captions, theme and keys passed")


if __name__ == "__main__":
    main()
