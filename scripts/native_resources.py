"""Prepara los recursos nativos para la arquitectura en la que se ejecuta."""
import hashlib
import os
from pathlib import Path
import shutil
import subprocess
import tarfile
import tempfile
import urllib.request

BIN = Path(__file__).resolve().parents[1] / "resources/bin"
VOICE_TAG = "v1.9.6"
PROVIDER_TAG = "2.0.2"
PROVIDER_DIR = f"bgutil-ytdlp-pot-provider-{PROVIDER_TAG}"
PROVIDER = "https://github.com/Brainicism/bgutil-ytdlp-pot-provider"


def verified(url, output, digest):
    if output.is_file() and hashlib.file_digest(output.open("rb"), "sha256").hexdigest() == digest:
        return
    output.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.NamedTemporaryFile(dir=output.parent, delete=False) as tmp:
        staged = Path(tmp.name)
    try:
        with urllib.request.urlopen(url, timeout=120) as response, staged.open("wb") as dest:
            shutil.copyfileobj(response, dest)
        with staged.open("rb") as src:
            if hashlib.file_digest(src, "sha256").hexdigest() != digest:
                raise ValueError(f"SHA-256 incorrecto: {url}")
        os.replace(staged, output)
    finally:
        staged.unlink(missing_ok=True)


def source(work, url, digest):
    archive = work / "source.tar.gz"
    verified(url, archive, digest)
    with tarfile.open(archive) as tar:
        tar.extractall(work, filter="data")


def voice():
    exe = "whisper-cli.exe" if os.name == "nt" else "whisper-cli"
    if (BIN / exe).is_file():
        return
    with tempfile.TemporaryDirectory() as temp:
        work = Path(temp)
        source(work, f"https://codeload.github.com/ggml-org/whisper.cpp/tar.gz/refs/tags/{VOICE_TAG}",
               "7ab15dc88022d2425ad94dcffd8abbf1b6d7018089b4e48d6b40780738e0b445")
        root = work / f"whisper.cpp-{VOICE_TAG[1:]}"
        build = work / "build"
        subprocess.run(["cmake", "-S", root, "-B", build, "-DCMAKE_BUILD_TYPE=Release",
                        "-DBUILD_SHARED_LIBS=OFF", "-DGGML_NATIVE=OFF", "-DGGML_METAL=OFF",
                        "-DWHISPER_BUILD_TESTS=OFF", "-DWHISPER_BUILD_SERVER=OFF"], check=True)
        subprocess.run(["cmake", "--build", build, "--config", "Release", "--target", "whisper-cli",
                        "--parallel", str(min(4, os.cpu_count() or 1))], check=True)
        shutil.copy2(next((build / "bin").rglob(exe)), BIN / exe)


def provider():
    filename = "bgutil-ytdlp-pot-provider.zip"
    verified(f"{PROVIDER}/releases/download/{PROVIDER_TAG}/{filename}", BIN / "plugins" / filename,
             "a26b980bf6d8e8400d8f21445daa4d8381bf6183d20f0be309391f86b31e27ef")
    dest = BIN / "bgutil" / PROVIDER_DIR / "server"
    if (dest / "build/generate_once.js").is_file() and (dest / "node_modules/bgutils-js").is_dir():
        return
    with tempfile.TemporaryDirectory() as temp:
        work = Path(temp)
        source(work, f"https://codeload.github.com/Brainicism/bgutil-ytdlp-pot-provider/tar.gz/refs/tags/{PROVIDER_TAG}",
               "1f2ae9ec39405b8e80397dfc2551f58deed09d8dff4b2b8fbc314df8e091c0a1")
        server = work / PROVIDER_DIR / "server"
        npm = shutil.which("npm") or "npm"
        subprocess.run([npm, "ci", "--no-audit", "--no-fund"], cwd=server, check=True)
        subprocess.run([npm, "exec", "--", "tsc"], cwd=server, check=True)
        subprocess.run([npm, "prune", "--omit=dev", "--ignore-scripts", "--no-audit", "--no-fund"],
                       cwd=server, check=True)
        for name in ["build", "node_modules"]:
            shutil.copytree(server / name, dest / name, symlinks=True, dirs_exist_ok=True)
        shutil.copy2(server / "package.json", dest)
        shutil.copy2(work / PROVIDER_DIR / "LICENSE", dest.parent)


if __name__ == "__main__":
    BIN.mkdir(parents=True, exist_ok=True)
    provider()
    voice()
