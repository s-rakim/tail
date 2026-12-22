"""Draws everything on the stick that isn't Orchard itself: window frames for
other apps, the boot menu and the splash. Called by build.py."""
from pathlib import Path

from PIL import Image, ImageDraw, ImageEnhance, ImageFont

ROOT = Path(__file__).resolve().parent.parent
BIG = 8  # draw this much larger, then shrink, for smooth edges

LOOKS = {
    "Orchard": {"bar": "#ececef", "idle": "#f6f6f7", "text": "#3a3a3d", "faint": "#a5a5aa", "dot": "#d1d1d5"},
    "Orchard-dark": {"bar": "#2f2f33", "idle": "#29292c", "text": "#e4e4e7", "faint": "#77777c", "dot": "#4b4b50"},
}
LIGHTS = {"close": "#ff5f57", "hide": "#febc2e", "maximize": "#28c840"}
STATES = {"active": (True, False, 1), "inactive": (False, False, 1), "prelight": (True, True, 1), "pressed": (True, True, 0.82)}


def light(size, color, sign, tone, back):
    """One round button on a strip of title bar."""
    w, h, r = (n * BIG for n in size)
    img = Image.new("RGB", (w, h), back)
    d = ImageDraw.Draw(img)
    x, y = w / 2, h / 2
    fill = tuple(int(int(color[i:i + 2], 16) * tone) for i in (1, 3, 5))
    d.ellipse((x - r, y - r, x + r, y + r), fill=fill)
    if sign:
        ink, a, t = tuple(int(c * 0.42) for c in fill), r * 0.46, max(1, int(r * 0.24))
        if sign == "close":
            d.line((x - a, y - a, x + a, y + a), ink, t)
            d.line((x - a, y + a, x + a, y - a), ink, t)
        else:
            d.line((x - a * 1.2, y, x + a * 1.2, y), ink, t)
            if sign == "maximize":
                d.line((x, y - a * 1.2, x, y + a * 1.2), ink, t)
    return img.resize((size[0], size[1]), Image.LANCZOS)


def save(img, file):
    """Writes an XPM, which the window manager reads by itself. For a PNG, Ubuntu
    starts a sandboxed helper each time, and seventy of those hold up the desktop."""
    small = img.convert("RGB")
    letters = [chr(c) for c in range(35, 127) if chr(c) != "\\"]
    names = (a + b for a in letters for b in letters)
    key = {c: next(names) for c in sorted(set(small.getdata()))}
    lines = [f"{img.width} {img.height} {len(key)} 2"]
    lines += [f"{s} c #{r:02X}{g:02X}{b:02X}" for (r, g, b), s in key.items()]
    lines += ["".join(key[small.getpixel((x, y))] for x in range(img.width)) for y in range(img.height)]
    body = ",\n".join(f'"{line}"' for line in lines)
    file.with_suffix(".xpm").write_text(f"/* XPM */\nstatic char * image[] = {{\n{body}}};\n")


def frames(out):
    for name, look in LOOKS.items():
        for scale, suffix in ((1, ""), (2, "-hdpi")):
            to = out / f"usr/share/themes/{name}{suffix}/xfwm4"
            to.mkdir(parents=True, exist_ok=True)
            tall, side = 30 * scale, 3 * scale
            for state, back in (("active", look["bar"]), ("inactive", look["idle"])):
                flat = lambda n, w, h: save(Image.new("RGB", (w, h), back), to / f"{n}-{state}")
                for i in range(1, 6):
                    flat(f"title-{i}", 8, tall)
                flat("top-left", side + 6 * scale, tall)
                flat("top-right", side + 6 * scale, tall)
                flat("left", side, 8)
                flat("right", side, 8)
                flat("bottom", 8, side)
                flat("bottom-left", side + 6 * scale, side)
                flat("bottom-right", side + 6 * scale, side)
            for button, color in LIGHTS.items():
                for state, (lit, sign, tone) in STATES.items():
                    img = light((20 * scale, tall, 6 * scale), color if lit else look["dot"], sign and button, tone, look["bar"] if lit else look["idle"])
                    save(img, to / f"{button}-{state}")
                    if button == "maximize":
                        save(img, to / f"maximize-toggled-{state}")
            (to / "themerc").write_text(
                f"active_text_color={look['text']}\ninactive_text_color={look['faint']}\ntitle_shadow_active=false\ntitle_shadow_inactive=false\n"
                f"button_offset={4 * scale}\nbutton_spacing=0\nfull_width_title=true\ntitle_horizontal_offset=0\ntitle_vertical_offset_active={scale}\n"
                f"title_vertical_offset_inactive={scale}\nshow_app_icon=false\nshadow_opacity=0\n"
            )


