"""Build native release packages, including dependency and embedded-font notices."""

import argparse
import hashlib
import json
from pathlib import Path
import platform
import plistlib
import shutil
import struct
import subprocess
import tarfile
import tempfile


ROOT = Path(__file__).resolve().parent.parent


def run(*args):
    subprocess.run([str(arg) for arg in args], cwd=ROOT, check=True)


def font_copyrights(path):
    data = path.read_bytes()
    tables = struct.unpack_from(">H", data, 4)[0]
    for index in range(tables):
        tag, _, offset, _ = struct.unpack_from(">4sIII", data, 12 + index * 16)
        if tag != b"name":
            continue
        _, count, strings = struct.unpack_from(">HHH", data, offset)
        notices = set()
        for record in range(count):
            system, _, _, name, length, start = struct.unpack_from(
                ">6H", data, offset + 6 + record * 12
            )
            if name == 0 and system in (0, 1, 3):
                encoding = "mac_roman" if system == 1 else "utf-16-be"
                notices.add(data[offset + strings + start:offset + strings + start + length].decode(encoding))
        if notices:
            return "\n".join(sorted(notices))
    if path.name == "emoji-icon-font.ttf":
        license_file = path.with_name("emoji-icon-font-mit-license.txt")
        notices = [line for line in license_file.read_text(encoding="utf-8").splitlines()
                   if line.startswith("Copyright")]
        if notices:
            return "Copyright from accompanying " + license_file.name + ":\n" + "\n".join(notices)
    raise ValueError(f"No font copyright metadata found: {path}")


def copy_notices(destination, metadata, licenses):
    for name in ("LICENSE", "README.md", "DOCUMENTATION.md"):
        shutil.copy2(ROOT / name, destination)
    shutil.copy2(licenses, destination / "THIRD_PARTY_LICENSES.html")
    for name in ("examples", "compatibility", "assets"):
        shutil.copytree(ROOT / name, destination / name)
    fonts = [p for p in metadata["packages"] if p["name"] == "epaint_default_fonts"]
    if not fonts:
        raise ValueError("Cannot locate the embedded fonts in Cargo metadata")
    for package in fonts:
        source = Path(package["manifest_path"]).parent / "fonts"
        target = destination / "font-notices" / package["version"]
        target.mkdir(parents=True)
        texts, binaries = list(source.glob("*.txt")), list(source.glob("*.ttf"))
        if not texts or not binaries:
            raise ValueError(f"Missing embedded-font notices: {source}")
        for text in texts:
            shutil.copy2(text, target)
        notices = [
            f"{font.name}\n{font_copyrights(font)}\n" for font in sorted(binaries)
        ]
        (target / "COPYRIGHTS.txt").write_text(
            "Unmodified fonts embedded by epaint_default_fonts.\n\n" + "\n".join(notices),
            encoding="utf-8",
        )


