"""Prepara libmpv y su biblioteca de importación para el toolchain MSVC."""
import os
from pathlib import Path
import platform
import re
import shutil
import subprocess
import tempfile

from native_resources import verified

RELEASE = "20261208"
KIT = {
    "amd64": ("x86_64", "x64", "d538b2fa4cb23cccbc8cacba2971c6d44ce3b04087503a72ea9eaf3a8fec256d"),
    "arm64": ("aarch64", "arm64", "c7213f263ed9348d43286b8bd4dbb79e9fa85b2832351030f5313f61ca6d6e11"),
    "x86": ("i686", "x86", "db4f842367d8d791e4cde1571bb86ed1e82c1a1232a7f601dc14f66e2c046fbc"),
}


def msvc_tools(machine):
    linker = shutil.which("lib.exe")
    if linker and Path(linker).with_name("dumpbin.exe").is_file():
        return Path(linker).parent
    programs = os.environ.get("ProgramFiles(x86)") or os.environ["ProgramFiles"]
    finder = Path(programs) / "Microsoft Visual Studio/Installer/vswhere.exe"
    if finder.is_file():
        found = subprocess.check_output(
            [finder, "-latest", "-utf8", "-products", "*", "-find",
             rf"VC\Tools\MSVC\**\bin\Host*\{machine}\lib.exe"],
            encoding="utf-8", errors="replace",
        ).splitlines()
        if found:
            return Path(found[0]).parent
    raise RuntimeError("Instalá Visual Studio Build Tools con las herramientas C++ para " + machine)


def prepare():
    if os.name != "nt":
        raise RuntimeError("Este recurso se prepara en Windows con MSVC")
    arch, machine, digest = KIT[platform.machine().lower()]
    filename = f"mpv-dev-{arch}-{RELEASE}-git-afd386480c.7z"
    cache = Path(os.environ["LOCALAPPDATA"]) / "yt-escritorio-build" / f"mpv-{RELEASE}-{arch}"
    archive = cache / filename
    verified(f"https://github.com/shinchiro/mpv-winbuild-cmake/releases/download/{RELEASE}/{filename}",
             archive, digest)
    if (cache / "mpv.lib").is_file() and (cache / "libmpv-2.dll").is_file():
        return cache
    tools = msvc_tools(machine)
    with tempfile.TemporaryDirectory(dir=cache) as temp:
        work = Path(temp)
        subprocess.run(["cmake", "-E", "tar", "xf", archive, "libmpv-2.dll"], cwd=work, check=True)
        exports = subprocess.check_output([tools / "dumpbin.exe", "/nologo", "/exports", "libmpv-2.dll"],
                                          cwd=work, encoding="ascii", errors="replace")
        names = re.findall(r"^\s*\d+\s+[\da-fA-F]+\s+[\da-fA-F]+\s+(mpv_\w+)\s*$", exports, re.M)
        if "mpv_render_context_create" not in names:
            raise RuntimeError("No se encontraron las funciones de libmpv en la DLL")
        (work / "mpv.def").write_text("LIBRARY libmpv-2.dll\nEXPORTS\n" + "\n".join(names), encoding="ascii")
        subprocess.run([tools / "lib.exe", "/nologo", f"/machine:{machine}", "/def:mpv.def", "/out:mpv.lib"],
                       cwd=work, check=True, stdout=subprocess.DEVNULL)
        for name in ("libmpv-2.dll", "mpv.lib"):
            os.replace(work / name, cache / name)
    return cache


if __name__ == "__main__":
    print(prepare())
