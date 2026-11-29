"""Build assets/VoxForge.touchosc from the voice files in presets/.

Run after adding or renaming a voice:

    python tools/make_touchosc.py

`--check` exits non-zero when the committed layout does not match the voice
files, without writing anything. CI runs it so the layout cannot go stale.
"""
import base64
import io
import json
import pathlib
import sys
import zipfile
from xml.sax.saxutils import quoteattr

ROOT = pathlib.Path(__file__).resolve().parent.parent
LAYOUT = ROOT / "assets" / "VoxForge.touchosc"
SECTIONS = [
    ("people", "People"),
    ("creatures", "Creatures"),
    ("machines", "Machines"),
    ("scenes", "Devices & places"),
    ("studio", "Studio vocals"),
]
# Tablet page in portrait, in TouchOSC layout units.
PAGE_WIDTH = 768
PAGE_HEIGHT = 960
MARGIN = 24
COLUMNS = 3
GUTTER = 20
BUTTON_WIDTH = (PAGE_WIDTH - 2 * MARGIN - (COLUMNS - 1) * GUTTER) // COLUMNS
LABEL_HEIGHT = 28
BUTTON_HEIGHT = 40
ROW_STEP = LABEL_HEIGHT + BUTTON_HEIGHT + 12
HEADER_HEIGHT = 42
METER_HEIGHT = 40
FIXED_TIME = (1980, 1, 1, 0, 0, 0)


def b64(text):
    return base64.b64encode(text.encode("utf-8")).decode("ascii")


def control(kind, name, x, y, w, h, color, **extra):
    attrs = {"type": kind, "name": b64(name), "x": x, "y": y, "w": w, "h": h, "color": color}
    attrs.update(extra)
    return "<control " + " ".join(f"{key}={quoteattr(str(value))}" for key, value in attrs.items()) + " />"


def label(name, text, x, y, w, h, size):
    return control("labelh", name, x, y, w, h, "gray", text=b64(text), size=size,
                   background="false", outline="false")


def voices():
    found = {key: [] for key, _ in SECTIONS}
    for path in sorted((ROOT / "presets").glob("*.json")):
        voice = json.loads(path.read_text(encoding="utf-8"))
        title = voice.get("title") or voice["name"].replace("-", " ").title()
        found[voice["category"]].append((title, voice["name"]))
    return {key: sorted(items) for key, items in found.items()}


def page(title, items):
    parts = [label("header", f"VoxForge  /  {title}", MARGIN, 16, PAGE_WIDTH - 2 * MARGIN, HEADER_HEIGHT, 34)]
    top = 16 + HEADER_HEIGHT + 14
    for index, (name, identifier) in enumerate(items):
        x = MARGIN + (index % COLUMNS) * (BUTTON_WIDTH + GUTTER)
        y = top + (index // COLUMNS) * ROW_STEP
        parts.append(label(f"{identifier}-label", name, x, y, BUTTON_WIDTH, LABEL_HEIGHT, 21))
        parts.append(control("push", identifier, x, y + LABEL_HEIGHT, BUTTON_WIDTH, BUTTON_HEIGHT, "orange",
                             osc_cs=b64(f"/voxforge/preset/{identifier}"), scalef=0, scalet=1,
                             local_off="false"))
    rows = (len(items) + COLUMNS - 1) // COLUMNS
    meters_top = PAGE_HEIGHT - 2 * (METER_HEIGHT + 10) - 8
    pad_top = top + rows * ROW_STEP + LABEL_HEIGHT + 6
    pad_height = meters_top - pad_top - 14
    parts.append(label("xy-label", "Formant  ←→     Drive  ↑", MARGIN, pad_top - LABEL_HEIGHT - 2,
                       PAGE_WIDTH - 2 * MARGIN, LABEL_HEIGHT, 19))
    parts.append(control("xy", "tone", MARGIN, pad_top, PAGE_WIDTH - 2 * MARGIN, pad_height, "orange",
                         osc_cs=b64("/voxforge/xy"), scalef=0, scalet=1,
                         inverted_x="false", inverted_y="false", inverted="false"))
    for row, (name, text) in enumerate((("input", "Input level"), ("output", "Output level"))):
        y = meters_top + row * (METER_HEIGHT + 10)
        parts.append(label(f"{name}-label", text, MARGIN, y, 180, METER_HEIGHT, 19))
        parts.append(control("faderh", name, MARGIN + 187, y, PAGE_WIDTH - 2 * MARGIN - 187, METER_HEIGHT, "green",
                             osc_cs=b64(f"/voxforge/meter/{name}"), scalef=0, scalet=1,
                             response="absolute", inverted="false", centered="false"))
    if pad_height < 120:
        raise SystemExit(f"{title}: too many voices for one page, add a second page for this section")
    return f'<tabpage name="{b64(title)}" scalef="0" scalet="1">' + "".join(parts) + "</tabpage>"


def build():
    library = voices()
    pages = "".join(page(title, library[key]) for key, title in SECTIONS)
    xml = ("<?xml version='1.0' encoding='utf-8'?>\n"
           f'<layout version="17" mode="1" orientation="vertical">{pages}</layout>')
    return xml.encode("utf-8")


def archive(xml):
    data = io.BytesIO()
    with zipfile.ZipFile(data, "w", zipfile.ZIP_DEFLATED) as bundle:
        # A fixed timestamp keeps the file identical between runs.
        bundle.writestr(zipfile.ZipInfo("index.xml", FIXED_TIME), xml, zipfile.ZIP_DEFLATED)
    return data.getvalue()


def main():
    xml = build()
    if "--check" in sys.argv:
        with zipfile.ZipFile(LAYOUT) as bundle:
            current = bundle.read("index.xml")
        if current != xml:
            raise SystemExit("assets/VoxForge.touchosc is out of date. Run: python tools/make_touchosc.py")
        print("TouchOSC layout matches the voice files.")
        return
    LAYOUT.write_bytes(archive(xml))
    print(f"wrote {LAYOUT.relative_to(ROOT)}")


if __name__ == "__main__":
    main()
