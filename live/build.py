#!/usr/bin/env python3
"""Makes Tail: one ISO that starts a PC into Orchard or Ubuntu, and remembers.

    sudo python3 live/build.py            everything, from scratch
    sudo python3 live/build.py --again    skip installing build tools

Canonical's Ubuntu desktop is the base for both. On top of it goes a layer they
share, with every update since and the protections, then a thin one each. Canonical's
own kernel and signed boot files start either one. None of that ever changes on the
disk: what a session saves goes to an encrypted area of its own, or nowhere.

Needs Ubuntu 24.04 or newer (or Debian 13), about 25 GB of disk, and an internet
connection. The result is dist/tail.iso.
"""
import argparse
import hashlib
import os
import shutil
import subprocess
import sys
import re
import tarfile
import time
import urllib.error
import urllib.request
from pathlib import Path

LIVE = Path(__file__).resolve().parent
ROOT = LIVE.parent
WORK = Path(os.environ.get("ORCHARD_WORK", "/var/tmp/orchard-build"))
OUT = ROOT / "dist"
LABEL = "TAIL"  # the boot menu and guard-disk look for this
# Pinned, so the same source always makes the same system.
UBUNTU = "https://releases.ubuntu.com/26.04/ubuntu-26.04.1-desktop-amd64.iso"
UBUNTU_SHA256 = "601e30fbf5d97759367c632e2c33630665039b7e2158fd068403da3ccf1bda1f"
WINE = "https://dl.winehq.org"
ADDONS = {
    "mono": ("wine-mono/10.4.1/wine-mono-10.4.1-x86.tar.xz", "a16606ef0724202e6a6848ece6e0cbba64d11e2f11aefe744af1d93c6d9f99bb"),
    "gecko64": ("wine-gecko/2.47.4/wine-gecko-2.47.4-x86_64.tar.xz", "fd88fc7e537d058d7a8abf0c1ebc90c574892a466de86706a26d254710a82814"),
    "gecko32": ("wine-gecko/2.47.4/wine-gecko-2.47.4-x86.tar.xz", "2cfc8d5c948602e21eff8a78613e1826f2d033df9672cace87fed56e8310afb6"),
}
# Where packages come from besides Ubuntu, and the key each one signs with.
SOURCES = {
    "winehq": (f"{WINE}/wine-builds/winehq.key", "d965d646defe94b3dfba6d5b4406900ac6c81065428bf9d9303ad7a72ee8d1b8", f"{WINE}/wine-builds/ubuntu", "resolute"),
    "mozilla": ("https://packages.mozilla.org/apt/repo-signing-key.gpg", "3ecc63922b7795eb23fdc449ff9396f9114cb3cf186d6f5b53ad4cc3ebfbb11f", "https://packages.mozilla.org/apt", "mozilla"),
}
TOOLS = """squashfs-tools xorriso cpio zstd grub-common python3-pil fontconfig
    build-essential pkg-config curl libwebkit2gtk-4.1-dev libgtk-3-dev librsvg2-dev libssl-dev""".split()


def run(*args, **options):
    print("+", " ".join(map(str, args))[:160], flush=True)
    return subprocess.run([str(a) for a in args], check=True, **options)


def fetch(url, part):
    """Carries on from where it stopped if the connection drops, or if an earlier
    run was cut short. Gives up after ten failures in a row."""
    failures = 0
    while True:
        have = part.stat().st_size if part.exists() else 0
        try:
            ask = urllib.request.Request(url, headers={"Range": f"bytes={have}-"} if have else {})
            with urllib.request.urlopen(ask, timeout=60) as r:
                left = r.headers.get("Content-Length")
                whole = have * (r.status == 206) + int(left) if left else None
                with part.open("ab" if r.status == 206 else "wb") as f:
                    while block := r.read(1 << 20):
                        f.write(block)
                        failures = 0
            if whole is None or part.stat().st_size == whole:
                return
            problem = "the connection closed early"
        except urllib.error.HTTPError as e:
            if e.code == 416:  # there was nothing left to fetch
                return
            problem = e
        except OSError as e:
            problem = e
        failures += 1
        if failures == 10:
            sys.exit(f"Couldn't download {url}: {problem}\nRun this again to carry on from here.")
        print(f"  {problem}; trying again in 15 seconds", flush=True)
        time.sleep(15)


