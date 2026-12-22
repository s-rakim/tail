#!/usr/bin/env python3
"""Starts the ISO in a virtual PC and takes pictures, to check a build without a
USB stick. The PC gets an internal drive of its own, to prove it isn't touched.

    python3 live/try.py orchard            pick from the menu, then watch it start
    python3 live/try.py ubuntu --bios      the same on an older PC
"""
import argparse
import json
import os
import shutil
import socket
import signal
import sys
import subprocess
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
# Ubuntu 26.04 freezes in QEMU 8 when there's no KVM. Use 10 or newer for that.
QEMU = os.environ.get("QEMU", "qemu-system-x86_64")


class Screen:
    """Talks to the running virtual PC."""

    def __init__(self, path):
        for _ in range(100):
            try:
                self.line = socket.socket(socket.AF_UNIX)
                self.line.connect(str(path))
                break
            except OSError:
                time.sleep(0.2)
        self.file = self.line.makefile("rw")
        self.file.readline()
        self.ask("qmp_capabilities")

    def ask(self, what, **args):
        self.file.write(json.dumps({"execute": what, "arguments": args}) + "\n")
        self.file.flush()
        while True:
            said = json.loads(self.file.readline())
            if "return" in said or "error" in said:
                return said

    def press(self, *keys):
        self.ask("send-key", keys=[{"type": "qcode", "data": k} for k in keys])

    def picture(self, to):
        self.ask("screendump", filename=str(to), format="png")


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("system", choices=["orchard", "ubuntu"])
    p.add_argument("--iso", type=Path, default=ROOT / "dist/tail.iso")
    p.add_argument("--bios", action="store_true", help="an older PC, without UEFI")
    p.add_argument("--log", action="store_true", help="skip the menu and write everything the system says to serial.log")
    p.add_argument("--mode", choices=["keep", "clean", "manage"], default="keep", help="with --log, what kind of session")
    p.add_argument("--disk", type=Path, help="a pretend disk to use again and again, so there's something to remember. Made if it isn't there")
    p.add_argument("--quick", action="store_true", help="with --log, leave out snap apps, which take minutes without KVM")
    p.add_argument("--minutes", type=float, default=10)
    p.add_argument("--every", type=float, default=30, help="seconds between pictures")
    p.add_argument("--to", type=Path, default=Path("/var/tmp/orchard-try"))
    p.add_argument("--memory", default="6G")
    # Without KVM, QEMU drops the odd interrupt between processors, and the PC freezes.
    p.add_argument("--cpus", default="4" if Path("/dev/kvm").exists() else "1")
    args = p.parse_args()
    to = args.to / f"{args.system}{'-bios' if args.bios else ''}"
    shutil.rmtree(to, ignore_errors=True)
    to.mkdir(parents=True)

    # A stick with room to spare, as a real one would have. Only changes are
    # written here, so its size afterwards shows whether the system wrote to it.
    stick, inside, talk = to / "stick.qcow2", to / "internal.qcow2", to / "talk"
    stick = args.disk or stick
    if not stick.exists():
        subprocess.run(["qemu-img", "create", "-q", "-f", "qcow2", "-b", args.iso.resolve(), "-F", "raw", stick, "64G"], check=True)
    subprocess.run(["qemu-img", "create", "-q", "-f", "qcow2", inside, "4G"], check=True)
    fast = Path("/dev/kvm").exists()
    pc = [QEMU, "-machine", "q35,smm=on", "-m", args.memory, "-smp", args.cpus, "-accel", "kvm" if fast else "tcg,thread=multi", "-cpu", "host" if fast else "max",
          "-display", "none", "-device", "VGA,xres=1280,yres=800", "-device", "qemu-xhci", "-device", "usb-tablet", "-nic", "user,model=virtio-net-pci",
          "-audiodev", "none,id=quiet", "-device", "intel-hda", "-device", "hda-duplex,audiodev=quiet",
          "-drive", f"if=none,id=stick,file={stick}", "-device", "virtio-blk-pci,drive=stick" if args.log else "usb-storage,drive=stick,removable=on,bootindex=0",
          "-drive", f"if=none,id=inside,file={inside}", "-device", "nvme,drive=inside,serial=internal",
          "-qmp", f"unix:{talk},server,nowait", "-serial", f"file:{to / 'serial.log'}"]
    if args.log:
        pc += directly(args.system, args.iso, to, args.quick, args.mode)
    elif not args.bios:
        shutil.copy("/usr/share/OVMF/OVMF_VARS_4M.ms.fd", to / "vars.fd")
        pc += ["-global", "driver=cfi.pflash01,property=secure,value=on", "-drive", "if=pflash,format=raw,readonly=on,file=/usr/share/OVMF/OVMF_CODE_4M.ms.fd", "-drive", f"if=pflash,format=raw,file={to / 'vars.fd'}"]
    machine = subprocess.Popen([str(a) for a in pc])
    # Stopping this script has to stop the PC as well.
    signal.signal(signal.SIGTERM, lambda *_: sys.exit(1))
    try:
        screen, began = Screen(talk), time.time()
        picked, shot = args.log, 0
        while time.time() - began < args.minutes * 60 and machine.poll() is None:
            time.sleep(3 if not picked else args.every)
            shot += 1
            try:
                screen.picture(to / f"{shot:03}.png")
            except (BrokenPipeError, ConnectionResetError, json.JSONDecodeError):
                print("The PC switched itself off.")
                break
            print(f"{time.time() - began:5.0f}s  {shot:03}.png", flush=True)
            # The menu waits eight seconds, so be quick about it.
            if not picked and is_menu(to / f"{shot:03}.png"):
                if args.system == "ubuntu":
                    screen.press("down")
                    time.sleep(0.5)
                screen.press("ret")
                picked = True
    finally:
        machine.terminate()


