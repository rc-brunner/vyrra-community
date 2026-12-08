#!/usr/bin/env python3
"""Measure visible key faces in *original* XCUIScreen attachments."""
import argparse
from itertools import groupby
import json
from pathlib import Path
from PIL import Image, ImageChops, ImageOps


def measure(path, theme):
    with Image.open(path) as raw:
        rgb = ImageOps.exif_transpose(raw).convert("RGB")
    w, h = rgb.size
    top, bottom = int(.64*h), int(.95*h)
    band = rgb.crop((int(.12*w), top, int(.88*w), bottom))
    r, g, b = band.split()
    mask = ImageChops.darker(ImageChops.darker(r, g), b).point(lambda x: 255 if x >= (55 if theme == "dark" else 245) else 0)
    coverage = mask.resize((1, mask.height), Image.Resampling.BOX).tobytes()
    rows = []
    for bright, group in groupby(enumerate(coverage), lambda item: item[1] >= 51):
        ys = [y for y, _ in group]
        if bright and len(ys) > 60:
            rows.append((top+ys[0], top+ys[-1]+1))
    if len(rows) < 4:
        raise ValueError(f"Expected four visible rows, found {rows} in {path}")
    sample = rgb.crop((int(.12*w), rows[-4][0], int(.88*w), rows[-2][1]))
    common = sorted(sample.getcolors(sample.width * sample.height), reverse=True)
    dimensions = {}
    if rgb.size == (1290, 2796):
        for name, row, x, half_width in [("Shift", 2, 31, 18), ("Delete", 2, 399, 18),
                                         ("Return", 3, 374, 26), ("123", 3, 55, 25)]:
            y = sum(rows[-4:][row]) // 2
            patch = rgb.crop((3*(x-half_width), y-48, 3*(x+half_width), y+48))
            channels = patch.split()
            if theme == "dark":
                ink = ImageChops.darker(ImageChops.darker(channels[0],channels[1]), channels[2]).point(
                    lambda v: 255 if v > 180 else 0)
            else:
                ink = ImageChops.lighter(ImageChops.lighter(channels[0],channels[1]), channels[2]).point(
                    lambda v: 255 if v < 80 else 0)
            box = ink.getbbox()
            if not box:
                raise ValueError(f"No {name} glyph in {path}")
            dimensions[name] = (box[2]-box[0], box[3]-box[1])
    return rgb.size, rows[-4:], [color for _, color in common[:2]], dimensions


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("attachments", type=Path, help="Folder exported with xcresulttool export attachments")
    parser.add_argument("--profile", choices=["15-plus-26", "17-pro-27"], required=True)
    parser.add_argument("--theme", choices=["dark", "light"], default="light")
    parser.add_argument("--geometry-only", action="store_true", help="Measure geometry without build 37 color and symbol checks")
    args = parser.parse_args()
    captures = {}
    for case in json.loads((args.attachments / "manifest.json").read_text()):
        for item in case["attachments"]:
            name = item["suggestedHumanReadableName"]
            for keyboard in ("Apple", "Vyrra"):
                if name.startswith(keyboard + " portrait rest"):
                    captures[keyboard] = measure(args.attachments / item["exportedFileName"], args.theme)
    if set(captures) != {"Apple", "Vyrra"}:
        raise SystemExit("Missing a paired Apple or Vyrra portrait screenshot")
    expected_size = (1290, 2796) if args.profile == "15-plus-26" else (1206, 2622)
    if any(size != expected_size for size, rows, colors, glyphs in captures.values()):
        raise SystemExit(f"Expected original @3x screenshots of size {expected_size}")
    apple, vyrra = captures["Apple"][1], captures["Vyrra"][1]
    expected_bottom = [0, 0, 0, 0 if args.profile == "15-plus-26" else -12]
    for index, ((a,b),(c,d)) in enumerate(zip(apple, vyrra)):
        print(f"row {index+1} | Apple {a/3:g}–{b/3:g} pt | Vyrra {c/3:g}–{d/3:g} pt")
        if c != a or d-b != expected_bottom[index]:
            raise SystemExit(f"Unexpected visible-face difference at row {index+1}")
    if args.profile == "15-plus-26" and not args.geometry_only:
        native, candidate = captures["Apple"][2], captures["Vyrra"][2]
        print(f"{args.theme} face and tray | Apple {native} | Vyrra {candidate}")
        if candidate != native:
            raise SystemExit("The resting face and tray colors differ")
        for name, native_size in captures["Apple"][3].items():
            actual = captures["Vyrra"][3][name]
            print(f"{name} ink in screen pixels | Apple {native_size} | Vyrra {actual}")
            if any(abs(a - b) > 3 for a, b in zip(actual, native_size)):
                raise SystemExit(f"{name} differs by more than one point")
    print("Portrait measurements passed.")


if __name__ == "__main__":
    main()