def download(url, to, sha256=None):
    if not to.exists():
        print("  fetching", url.rsplit("/", 1)[1], flush=True)
        part = to.with_name(to.name + ".part")
        fetch(url, part)
        if sha256 and digest(part) != sha256:
            part.unlink()
            sys.exit(f"{to.name} arrived damaged. Run this again.")
        part.rename(to)
    return to


def digest(file):
    h = hashlib.sha256()
    with file.open("rb") as f:
        while block := f.read(1 << 22):
            h.update(block)
    return h.hexdigest()


def program():
    """Orchard itself, built for this system."""
    env = {**os.environ, "CARGO_TARGET_DIR": str(WORK / "target")}
    run("cargo", "build", "--release", "-p", "orchard", "--features", "tauri/custom-protocol", cwd=ROOT, env=env)
    return WORK / "target/release/orchard"


def ubuntu():
    """The parts of Canonical's ISO we use: boot files, kernel and base layer."""
    iso, to = download(UBUNTU, WORK / UBUNTU.rsplit("/", 1)[1], UBUNTU_SHA256), WORK / "ubuntu"
    if not (to / "done").exists():
        shutil.rmtree(to, ignore_errors=True)
        parts = ["/boot", "/EFI", "/.disk", "/casper/vmlinuz", "/casper/initrd", "/casper/minimal.squashfs"]
        run("xorriso", "-osirrox", "on", "-indev", iso, *(a for p in parts for a in ("-extract", p, f"{to}{p}")), stderr=subprocess.DEVNULL)
        run("chmod", "-R", "u+w", to)
        (to / "done").touch()
    return iso, to


class Layer:
    """A thin layer over Ubuntu's base, and over another layer if one is given.
    Inside `with`, it looks like a whole system; whatever changes there is what
    ends up in the layer."""

    def __init__(self, base, name, over=None):
        self.base, self.lower, self.over = base, WORK / "lower", over
        at = WORK / f"layer-{name}"
        shutil.rmtree(at, ignore_errors=True)
        self.changes, self.spare, self.root = at / "changes", at / "spare", at / "root"
        for d in (self.lower, self.changes, self.spare, self.root):
            d.mkdir(parents=True, exist_ok=True)
        self.mounts = []

    def mount(self, *args):
        run("mount", *args)
        self.mounts.append(args[-1])

    def __enter__(self):
        if not os.path.ismount(self.lower):
            self.mount("-o", "loop,ro", self.base, self.lower)
        lower = f"{WORK}/layer-{self.over}/changes:{self.lower}" if self.over else self.lower
        self.mount("-t", "overlay", "overlay", "-o", f"lowerdir={lower},upperdir={self.changes},workdir={self.spare}", self.root)
        for kind, at in (("proc", "proc"), ("sysfs", "sys"), ("devtmpfs", "dev"), ("devpts", "dev/pts"), ("tmpfs", "run"), ("tmpfs", "tmp")):
            self.mount("-t", kind, kind, self.root / at)
        # Name lookups go through a file in /run, which is empty in here.
        (self.root / "run/systemd/resolve").mkdir(parents=True)
        shutil.copy("/etc/resolv.conf", self.root / "run/systemd/resolve/stub-resolv.conf")
        # Keeps packages from starting services in here.
        policy = self.root / "usr/sbin/policy-rc.d"
        policy.write_text("#!/bin/sh\nexit 101\n")
        policy.chmod(0o755)
        # Behind a company proxy, downloads in here need its certificate too.
        if ca := os.environ.get("SSL_CERT_FILE"):
            shutil.copy(ca, self.root / "etc/build-ca.crt")
            (self.root / "etc/apt/apt.conf.d/99build-ca").write_text('Acquire::https::CAInfo "/etc/build-ca.crt";\n')
        return self

    def __exit__(self, *_):
        for f in ("usr/sbin/policy-rc.d", "etc/apt/apt.conf.d/99build-ca", "etc/build-ca.crt"):
            (self.root / f).unlink(missing_ok=True)
        for m in reversed(self.mounts):
            subprocess.run(["umount", "-l", str(m)])

    def run(self, *args):
        env = {k: v for k, v in os.environ.items() if k.lower() in ("https_proxy", "http_proxy", "no_proxy")}
        env["PATH"] = "/usr/sbin:/usr/bin:/sbin:/bin"
        run("chroot", self.root, *args, env=env)

    def script(self, name):
        shutil.copy(LIVE / name, self.root / "tmp" / name)
        self.run(f"/tmp/{name}")

    def pack(self, to):
        to.unlink(missing_ok=True)
        # Files that came and went leave a mark, and so do empty mounts. The kernel
        # starts from the stick's own copy, so nothing in /boot is ever read.
        leftovers = ["usr/sbin/policy-rc.d", "etc/apt/apt.conf.d/99build-ca", "etc/build-ca.crt", "tmp", "run", "proc", "sys", "dev", "boot"]
        run("mksquashfs", self.changes, to, "-comp", "zstd", "-Xcompression-level", os.environ.get("ORCHARD_LEVEL", "19"),
            "-b", "1M", "-noappend", "-quiet", "-no-progress", "-e", *leftovers)


