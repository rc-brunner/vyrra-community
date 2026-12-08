#!/usr/bin/env python3
"""Measure visible key faces in *original*, light-mode XCUIScreen attachments."""
import argparse
from itertools import groupby
import json
from pathlib import Path
from PIL import Image, ImageChops, ImageOps


def measure(path):
    with Image.open(path) as raw:
        rgb = ImageOps.exif_transpose(raw).convert("RGB")
    w, h = rgb.size
    top, bottom = int(.64*h), int(.95*h)
    band = rgb.crop((int(.12*w), top, int(.88*w), bottom))
    r, g, b = band.split()
    mask = ImageChops.darker(ImageChops.darker(r, g), b).point(lambda x: 255 if x >= 245 else 0)
    coverage = mask.resize((1, mask.height), Image.Resampling.BOX).tobytes()
    rows = []
    for bright, group in groupby(enumerate(coverage), lambda item: item[1] >= 51):
        ys = [y for y, _ in group]
        if bright and len(ys) > 60:
            rows.append((top+ys[0], top+ys[-1]+1))
    if len(rows) < 4:
        raise ValueError(f"Expected four visible rows, found {rows} in {path}")
    return rgb.size, rows[-4:]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("attachments", type=Path, help="Folder exported with xcresulttool export attachments")
    parser.add_argument("--profile", choices=["15-plus-26", "17-pro-27"], required=True)
    args = parser.parse_args()
    captures = {}
    for case in json.loads((args.attachments / "manifest.json").read_text()):
        for item in case["attachments"]:
            name = item["suggestedHumanReadableName"]
            for keyboard in ("Apple", "Vyrra"):
                if name.startswith(keyboard + " portrait rest"):
                    captures[keyboard] = measure(args.attachments / item["exportedFileName"])
    if set(captures) != {"Apple", "Vyrra"}:
        raise SystemExit("Missing a paired Apple or Vyrra portrait screenshot")
    expected_size = (1290, 2796) if args.profile == "15-plus-26" else (1206, 2622)
    if any(size != expected_size for size, rows in captures.values()):
        raise SystemExit(f"Expected original @3x screenshots of size {expected_size}")
    apple, vyrra = captures["Apple"][1], captures["Vyrra"][1]
    expected_bottom = [0, 0, 0, 0 if args.profile == "15-plus-26" else -12]
    for index, ((a,b),(c,d)) in enumerate(zip(apple, vyrra)):
        print(f"row {index+1} | Apple {a/3:g}–{b/3:g} pt | Vyrra {c/3:g}–{d/3:g} pt")
        if c != a or d-b != expected_bottom[index]:
            raise SystemExit(f"Unexpected visible-face difference at row {index+1}")
    print("Portrait measurements passed.")


if __name__ == "__main__":
    main()
