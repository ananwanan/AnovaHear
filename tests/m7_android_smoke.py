"""Check the installed app on CI's disposable Android 35 emulator with audio off."""

import os
import re
import subprocess
import time
import xml.etree.ElementTree as ET


def adb(*args, timeout=30):
    return subprocess.check_output(["adb", "-s", "emulator-5554", *args],
                                   text=True, timeout=timeout).strip()


def find(label):
    # Keep the dump on the disposable emulator. Never log the UI hierarchy.
    for _ in range(6):
        path = "/data/local/tmp/m7-ui.xml"
        if "dumped to" not in adb("shell", "uiautomator", "dump", path):
            time.sleep(0.5)
            continue
        xml = adb("exec-out", "cat", path)
        start = xml.find("<hierarchy")
        end = xml.find("</hierarchy>")
        if 0 <= start < end:
            for element in ET.fromstring(xml[start:end + len("</hierarchy>")]).iter("node"):
                if (element.get("text", "").casefold() == label.casefold()
                        or element.get("resource-id", "").endswith("/" + label)):
                    return element.get("bounds")
        time.sleep(0.5)
    raise SystemExit(f"Expected emulator control or state missing ({label})")


def tap(label):
    x0, y0, x1, y1 = map(int, re.findall(r"\d+", find(label)))
    adb("shell", "input", "tap", str((x0 + x1) // 2), str((y0 + y1) // 2))


def main():
    if os.environ.get("GITHUB_ACTIONS") != "true":
        raise SystemExit("Use the isolated emulator job in the CI workflow")
    adb("wait-for-device", timeout=15)
    if adb("emu", "avd", "name").splitlines()[:1] != ["m7"]:
        raise SystemExit("Unexpected emulator")
    for _ in range(150):
        if adb("shell", "getprop", "sys.boot_completed") == "1":
            break
        time.sleep(2)
    else:
        raise SystemExit("Emulator failed to boot")
    adb("shell", "input", "keyevent", "82")
    adb("install", "build/m7-android-x86_64/AnovaHear.apk", timeout=90)
    adb("shell", "am", "start", "-W", "-n", "org.anovahear.bench/.Bench")
    find("Muted")
    tap("Request microphone")
    tap("permission_deny_button")
    find("Microphone denied. Muted.")
    adb("shell", "input", "keyevent", "KEYCODE_S")
    find("Remote status: muted")
    tap("Next demo caption")
    find("Sample 1")
    tap("Next demo caption")
    find("Sample 2")
    adb("shell", "input", "keyevent", "KEYCODE_M")
    find("Remote mute: muted")
    print("Android permission denial and companion checks passed")


if __name__ == "__main__":
    main()