def shared_layer(base, to):
    layer = Layer(base, "sandbox")
    with layer:
        run("cp", "-r", "--no-preserve=ownership", f"{LIVE}/shared/.", layer.root)
        layer.script("setup-shared.sh")
    layer.pack(to)


def orchard_layer(base, binary, to):
    layer = Layer(base, "orchard", over="sandbox")
    with layer:
        root = layer.root
        run("cp", "-r", "--no-preserve=ownership", f"{LIVE}/root/.", root)
        art.frames(root)
        art.splash(root)
        shutil.copy2(binary, root / "usr/bin/orchard")
        shutil.copy(LIVE / "packages.txt", root / "tmp")
        for kind, (path, sha256) in ADDONS.items():
            file = download(f"{WINE}/wine/{path}", WORK / Path(path).name, sha256)
            place = root / "opt/wine-stable/share/wine" / kind.rstrip("0123456789")
            place.mkdir(parents=True, exist_ok=True)
            with tarfile.open(file) as t:
                t.extractall(place, filter="tar")
        for name, (key, sha256, where, suite) in SOURCES.items():
            shutil.copy(download(key, WORK / f"{name}.asc", sha256), root / f"etc/apt/keyrings/{name}.asc")
            (root / f"etc/apt/sources.list.d/{name}.sources").write_text(
                f"Types: deb\nURIs: {where}\nSuites: {suite}\nComponents: main\nArchitectures: amd64\nSigned-By: /etc/apt/keyrings/{name}.asc\n")
        layer.script("setup-orchard.sh")
        art.lock(root / "usr/share/orchard/lock.png", next((root / "usr/share/fonts").rglob("Inter-Regular.*")))
    layer.pack(to)


def ubuntu_layer(base, to):
    layer = Layer(base, "ubuntu", over="sandbox")
    with layer:
        layer.script("setup-ubuntu.sh")
    layer.pack(to)


def boot_order(initrd):
    """Reads which scripts Ubuntu's boot image runs, and in what order. The image
    is a few plain archives, then a compressed one that holds the scripts."""
    data, at = initrd.read_bytes(), 0
    while data[at:at + 6] == b"070701":
        while True:
            size, name = int(data[at + 54:at + 62], 16), int(data[at + 94:at + 102], 16)
            last = data[at + 110:at + 110 + name - 1] == b"TRAILER!!!"
            at = (at + 110 + name + 3) & ~3
            at = (at + size + 3) & ~3
            if last:
                break
        while data[at:at + 1] == b"\0":
            at += 1
    to = WORK / "initrd"
    shutil.rmtree(to, ignore_errors=True)
    to.mkdir()
    plain = subprocess.run(["zstd", "-dcq"], input=data[at:], capture_output=True).stdout
    subprocess.run(["cpio", "-idm", "--quiet", "scripts/casper-*/ORDER"], input=plain, cwd=to, check=True)
    return {when: (to / f"scripts/casper-{when}/ORDER").read_text() for when in ("premount", "bottom")}


def boot_extra(folder, to):
    """Packs a folder so it can be loaded on top of Ubuntu's boot image."""
    names = "\n".join(sorted(str(p.relative_to(folder)) for p in folder.rglob("*")))
    with to.open("wb") as f:
        run("cpio", "-o", "-H", "newc", "--quiet", "-R", "0:0", input=names.encode(), cwd=folder, stdout=f)


