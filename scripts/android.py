"""Compila un APK por ABI con el mismo cliente Rust; firma con la clave local de Android."""
import argparse
import os
from pathlib import Path
import platform
import shutil
import subprocess
import tomllib
import zipfile

from native_resources import verified

ROOT = Path(__file__).resolve().parents[1]
ANDROID = ROOT / "android"
GRADLE = "8.11.1"
YT = "2026.12.06"
ABIS = {"arm64-v8a": ("aarch64-linux-android", "aarch64-linux-android"),
        "armeabi-v7a": ("armv7-linux-androideabi", "armv7a-linux-androideabi"),
        "x86_64": ("x86_64-linux-android", "x86_64-linux-android")}


def gradle():
    home = Path(os.getenv("GRADLE_USER_HOME", Path.home() / ".gradle"))
    exe = "gradle.bat" if os.name == "nt" else "gradle"
    known = list(home.glob(f"wrapper/dists/gradle-{GRADLE}-bin/*/gradle-{GRADLE}/bin/{exe}"))
    if known:
        return known[0]
    dest = home / "yt-escritorio"
    binary = dest / f"gradle-{GRADLE}/bin/{exe}"
    if not binary.is_file():
        archive = dest / f"gradle-{GRADLE}.zip"
        verified(f"https://services.gradle.org/distributions/gradle-{GRADLE}-bin.zip", archive,
                 "f397b287023acdba1e9f6fc5ea72d22dd63669d59ed4a289a29b1a76eee151c6")
        with zipfile.ZipFile(archive) as z:
            z.extractall(dest)
        binary.chmod(0o755)
    return binary


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--abi", choices=ABIS, action="append", help="Por defecto arma las dos variantes ARM.")
    parser.add_argument("--release", action="store_true", help="Firma de distribución; requiere YT_KEYSTORE y YT_KEY_PASSWORD.")
    args = parser.parse_args()
    if args.release and (not Path(os.environ.get("YT_KEYSTORE") or ".").is_file() or not os.getenv("YT_KEY_PASSWORD")):
        parser.error("La firma de distribución necesita YT_KEYSTORE y YT_KEY_PASSWORD.")
    abis = args.abi or ["arm64-v8a", "armeabi-v7a"]
    sdk = Path(os.environ.get("ANDROID_HOME", Path.home() / ".local/share/android-sdk"))
    ndk = Path(os.environ.get("ANDROID_NDK_HOME", sdk / "ndk/28.2.13676358"))
    host = {"Linux": "linux-x86_64", "Darwin": "darwin-x86_64", "Windows": "windows-x86_64"}[platform.system()]
    llvm = ndk / "toolchains/llvm/prebuilt" / host / "bin"
    if not llvm.is_dir():
        parser.error("Instalá el NDK r28c y definí ANDROID_HOME o ANDROID_NDK_HOME.")
    env = dict(os.environ, ANDROID_HOME=str(sdk), ANDROID_NDK_HOME=str(ndk))
    path = Path.home() / ".cargo/bin"
    env["PATH"] = str(path) + os.pathsep + env["PATH"]
    for abi in abis:
        target, clang = ABIS[abi]
        key = target.replace("-", "_")
        cc = str(llvm / (f"{clang}26-clang" + (".cmd" if os.name == "nt" else "")))
        env["CC_" + key] = cc
        env["AR_" + key] = str(llvm / ("llvm-ar.exe" if os.name == "nt" else "llvm-ar"))
        env[f"CARGO_TARGET_{key.upper()}_LINKER"] = cc
        env[f"CARGO_TARGET_{key.upper()}_RUSTFLAGS"] = "-C link-arg=-Wl,-z,max-page-size=16384"
        subprocess.run(["rustup", "target", "add", target], check=True, env=env, cwd=ROOT)
        subprocess.run(["cargo", "build", "--lib", "--release", "--locked", "--target", target], env=env, cwd=ROOT, check=True)
        dest = ANDROID / "app/src/main/jniLibs" / abi
        dest.mkdir(parents=True, exist_ok=True)
        shutil.copy2(Path(env.get("CARGO_TARGET_DIR", ROOT / "target")) / target / "release/libyt_mobile.so", dest)
    verified(f"https://github.com/yt-dlp/yt-dlp/releases/download/{YT}/yt-dlp",
             ANDROID / "app/src/main/assets/yt-dlp", "72dc239eb5d7706361f166198753981d5353ef2d44672d0a5034a57ce595b26d")
    version = tomllib.loads((ROOT / "Cargo.toml").read_text(encoding="utf-8"))["package"]["version"]
    major, minor, patch = map(int, version.split("."))
    if not (0 <= minor < 1000 and 0 <= patch < 1000):
        parser.error("La versión excede el rango de versionCode.")
    version_code = major * 1000000 + minor * 1000 + patch
    variant = "release" if args.release else "debug"
    subprocess.run([gradle(), "--no-daemon", "--console=plain", f"-Pabis={','.join(abis)}",
                    f"-PappVersion={version}", f"-PappCode={version_code}", f":app:assemble{variant.title()}"],
                   env=env, cwd=ANDROID, check=True)
    dest = ROOT / "dist/android"
    dest.mkdir(parents=True, exist_ok=True)
    for abi in abis:
        apk = dest / f"YT-Escritorio-{abi}.apk"
        shutil.copy2(ANDROID / f"app/build/outputs/apk/{variant}/app-{abi}-{variant}.apk", apk)
        print(apk)


if __name__ == "__main__":
    main()