def package(args):
    metadata = json.loads(subprocess.check_output(
        ["cargo", "metadata", "--format-version", "1", "--locked"], cwd=ROOT
    ))
    version = next(p["version"] for p in metadata["packages"] if p["name"] == "ribber")
    target = Path(metadata["target_directory"])
    licenses = (args.licenses or target / "THIRD_PARTY_LICENSES.html").resolve()
    if not licenses.is_file() or licenses.stat().st_size == 0:
        raise ValueError(f"Generate dependency notices before packaging: {licenses}")
    if not args.skip_build:
        run("cargo", "build", "--release", "--locked", "--quiet")
    system = platform.system()
    machine = platform.machine().lower()
    arch = {"amd64": "x86_64", "arm64": "aarch64"}.get(machine, machine)
    binary = target / "release" / ("ribber.exe" if system == "Windows" else "ribber")
    if not binary.is_file():
        raise ValueError(f"Missing release executable: {binary}")
    dist = target / "dist"
    dist.mkdir(exist_ok=True)
    output = Path(tempfile.mkdtemp(prefix=f"ribber-{version}-", dir=dist))
    os_name = {"Darwin": "macos", "Linux": "linux", "Windows": "windows"}.get(system)
    if not os_name:
        raise ValueError(f"Unsupported packaging platform: {system}")
    name = f"ribber-{version}-{os_name}-{arch}"
    with tempfile.TemporaryDirectory(prefix="ribber-package-", dir=target) as temporary:
        work = Path(temporary)
        portable = work / name
        portable.mkdir()
        shutil.copy2(binary, portable)
        copy_notices(portable, metadata, licenses)
        if system == "Darwin":
            app = work / "Ribber.app"
            contents = app / "Contents"
            (contents / "MacOS").mkdir(parents=True)
            shutil.copy2(binary, contents / "MacOS" / "ribber")
            resources = contents / "Resources"
            shutil.copytree(portable, resources, ignore=shutil.ignore_patterns("ribber"))
            shutil.copy2(ROOT / "assets/ribber.icns", resources)
            with (contents / "Info.plist").open("wb") as file:
                plistlib.dump({
                    "CFBundleName": "Ribber", "CFBundleDisplayName": "Ribber",
                    "CFBundleIdentifier": "org.ribber.app",
                    "CFBundleExecutable": "ribber", "CFBundlePackageType": "APPL",
                    "CFBundleIconFile": "ribber.icns",
                    "CFBundleShortVersionString": version, "CFBundleVersion": version,
                    "NSHighResolutionCapable": True,
                }, file)
            run("codesign", "--force", "--sign", "-", app)
            run("codesign", "--verify", "--strict", app)
            image = work / "dmg"
            image.mkdir()
            shutil.move(app, image / "Ribber.app")
            (image / "Applications").symlink_to("/Applications", target_is_directory=True)
            run("hdiutil", "create", "-quiet", "-volname", "Ribber", "-srcfolder",
                image, "-format", "UDZO", output / f"{name}.dmg")
            shutil.make_archive(str(output / name), "zip", work, name)
        elif system == "Linux":
            with tarfile.open(output / f"{name}.tar.gz", "w:gz") as archive:
                archive.add(portable, arcname=name)
            deb_arch = {"x86_64": "amd64", "aarch64": "arm64"}.get(arch)
            if not deb_arch:
                raise ValueError(f"Unsupported Debian architecture: {arch}")
            deb = work / "deb"
            (deb / "DEBIAN").mkdir(parents=True)
            (deb / "usr/bin").mkdir(parents=True)
            shutil.copy2(binary, deb / "usr/bin/ribber")
            share = deb / "usr/share"
            (share / "applications").mkdir(parents=True)
            shutil.copy2(ROOT / "packaging/ribber.desktop", share / "applications")
            icons = share / "icons/hicolor"
            (icons / "512x512/apps").mkdir(parents=True)
            (icons / "scalable/apps").mkdir(parents=True)
            shutil.copy2(ROOT / "assets/ribber-512.png", icons / "512x512/apps/ribber.png")
            shutil.copy2(ROOT / "assets/ribber.svg", icons / "scalable/apps/ribber.svg")
            shutil.copytree(portable, share / "doc/ribber", ignore=shutil.ignore_patterns("ribber"))
            (deb / "DEBIAN/control").write_text(
                f"Package: ribber\nVersion: {version}\nArchitecture: {deb_arch}\n"
                "Maintainer: Ribber contributors <noreply@github.com>\n"
                "Section: sound\nPriority: optional\n"
                "Depends: libasound2 | libasound2t64, libudev1, libxkbcommon0, libx11-6, libwayland-client0, libegl1\n"
                "Recommends: xdg-desktop-portal\n"
                "Description: Native audiovisual JavaScript live coding\n",
                encoding="utf-8",
            )
            run("dpkg-deb", "--root-owner-group", "--build", deb,
                output / f"ribber_{version}_{deb_arch}.deb")
        elif system == "Windows":
            shutil.make_archive(str(output / name), "zip", work, name)
            uninstall = work / "uninstall-files.nsh"
            entries = list(portable.rglob("*"))
            lines = [
                f'Delete "$INSTDIR\\{p.relative_to(portable)}"'
                for p in entries if p.is_file()
            ]
            lines += [
                f'RMDir "$INSTDIR\\{p.relative_to(portable)}"'
                for p in sorted(entries, key=lambda p: len(p.parts), reverse=True)
                if p.is_dir()
            ]
            uninstall.write_text("\n".join(lines) + "\n", encoding="utf-8")
            nsis = shutil.which("makensis") or r"C:\Program Files (x86)\NSIS\makensis.exe"
            run(nsis, f"/DAPP_DIR={portable}", f"/DVERSION={version}",
                f"/DOUTPUT_FILE={output / (name + '-setup.exe')}",
                f"/DUNINSTALL_FILES={uninstall}",
                ROOT / "packaging/windows.nsi")
        else:
            raise ValueError(f"Unsupported packaging platform: {system}")
    checksums = []
    for artifact in sorted(output.iterdir()):
        digest = hashlib.sha256()
        with artifact.open("rb") as file:
            for chunk in iter(lambda: file.read(1024 * 1024), b""):
                digest.update(chunk)
        checksums.append(f"{digest.hexdigest()}  {artifact.name}")
    (output / "SHA256SUMS").write_text("\n".join(checksums) + "\n", encoding="ascii")
    print(f"Release packages: {output}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--licenses", type=Path)
    parser.add_argument("--skip-build", action="store_true")
    package(parser.parse_args())
