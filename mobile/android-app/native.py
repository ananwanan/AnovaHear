"""Build both Android ABIs through the M7 C++17 / Rust toolchain."""

from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "android"))
from build import build_native


if __name__ == "__main__":
    sdk, out = map(Path, sys.argv[1:])
    for abi in ("arm64-v8a", "x86_64"):
        folder = out / "jni" / abi
        folder.mkdir(parents=True, exist_ok=True)
        build_native(sdk, out, abi, folder / "libanovahear_dsp.so", mobile=True)
        # Remove the former output so incremental builds package only the new name.
        (folder / "libbench.so").unlink(missing_ok=True)
