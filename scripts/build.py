"""Construye y empaqueta en el SO de destino; --install registra el menú en Linux."""
import argparse
import os
from pathlib import Path
import platform
import plistlib
import shutil
import subprocess
import sys
import tomllib

ROOT = Path(__file__).resolve().parents[1]
DIST = ROOT / "dist"


def copy_bin(root):
    source = ROOT / "resources/bin"
    root.mkdir(parents=True, exist_ok=True)
    for file in source.iterdir():
        if file.is_file() and not (platform.system() == "Linux" and file.name == "yt-dlp"):
            shutil.copy2(file, root)
    shutil.copytree(source / "plugins", root / "plugins", dirs_exist_ok=True)
    name = "bgutil/bgutil-ytdlp-pot-provider-2.0.2"
    for part in ["server/build", "server/node_modules"]:
        shutil.copytree(source / name / part, root / name / part, dirs_exist_ok=True,
                        ignore=shutil.ignore_patterns(".bin", ".cache"))
    shutil.copy2(source / name / "server/package.json", root / name / "server")
    if (source / name / "LICENSE").exists():
        shutil.copy2(source / name / "LICENSE", root / name)


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--install", action="store_true")
    p.add_argument("--archive", action="store_true", help="Genera el ZIP de actualización de este sistema.")
    args = p.parse_args()
    system = platform.system()
    if args.install and system != "Linux":
        p.error("--install es para el menú de aplicaciones de Linux")
    for script in ["resources.py", "native_resources.py"]:
        subprocess.run([sys.executable, ROOT / "scripts" / script], check=True)
    cargo = shutil.which("cargo") or str(Path.home() / ".cargo" / "bin" / ("cargo.exe" if os.name == "nt" else "cargo"))
    env = os.environ.copy()
    if system == "Windows" and not env.get("MPV_DLL_DIR"):
        from windows_mpv import prepare
        env["MPV_DLL_DIR"] = str(prepare())
        flags = env.get("CARGO_ENCODED_RUSTFLAGS")
        parts = flags.split("\x1f") if flags else env.get("RUSTFLAGS", "").split()
        env["CARGO_ENCODED_RUSTFLAGS"] = "\x1f".join([*parts, "-Lnative=" + env["MPV_DLL_DIR"]])
    if system == "Darwin":
        mpv_prefix = subprocess.check_output(["brew", "--prefix", "mpv"], text=True).strip()
        env["RUSTFLAGS"] = env.get("RUSTFLAGS", "") + f" -L native={mpv_prefix}/lib"
    subprocess.run([cargo, "build", "--locked", "--release"], cwd=ROOT, env=env, check=True)
    name = "yt-escritorio.exe" if system == "Windows" else "yt-escritorio"
    build_dir = Path(env.get("CARGO_TARGET_DIR", ROOT / "target")) / "release"
    if system == "Darwin":
        pkg = DIST / "YT Escritorio.app"
        binaries = pkg / "Contents/MacOS"
        resources = pkg / "Contents/Resources"
        binaries.mkdir(parents=True, exist_ok=True)
        version = tomllib.loads((ROOT / "Cargo.toml").read_text(encoding="utf-8"))["package"]["version"]
        with (pkg / "Contents/Info.plist").open("wb") as f:
            plistlib.dump(dict(CFBundleIdentifier="org.escritorio.yt-escritorio", CFBundleName="YT Escritorio",
                               CFBundleExecutable=name, CFBundlePackageType="APPL", CFBundleVersion="1",
                               CFBundleShortVersionString=version, NSHighResolutionCapable=True,
                               NSMicrophoneUsageDescription="Dictar una búsqueda de videos."), f)
    else:
        pkg = DIST / "yt-escritorio"
        binaries = pkg
        resources = pkg / "resources"
    copy_bin(resources / "bin")
    if system == "Windows":
        dlls = Path(env["MPV_DLL_DIR"])
        if not any(dlls.glob("*mpv*.dll")):
            raise SystemExit("MPV_DLL_DIR no contiene la DLL de libmpv")
        for dll in dlls.glob("*.dll"):
            shutil.copy2(dll, binaries)
    if system != "Linux":
        for tool in ["ffmpeg", "ffprobe"]:
            filename = tool + (".exe" if system == "Windows" else "")
            path = shutil.which(tool)
            if not path:
                raise SystemExit(f"No se encontró {tool} en PATH")
            shutil.copy2(path, resources / "bin" / filename)
    # Reemplazo atómico para actualizar aun con la versión anterior abierta en Linux.
    staged = binaries / (name + ".new")
    shutil.copy2(build_dir / name, staged)
    os.replace(staged, binaries / name)
    for readme in ["README.md", "README.en.md"]:
        shutil.copy2(ROOT / readme, resources)
    shutil.copy2(ROOT / "resources/app-icon.svg", resources)
    if system == "Darwin":
        subprocess.run(["codesign", "--force", "--deep", "--sign", "-", pkg], check=True)
    if args.archive:
        version = tomllib.loads((ROOT / "Cargo.toml").read_text(encoding="utf-8"))["package"]["version"]
        actual = subprocess.check_output([binaries / name, "--package-version"], text=True).strip()
        if actual != version:
            raise SystemExit(f"Se esperaba el ejecutable {version}, pero el paquete informa {actual!r}")
        os_name = {"Darwin": "macos", "Windows": "windows", "Linux": "linux"}[system]
        machine = platform.machine().lower()
        arch = {"amd64": "x86_64", "arm64": "aarch64"}.get(machine, machine)
        archive = DIST / f"YT-Escritorio-{os_name}-{arch}"
        print(shutil.make_archive(str(archive), "zip", pkg.parent, pkg.name))
    if args.install:
        desktop_dir = Path(os.environ.get("XDG_DATA_HOME", Path.home() / ".local/share")) / "applications"
        desktop_dir.mkdir(parents=True, exist_ok=True)
        desktop = desktop_dir / "yt-escritorio.desktop"
        exe = str(binaries / name).replace("%", "%%").replace('"', '\\"')
        desktop.write_text(f"[Desktop Entry]\nType=Application\nName=YT Escritorio\n"
                           f'Exec="{exe}" %u\nIcon={resources / "app-icon.svg"}\n'
                           "Terminal=false\nCategories=AudioVideo;Video;Player;\nStartupWMClass=yt-escritorio\n",
                           encoding="utf-8")
        print(desktop)
    print(pkg)


if __name__ == "__main__":
    main()
