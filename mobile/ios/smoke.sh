#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/../.."
# Use a disposable simulator only. Do not change existing devices' privacy
# settings, prompt for permission or open any audio path.
python3 - <<'PY'
import json
import subprocess
import time


def sim(*args, timeout=120):
    command = args[0]
    print(f"Starting simctl {command}", flush=True)
    start = time.monotonic()
    try:
        output = subprocess.check_output(["xcrun", "simctl", *args], timeout=timeout,
                                         text=True, stderr=subprocess.PIPE)
    except subprocess.TimeoutExpired:
        raise SystemExit(f"simctl {command} exceeded {timeout} s") from None
    except subprocess.CalledProcessError as error:
        raise SystemExit(f"simctl {command} returned {error.returncode}") from None
    print(f"Completed simctl {command} in {time.monotonic() - start:.1f} s", flush=True)
    return output.strip()


devices = json.loads(sim("list", "devices", "available", "-j"))["devices"]
choices = [(runtime, device["deviceTypeIdentifier"]) for runtime, entries in devices.items()
           if ".iOS-" in runtime and int(runtime.split(".iOS-")[1].split("-")[0]) >= 17
           for device in entries if "iPhone" in device["deviceTypeIdentifier"]]
if not choices:
    raise SystemExit("Install an iOS 17+ simulator runtime and iPhone device type")
runtime, phone = sorted(choices)[-1]
device = sim("create", "AnovaHear M7 smoke", phone, runtime)
app = "org.anovahear.bench"
try:
    # A cold hosted simulator can spend several minutes on the first
    # installation even after bootstatus reports readiness.
    sim("bootstatus", device, "-b", timeout=600)
    sim("install", device, "build/m7-ios/iphonesimulator/Release-iphonesimulator/AnovaHear.app",
        timeout=600)
    sim("privacy", device, "revoke", "microphone", app)
    output = sim("launch", "--console", device, app, "--smoke")
    if "M7 iOS denied and companion smoke passed" not in output:
        raise SystemExit("Simulator did not confirm denied permission and companion checks")
    print(runtime, "permission denial and companion checks passed")
finally:
    sim("delete", device)
PY