def directly(system, iso, to, quick, mode):
    """Starts the kernel by hand, the way the menu would, with a line out for logs."""
    menu = to / "grub.cfg"
    files = {"/boot/grub/grub.cfg": menu, "/casper/vmlinuz": to / "vmlinuz", "/casper/initrd": to / "initrd", "/boot/sandbox.img": to / "sandbox", "/boot/orchard.img": to / "orchard"}
    subprocess.run(["xorriso", "-osirrox", "on", "-indev", str(iso), *(a for k, v in files.items() for a in ("-extract", k, str(v)))], stderr=subprocess.DEVNULL, check=True)
    said = dict(line[4:].split("=", 1) for line in menu.read_text().splitlines() if line.startswith("set ") and line.endswith('"'))
    with (to / "boot.img").open("wb") as out:
        for name in ("initrd", "sandbox", *(["orchard"] if system == "orchard" else [])):
            data = (to / name).read_bytes()
            out.write(data + b"\0" * (-len(data) % 4))
    # A way in: connect to `shell` in the output folder for a root prompt.
    more = "systemd.debug_shell=ttyS1" + ("".join(f" systemd.mask={u}" for u in ("snapd.service", "snapd.socket", "snapd.seeded.service", "snapd.apparmor.service")) if quick else "")
    line = " ".join(said[k].strip('"') for k in ("both", system))
    return ["-kernel", to / "vmlinuz", "-initrd", to / "boot.img", "-serial", f"unix:{to / 'shell'},server,nowait", "-append", f"{line} tail.mode={mode} {more} console=ttyS0 console=tty0 systemd.journald.forward_to_kmsg=1 systemd.log_level=info"]


def is_menu(file):
    from PIL import Image

    img = Image.open(file).convert("RGB").resize((64, 40))
    # The menu is the first thing with color in it.
    return sum(max(p) - min(p) > 25 for p in img.getdata()) > 400


if __name__ == "__main__":
    main()
