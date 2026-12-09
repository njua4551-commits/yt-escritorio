"""Empaqueta el sidecar oficial del sistema actual, verificado contra el release."""
import hashlib
import json
import os
import platform
from pathlib import Path
import shutil
import tempfile
import urllib.request

ROOT = Path(__file__).resolve().parents[1] / "resources" / "bin"
system = platform.system()
arch = platform.machine().lower()
asset = {
    "Darwin": "yt-dlp_macos",
    "Windows": "yt-dlp_arm64.exe" if arch == "arm64" else "yt-dlp.exe",
    "Linux": "yt-dlp_linux_aarch64.zip" if arch in ("aarch64", "arm64") else "yt-dlp_linux.zip",
}[system]
ROOT.mkdir(parents=True, exist_ok=True)
release = json.load(urllib.request.urlopen("https://api.github.com/repos/yt-dlp/yt-dlp/releases/latest", timeout=25))
base = f"https://github.com/yt-dlp/yt-dlp/releases/download/{release['tag_name']}/"
checks = urllib.request.urlopen(base + "SHA2-256SUMS", timeout=30).read().decode()
expected = next(line.split()[0] for line in checks.splitlines() if line.split()[-1].lstrip("*") == asset)
dest = ROOT / {"Linux": "yt-dlp.zip", "Windows": "yt-dlp.exe", "Darwin": "yt-dlp"}[system]
if not dest.exists() or hashlib.sha256(dest.read_bytes()).hexdigest() != expected:
    with tempfile.NamedTemporaryFile(dir=ROOT, delete=False) as tmp:
        path = Path(tmp.name)
        try:
            with urllib.request.urlopen(base + asset, timeout=90) as src:
                shutil.copyfileobj(src, tmp)
            tmp.flush()
            if hashlib.sha256(path.read_bytes()).hexdigest() != expected:
                raise ValueError("La suma SHA-256 no coincide")
        except BaseException:
            tmp.close()
            path.unlink(missing_ok=True)
            raise
    path.chmod(0o644 if system == "Linux" else 0o755)
    os.replace(path, dest)
print(f"{asset} {release['tag_name']} -> {dest}")
