#!/usr/bin/env python3
"""Draws the controller buttons a PlayStation 5 title shows (docs/ps5.md): the display is always 4K, where the
32-texel art of the other platforms is enlarged more than four times. Needs rsvg-convert.

Each picture is 144 texels tall, 9 for each GUI pixel, with the canvas and the clear edge of the art it stands
in for (`crates/horizon-client-render/src/pad_glyph.rs`). Text is Geist, the menus' own font.
"""
import pathlib
import subprocess
import tempfile

ROOT = pathlib.Path(__file__).resolve().parents[2]
OUT = ROOT / "crates/horizon-client/assets/horizon/controller-4k"
FONTS = ROOT / "crates/horizon-theme/fonts"
KEY, EDGE, INK = "#24252c", "#767a88", "#f2f3f7"
FILL = f'fill="{KEY}" stroke="{EDGE}" stroke-width="4"'
DISC = f'<circle cx="72" cy="72" r="51" {FILL}/>'


def line(path: str, colour: str = INK, width: int = 9) -> str:
    return (f'<path d="{path}" fill="none" stroke="{colour}" stroke-width="{width}" stroke-linecap="round" '
            'stroke-linejoin="round"/>')


def text(label: str, x: int, y: int, size: int, colour: str = INK) -> str:
    return (f'<text x="{x}" y="{y}" font-family="Geist" font-weight="600" font-size="{size}" '
            f'text-anchor="middle" fill="{colour}">{label}</text>')


def shoulder(label: str, right: bool, trigger: bool) -> str:
    """A bumper is flat, a trigger tall and round at its outer top corner."""
    top, outer, inner, low = (20, 62, 26, 18) if trigger else (34, 40, 20, 20)
    x0, x1, y1 = 22, 194, 124 if trigger else 112
    if right:
        left_top, right_top = inner, outer
    else:
        left_top, right_top = outer, inner
    shape = (f"M{x0 + left_top} {top}H{x1 - right_top}A{right_top} {right_top} 0 0 1 {x1} {top + right_top}"
             f"V{y1 - low}A{low} {low} 0 0 1 {x1 - low} {y1}H{x0 + low}A{low} {low} 0 0 1 {x0} {y1 - low}"
             f"V{top + left_top}A{left_top} {left_top} 0 0 1 {x0 + left_top} {top}Z")
    return f'<path d="{shape}" {FILL}/>' + text(label, 108, (top + y1) // 2 + 21, 58)


def stick(label: str) -> str:
    return DISC + f'<circle cx="72" cy="72" r="39" fill="#33353f" stroke="{EDGE}" stroke-width="3"/>' + text(label, 72, 86, 40)


def dpad(turn: int) -> str:
    cross = ("M54 28a8 8 0 0 1 8-8h20a8 8 0 0 1 8 8v26h26a8 8 0 0 1 8 8v20a8 8 0 0 1-8 8h-26v26a8 8 0 0 1-8 8h-20"
             "a8 8 0 0 1-8-8v-26h-26a8 8 0 0 1-8-8v-20a8 8 0 0 1 8-8h26z")
    lit = "M72 30L83 47H61Z"
    return f'<path d="{cross}" {FILL}/><path d="{lit}" fill="{INK}" stroke="{INK}" stroke-width="5" stroke-linejoin="round" transform="rotate({turn} 72 72)"/>'


LINES = DISC + line("M50 54H94M50 72H94M50 90H94", width=8)
TURNS = {"up": 0, "right": 90, "down": 180, "left": 270}
ART = {
    "psx_cross": DISC + line("M53 53L91 91M91 53L53 91", "#8ab8f0"),
    "psx_circle": DISC + '<circle cx="72" cy="72" r="23" fill="none" stroke="#f47c7c" stroke-width="9"/>',
    "psx_square": DISC + line("M52 52H92V92H52Z", "#e89ad6"),
    "psx_triangle": DISC + line("M72 45L96 87H48Z", "#63d6b2"),
    "psx_options": LINES,
    # The console keeps Create: the touch pad's click does its job.
    "psx_create": f'<rect x="20" y="36" width="104" height="72" rx="16" {FILL}/>'
                  + f'<circle cx="72" cy="72" r="9" fill="{INK}"/>'
                  + f'<circle cx="72" cy="72" r="20" fill="none" stroke="{INK}" stroke-width="5"/>',
    "xb_a": DISC + text("A", 72, 97, 70, "#7ed957"),
    "xb_b": DISC + text("B", 73, 97, 70, "#ff6f61"),
    "xb_x": DISC + text("X", 72, 97, 70, "#63a8ff"),
    "xb_y": DISC + text("Y", 72, 97, 70, "#ffcf4a"),
    "xb_menu": LINES,
    "xb_view": DISC + line("M50 50H82V74H50Z", width=7)
               + f'<path d="M62 66H96V92H62Z" fill="{KEY}" stroke="{INK}" stroke-width="7" stroke-linejoin="round"/>',
}
for family, names in {"psx": ("L1", "R1", "L2", "R2", "L3", "R3"), "xb": ("LB", "RB", "LT", "RT", "L3", "R3")}.items():
    for i, name in enumerate(names[:4]):
        ART[f"{family}_{name.lower()}"] = shoulder(name, right=i % 2 == 1, trigger=i > 1)
    for name in names[4:]:
        ART[f"{family}_{name.lower()}"] = stick(name if family == "psx" else name[0] + "S")
    for name, turn in TURNS.items():
        ART[f"{family}_{name}"] = dpad(turn)


def main() -> None:
    OUT.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory() as scratch:
        config = pathlib.Path(scratch, "fonts.conf")
        config.write_text(f"<fontconfig><dir>{FONTS}</dir><cachedir>{scratch}/cache</cachedir></fontconfig>")
        for name, shapes in ART.items():
            wide = 216 if 'x="108"' in shapes else 144
            svg = f'<svg xmlns="http://www.w3.org/2000/svg" width="{wide}" height="144">{shapes}</svg>'
            subprocess.run(["rsvg-convert", "-o", OUT / f"{name}.png"], input=svg.encode(), check=True,
                           env={"FONTCONFIG_FILE": str(config), "PATH": "/usr/bin:/bin"})
    print(f"{len(ART)} pictures in {OUT.relative_to(ROOT)}")


if __name__ == "__main__":
    main()