def layers_id(iso):
    """Tells one version of the system from another. The menu and boot image don't
    count: changes saved on top still fit after those are redone."""
    h = hashlib.sha256()
    for f in sorted((iso / "casper").glob("minimal*.squashfs")):
        s = f.stat()
        with f.open("rb") as data:
            h.update(f"{f.name} {s.st_size} ".encode() + data.read(1 << 20))
            data.seek(-min(s.st_size, 1 << 20), 2)
            h.update(data.read())
    return h.hexdigest()


def unlock_kit(base, to, image):
    """What it takes to open a saved area before the system is there: Ubuntu's own
    programs from the updated layer, with every library they use, so it doesn't
    matter what else the boot image has."""
    to.mkdir(parents=True)
    layer = Layer.__new__(Layer)
    layer.base, layer.lower, layer.over, layer.mounts = base, WORK / "lower", None, []
    if not os.path.ismount(layer.lower):
        layer.mount("-o", "loop,ro", base, layer.lower)
    places = [WORK / "layer-sandbox/changes", layer.lower]
    find = lambda path: next(p / path.lstrip("/") for p in places if (p / path.lstrip("/")).exists())
    try:
        wanted, seen = ["/usr/sbin/cryptsetup", "/usr/sbin/e2fsck"], set()
        while wanted:
            name = wanted.pop()
            if name in seen:
                continue
            seen.add(name)
            file = find(name)
            shutil.copy(file, to / Path(name).name)
            for lib in re.findall(r"\(NEEDED\).*\[(.*)\]", subprocess.run(["readelf", "-d", str(file)], capture_output=True, text=True, check=True).stdout):
                wanted.append(f"/usr/lib/x86_64-linux-gnu/{lib}")
        shutil.copy(find("/usr/lib/x86_64-linux-gnu/ld-linux-x86-64.so.2"), to / "ld.so")
        modules = next((layer.lower / "usr/lib/modules").iterdir())
        needs = dict(line.split(":", 1) for line in (modules / "modules.dep").read_text().splitlines())
        crypt = next(k for k in needs if k.endswith("/dm-crypt.ko.zst"))
        names = []
        for module in [*reversed(needs[crypt].split()), crypt]:
            name = Path(module).name.removesuffix(".zst")
            run("zstd", "-dqf", modules / module, "-o", to / name)
            names.append(name)
        (to / "modules").write_text("\n".join(names) + "\n")
        (to.parent / "image").write_text(image + "\n")
    finally:
        for m in reversed(layer.mounts):
            subprocess.run(["umount", "-l", str(m)])


def boot_extras(initrd, to):
    sandbox, look = WORK / "extra-sandbox", WORK / "extra-orchard"
    for d in (sandbox, look):
        shutil.rmtree(d, ignore_errors=True)
    order = boot_order(initrd)
    call = "/scripts/casper-{}/{} \"$@\"\n[ -e /conf/param.conf ] && . /conf/param.conf\n"
    for path, src in (("usr/lib/sandbox/guard-disk", "shared/usr/lib/sandbox/guard-disk"),
                      ("etc/udev/rules.d/90-sandbox-disks.rules", "shared/etc/udev/rules.d/90-sandbox-disks.rules"),
                      ("scripts/casper-premount/00sandbox", "boot/initrd/before"), ("scripts/casper-bottom/98sandbox", "boot/initrd/after")):
        (sandbox / path).parent.mkdir(parents=True, exist_ok=True)
        shutil.copy(LIVE / src, sandbox / path)
    (sandbox / "scripts/casper-premount/ORDER").write_text(call.format("premount", "00sandbox") + order["premount"])
    # Goes in just ahead of the step that wraps up.
    final = "/scripts/casper-bottom/99casperboot"
    if final not in order["bottom"]:
        sys.exit("Ubuntu's boot scripts have changed. Check boot_extras().")
    # And without the one that starts using swap space on any disk it finds: that's
    # writing to it, and what's in memory could end up there.
    bottom = "".join(line for line in order["bottom"].splitlines(True) if "/13swap" not in line)
    (sandbox / "scripts/casper-bottom/ORDER").write_text(bottom.replace(final, call.format("bottom", "98sandbox") + final))
    unlock_kit(WORK / "ubuntu/casper/minimal.squashfs", sandbox / "usr/lib/tail/kit", layers_id(to.parent))
    art.splash(look)
    boot_extra(sandbox, to / "sandbox.img")
    boot_extra(look, to / "orchard.img")


