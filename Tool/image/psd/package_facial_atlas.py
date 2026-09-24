"""Slice an explicitly generated six-cell facial atlas without repainting pixels.

The original PSD/cache are never modified. The source atlas and a provenance
record stay next to the candidate sprites in the ignored local character tree.
"""
import argparse
import json
import shutil
from pathlib import Path
from PIL import Image


def package(atlas: Path, output: Path) -> None:
    with Image.open(atlas) as source:
        if 'A' not in source.getbands():
            raise ValueError('Facial atlas must have real transparency; opaque candidates are rejected')
        source = source.convert('RGBA')
        alpha = source.getchannel('A')
        if alpha.getextrema()[0] != 0:
            raise ValueError('Facial atlas has no transparent background')
        if source.width % 3 or source.height % 2:
            raise ValueError('Atlas dimensions must form three columns and two rows')
        width, height = source.width // 3, source.height // 2
        names = ['eye-closed-right', 'eye-closed-left', 'mouth-small', 'mouth-medium', 'mouth-open', 'mouth-smile']
        candidates = []
        for index, name in enumerate(names):
            x, y = (index % 3) * width, (index // 3) * height
            cell = source.crop((x, y, x + width, y + height))
            bounds = cell.getchannel('A').point(lambda value: 255 if value > 8 else 0).getbbox()
            if not bounds:
                raise ValueError(f'Empty facial sprite: {name}')
            if bounds[0] <= 0 or bounds[1] <= 0 or bounds[2] >= width or bounds[3] >= height:
                raise ValueError(f'Sprite reaches its cell edge: {name}; review atlas separation')
            bounds = (max(0, bounds[0] - 2), max(0, bounds[1] - 2), min(width, bounds[2] + 2), min(height, bounds[3] + 2))
            candidates.append((name, cell.crop(bounds), bounds))
        output.mkdir(parents=True, exist_ok=True)
        records = []
        for name, image, bounds in candidates:
            image.save(output / f'{name}.png')
            records.append({'name': name, 'atlas_cell_crop': bounds, 'size': image.size})
        if atlas.resolve() != (output / 'facial-atlas.png').resolve():
            shutil.copyfile(atlas, output / 'facial-atlas.png')
        (output / 'provenance.json').write_text(json.dumps({
            'status': 'generated-candidate-awaiting-visual-acceptance',
            'method': 'Built-in imagegen with original composite, lashes and mouth as references; deterministic atlas crop only.',
            'sprites': records,
        }, ensure_ascii=False, indent=2), encoding='utf-8')
        print(json.dumps({'output': str(output), 'sprites': records}, ensure_ascii=False))


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('atlas', type=Path)
    parser.add_argument('--output', type=Path)
    args = parser.parse_args()
    root = Path(__file__).resolve().parents[3]
    output = args.output or root / 'Characters' / 'Elaina' / 'Clothing' / '私服' / 'animation-sample'
    package(args.atlas, output)