def bar(w, h, color):
    img = Image.new("RGBA", (w * BIG, h * BIG))
    ImageDraw.Draw(img).rounded_rectangle((0, 0, w * BIG - 1, h * BIG - 1), h * BIG / 2, color)
    return img.resize((w, h), Image.LANCZOS)


def splash(out):
    """Ubuntu's own splash with our tree on it. Goes in the boot image, and in the
    system for shutting down."""
    to = out / "usr/share/plymouth/themes"
    for d in ("bgrt", "spinner"):
        (to / d).mkdir(parents=True, exist_ok=True)
    logo().save(to / "spinner/watermark.png")
    spin = "[{}]\nUseFirmwareBackground=false\n"
    (to / "bgrt/bgrt.plymouth").write_text(
        "[Plymouth Theme]\nName=Orchard\nDescription=The tree and a small spinner\nModuleName=two-step\n\n[two-step]\n"
        "Font=Sans 12\nTitleFont=Sans Light 30\nImageDir=/usr/share/plymouth/themes/spinner\nDialogHorizontalAlignment=.5\n"
        "DialogVerticalAlignment=.382\nTitleHorizontalAlignment=.5\nTitleVerticalAlignment=.382\nHorizontalAlignment=.5\nVerticalAlignment=.68\n"
        "WatermarkHorizontalAlignment=.5\nWatermarkVerticalAlignment=.42\nTransition=none\nTransitionDuration=0.0\n"
        "BackgroundStartColor=0x000000\nBackgroundEndColor=0x000000\nProgressBarBackgroundColor=0x3a3a3d\nProgressBarForegroundColor=0xf2f2f4\n"
        "MessageBelowAnimation=true\n\n" + "\n".join(spin.format(m) for m in ("boot-up", "shutdown", "reboot", "updates", "system-upgrade", "firmware-upgrade")))


def lock(out, font):
    """What the lock screen says. The ring that shows typing goes in the middle, so
    the tree sits above it and the words below."""
    img = Image.new("RGB", (640, 520), (16, 16, 20))
    tree = logo(96)
    img.paste(tree, (272, 0), tree)
    d = ImageDraw.Draw(img)
    d.text((320, 440), "Type your password, then press Enter", font=ImageFont.truetype(str(font), 20), fill=(214, 214, 220), anchor="mm")
    out.parent.mkdir(parents=True, exist_ok=True)
    img.save(out)


def logo(side=128):
    return Image.open(ROOT / "src-tauri/icons/icon.png").convert("RGBA").resize((side, side), Image.LANCZOS)


def menu(out):
    out.mkdir(parents=True, exist_ok=True)
    wall = Image.open(ROOT / "ui/wallpapers/orchard-dark.jpg").convert("RGB")
    wall = wall.resize((1920, round(wall.height * 1920 / wall.width)), Image.LANCZOS)
    top = max(0, (wall.height - 1080) // 2)
    ImageEnhance.Brightness(wall.crop((0, top, 1920, top + 1080))).enhance(0.5).save(out / "background.png")
    logo().save(out / "logo.png")
    # Nine pieces that stretch into the highlight behind the chosen line.
    pill = bar(48, 44, (255, 255, 255, 52)).load()
    for name, xs, ys in [(a + b, x, y) for a, y in (("n", (0, 12)), ("", (12, 32)), ("s", (32, 44))) for b, x in (("w", (0, 12)), ("", (12, 36)), ("e", (36, 48)))]:
        piece = Image.new("RGBA", (xs[1] - xs[0], ys[1] - ys[0]))
        for x in range(piece.width):
            for y in range(piece.height):
                piece.putpixel((x, y), pill[xs[0] + x, ys[0] + y])
        piece.save(out / f"select_{name or 'c'}.png")
