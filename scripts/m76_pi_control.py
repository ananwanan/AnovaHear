"""Optional Linux USB gadget controller for one locally started M7.5 process."""

import argparse
import os
from pathlib import Path
import re
import select
import subprocess
import time


def respond(frame, process):
    """No shell, arbitrary PID, audio, arm, parameter or restart commands."""
    if not re.fullmatch(rb"AH1[SM][0-9a-f]{8}\n", frame):
        return None
    if process.poll() is not None:
        state = b"X"
    elif frame[3:4] == b"M":
        process.terminate()  # SIGTERM is the M7.5 stop request.
        state = b"T"
    else:
        state = b"R"  # Process exists, possibly still at the local ARM prompt.
    return b"AH1" + state + frame[4:]


def serve(port, process):
    # Read at most one short chunk per pass. Ignore stale partial frames
    # after a disconnect. No communication with the audio thread.
    partial = b""
    last = time.monotonic()
    while process.poll() is None:
        if not select.select([port], [], [], 0.1)[0]:
            continue
        try:
            chunk = os.read(port, 64)
            if not chunk:
                break
            now = time.monotonic()
            if now - last > 0.3:
                partial = b""
            last = now
            lines = (partial + chunk).split(b"\n")
            partial = lines.pop()
            if len(partial) > 12:
                partial = b""
            for line in lines:
                reply = respond(line + b"\n", process)
                if reply is not None and os.write(port, reply) != len(reply):
                    return
        except BlockingIOError:
            continue


def main():
    import tty

    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("executable", type=Path)
    parser.add_argument("bench_args", nargs=argparse.REMAINDER)
    args = parser.parse_args()
    executable = args.executable.resolve(strict=True)
    if executable.name != "anovahear-pi" or args.bench_args[:1] != ["--isolated-load"]:
        parser.error("Provide the M7.5 executable and its isolated bench arguments")
    # Inherit the interactive terminal. The USB accessory cannot supply stdin.
    with subprocess.Popen([executable, *args.bench_args]) as process:
        try:
            while process.poll() is None:
                try:
                    port = os.open("/dev/ttyGS0", os.O_RDWR | os.O_NOCTTY | os.O_NONBLOCK)
                    try:
                        tty.setraw(port)
                        serve(port, process)
                    finally:
                        os.close(port)
                except OSError:
                    # Loss of the optional link must not restart the local CLI.
                    pass
                time.sleep(0.2)
        finally:
            if process.poll() is None:
                process.terminate()
        return process.wait()


if __name__ == "__main__":
    raise SystemExit(main())