def boot_menu(iso):
    grub = iso / "boot/grub"
    shutil.copy(LIVE / "boot/grub.cfg", grub)
    (grub / "loopback.cfg").unlink(missing_ok=True)
    art.menu(grub / "theme")
    shutil.copy(LIVE / "boot/theme.txt", grub / "theme")
    font = WORK / "Inter.ttf"
    if not font.exists():
        shutil.copy(next((WORK / "layer-orchard/changes/usr/share/fonts").rglob("Inter-Regular.*")), font)
    for name, size in (("inter", 18), ("inter-small", 14)):
        run("grub-mkfont", "-n", "Inter", "-s", size, "-r", "0x20-0x7e", "-o", grub / f"fonts/{name}.pf2", font)


def image(binary, parts):
    source, base = ubuntu()
    iso = WORK / "iso"
    bottom = base / "casper/minimal.squashfs"
    # Named so that Ubuntu's boot scripts stack them in the right order.
    layers = {"sandbox": lambda to: shared_layer(bottom, to), "sandbox.orchard": lambda to: orchard_layer(bottom, binary(), to), "sandbox.ubuntu": lambda to: ubuntu_layer(bottom, to)}
    for old in (iso / "casper").glob("minimal.*.squashfs"):
        if old.name[len("minimal."):-len(".squashfs")] not in layers:
            old.unlink()
    if parts:
        (iso / "casper").mkdir(parents=True, exist_ok=True)
        for name in parts:
            if name in layers:
                layers[name](iso / f"casper/minimal.{name}.squashfs")
    for d in ("boot", "EFI", ".disk"):
        shutil.rmtree(iso / d, ignore_errors=True)
        shutil.copytree(base / d, iso / d)
    for f in ("vmlinuz", "initrd", "minimal.squashfs"):
        (iso / "casper" / f).unlink(missing_ok=True)
        os.link(base / "casper" / f, iso / "casper" / f)
    boot_extras(base / "casper/initrd", iso / "boot")
    boot_menu(iso)

    # Canonical's own boot code and EFI partition, lifted from their ISO as it is.
    told = subprocess.run(["xorriso", "-indev", source, "-report_el_torito", "as_mkisofs"], capture_output=True, text=True, check=True).stdout
    boot = [w for line in told.splitlines() if not line.startswith(("-V", "--modification-date")) for w in line.replace("'", "").split()]
    OUT.mkdir(exist_ok=True)
    out = OUT / "tail.iso"
    out.unlink(missing_ok=True)
    run("xorriso", "-as", "mkisofs", "-quiet", "-r", "-J", "-joliet-long", "-iso-level", "3", "-V", LABEL, *boot, "-o", out, iso)
    sum256 = digest(out)
    (OUT / "tail.iso.sha256").write_text(f"{sum256}  tail.iso\n")
    print(f"\n{out}  {out.stat().st_size / 1e9:.2f} GB\nsha256 {sum256}")


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--again", action="store_true", help="skip installing build tools")
    parser.add_argument("--only", choices=["shared", "orchard", "ubuntu", "boot"], help="redo just this part of the last build")
    parser.add_argument("--program", type=Path, help="use this build of Orchard instead of compiling one")
    args = parser.parse_args()
    if os.geteuid():
        sys.exit("Run this as root: it sets up a whole system.")
    WORK.mkdir(parents=True, exist_ok=True)
    if not args.again and not args.only:
        run("apt-get", "update", "-qq")
        run("apt-get", "install", "-y", "-qq", *TOOLS)
    # Draws with Pillow, which a fresh system only has from here on.
    global art
    import art
    names = {"shared": "sandbox", "orchard": "sandbox.orchard", "ubuntu": "sandbox.ubuntu"}
    image(lambda: args.program or program(), [names.get(args.only, args.only)] if args.only else list(names.values()))


if __name__ == "__main__":
    main()
