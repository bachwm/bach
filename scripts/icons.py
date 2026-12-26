#!/usr/bin/env python3
import json
import shutil
import sys
from pathlib import Path

ICONS = Path(__file__).resolve().parent.parent / "share/bach/icons"


def main(collection):
    names = json.loads((ICONS / "names.json").read_text())
    sources = {}
    for icon, about in names.items():
        if "from" not in about:
            continue
        sources[f"{icon}.svg"] = collection / f"{about['from']}.svg"
    missing = [str(source) for source in sources.values() if not source.is_file()]
    if missing:
        sys.exit("not there: " + " ".join(missing))
    for name, source in sources.items():
        shutil.copyfile(source, ICONS / name)
        (ICONS / name).chmod(0o644)
    for old in ICONS.glob("*.svg"):
        if old.name not in sources:
            old.unlink()


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit("usage: icons.py FOLDER, the folder of Simple Icons' SVG files")
    main(Path(sys.argv[1]))
