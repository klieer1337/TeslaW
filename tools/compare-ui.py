"""Compare native --ui-qa screenshots with their clean-world render in the projected display bounds.
Usage: python tools/compare-ui.py captures/redesign/final
Requires Pillow for reading PNGs. No drawing or screenshot modification.
"""
import csv
from pathlib import Path
import re
import sys

from PIL import Image, ImageChops


def compare(run):
    records = []
    for log in sorted(run.glob('ui-qa*.log')):
        captures = log.read_text(encoding="utf-8-sig", errors="replace")
        folder = re.search(r'ui-\d+x\d+', captures)
        if not folder:
            raise ValueError(f'No capture size in {log}')
        case = run / 'captures' / folder[0]
        names = set()
        for line in captures.splitlines():
            if not line.startswith("TABLET "):
                continue
            _, file, *coords = line.split()
            projected = tuple(map(int, coords))
            names.add(file)
            with Image.open(case/file) as game, Image.open(case/('world-' + file)) as world:
                assert game.size == world.size
                # Intersect the projected bounds with the viewport when the display
                # straddles the frame edge. Compare every visible pixel including its margin.
                x, y, right, bottom = projected
                box = max(0, x), max(0, y), min(game.width, right), min(game.height, bottom)
                l, t, r, b = box
                assert 0 <= l < r <= game.width and 0 <= t < b <= game.height
                diff = ImageChops.difference(game.convert("RGB"), world.convert("RGB"))
                assert diff.getbbox(), f'{file} lacks a distinct overlay'
                pixels = (r - l) * (b - t)
                channels = diff.crop(box).split()
                peak = ImageChops.lighter(ImageChops.lighter(*channels[:2]), channels[2])
                changes = pixels - peak.histogram()[0]
                records.append([case.name, file, *box, pixels, changes])
        expected = {p.name.removeprefix('world-') for p in case.glob('world-*.png')}
        if len(names) < 6 or names != expected:
            raise ValueError(f'Missing display evidence in {log}: {names ^ expected}')
    if not records:
        raise ValueError('Expected ui-qa*.log and captures/ui-WIDTHxHEIGHT/')
    with (run / 'tablet.csv').open('w', newline='', encoding='utf-8') as out:
        report = csv.writer(out)
        report.writerow(['view', 'shot', 'left', 'top', 'right', 'bottom', 'pixels', 'changed_rgb'])
        report.writerows(records)
    print(len(records), 'pairs,', sum(r[-2] for r in records), 'pixels,',
          sum(r[-1] for r in records), 'different')
    for row in records:
        if row[-1]:
            print(row)
    return int(any(r[-1] for r in records))


if __name__ == '__main__':
    sys.exit(compare(Path(sys.argv[1])))
