"""Prepare the pinned, optional local Mandarin recognizer for APK packaging."""

from hashlib import sha256
from pathlib import Path
from shutil import copyfile
import sys
from tempfile import TemporaryDirectory
from urllib.request import urlretrieve


MODEL = "vosk-model-small-cn-0.22.zip"
DIGEST = "3af8b0e7e0f835ae9d414ce5df580237a3cfb08d586c9fbbb0f7ff29ad5b14ba"


def prepare(assets):
    cache = Path(__file__).resolve().parents[2] / "build" / MODEL
    cache.parent.mkdir(exist_ok=True)
    if not cache.is_file():
        with TemporaryDirectory(dir=cache.parent) as tmp:
            archive = Path(tmp) / MODEL
            urlretrieve("https://alphacephei.com/vosk/models/" + MODEL, archive)
            if sha256(archive.read_bytes()).hexdigest() != DIGEST:
                raise ValueError("Unexpected model download")
            archive.replace(cache)
    if sha256(cache.read_bytes()).hexdigest() != DIGEST:
        raise ValueError("Unexpected local model. Check build/" + MODEL)
    assets.mkdir(parents=True, exist_ok=True)
    copyfile(cache, assets / MODEL)


if __name__ == "__main__":
    prepare(Path(sys.argv[1]))
