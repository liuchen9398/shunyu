"""从 design/assets 生成 iOS App 的资源目录（Assets.xcassets）。

用法：  python ios/Shunyu/prepare_assets.py
生成：  ios/Shunyu/Shunyu/Assets.xcassets/（图片 + Contents.json，均提交入库）
"""
from __future__ import annotations

import json
import shutil
from pathlib import Path

from PIL import Image

ROOT = Path(__file__).resolve().parent
DESIGN = ROOT.parent.parent / "design" / "assets"
ASSETS = ROOT / "Shunyu" / "Assets.xcassets"


def write_json(path: Path, data: dict) -> None:
    path.write_text(json.dumps(data, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")


def imageset(name: str, src: Path, filename: str) -> None:
    folder = ASSETS / f"{name}.imageset"
    folder.mkdir(parents=True, exist_ok=True)
    Image.open(src).save(folder / filename)
    write_json(folder / "Contents.json", {
        "images": [{"filename": filename, "idiom": "universal", "scale": "1x"}],
        "info": {"author": "xcode", "version": 1},
    })


def main() -> None:
    if not DESIGN.exists():
        raise SystemExit(f"design assets not found: {DESIGN}")
    if ASSETS.exists():
        shutil.rmtree(ASSETS)
    ASSETS.mkdir(parents=True)
    write_json(ASSETS / "Contents.json", {"info": {"author": "xcode", "version": 1}})

    # App 图标（1024×1024，不允许透明通道）
    icon_dir = ASSETS / "AppIcon.appiconset"
    icon_dir.mkdir()
    icon = Image.open(DESIGN / "app-icon.png")
    if icon.mode != "RGB":
        icon = icon.convert("RGB")
    icon.save(icon_dir / "AppIcon-1024.png")
    write_json(icon_dir / "Contents.json", {
        "images": [{
            "filename": "AppIcon-1024.png",
            "idiom": "universal",
            "platform": "ios",
            "size": "1024x1024",
        }],
        "info": {"author": "xcode", "version": 1},
    })

    imageset("bg-metal", DESIGN / "bg-metal@2x.png", "bg-metal.png")
    imageset("ptt-idle", DESIGN / "ptt-idle.png", "ptt-idle.png")
    imageset("ptt-pressed", DESIGN / "ptt-pressed.png", "ptt-pressed.png")
    print("assets written to", ASSETS)


if __name__ == "__main__":
    main()
