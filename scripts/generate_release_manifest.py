#!/usr/bin/env python3
"""Generate latest.json and SHA256SUMS.txt for MarkForge GitHub Releases."""

import argparse
import datetime
import hashlib
import json
import os
from pathlib import Path


def sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(1024 * 1024), b""):
            h.update(chunk)
    return h.hexdigest()


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--version", required=True, help="Version without leading v, e.g. 1.0.0")
    parser.add_argument("--repo", required=True, help="GitHub owner/repo, e.g. aliazizdbab/markforge")
    parser.add_argument("--assets-dir", required=True, help="Directory containing built release files")
    parser.add_argument("--notes", default="MarkForge release")
    args = parser.parse_args()

    ver = args.version.lstrip("v")
    tag = f"v{ver}"
    assets_dir = Path(args.assets_dir)

    expected_names = {
        "windows_installer": f"MarkForge-Setup-{ver}-x64.exe",
        "windows_portable": f"MarkForge-Portable-{ver}-x64.zip",
        "windows_mcp_cli": f"markforge-mcp-{ver}-x64.exe",
        "android_apk_arm64": f"MarkForge-{ver}-arm64-v8a.apk",
        "android_apk_universal": f"MarkForge-{ver}-universal.apk",
    }

    assets = {}
    checksum_lines = []

    for key, filename in expected_names.items():
        fpath = assets_dir / filename
        if fpath.is_file():
            digest = sha256_file(fpath)
            size = fpath.stat().st_size
            url = f"https://github.com/{args.repo}/releases/download/{tag}/{filename}"
            assets[key] = {
                "filename": filename,
                "url": url,
                "size": size,
                "sha256": digest,
            }
            checksum_lines.append(f"{digest}  {filename}")

    manifest = {
        "version": ver,
        "tag": tag,
        "published_at": datetime.datetime.now(datetime.timezone.utc).isoformat(),
        "release_notes": args.notes,
        "assets": assets,
    }

    (assets_dir / "latest.json").write_text(
        json.dumps(manifest, indent=2, ensure_ascii=False) + "\n",
        encoding="utf-8",
    )
    (assets_dir / "SHA256SUMS.txt").write_text(
        "\n".join(checksum_lines) + "\n",
        encoding="utf-8",
    )
    print(f"Generated latest.json with {len(assets)} assets for {tag}")


if __name__ == "__main__":
    main()
