"""Genera manifiestos y el cask a partir de gh api --paginate --slurp."""
import argparse
import json
import re
import sys
from pathlib import Path

REPO = "https://github.com/antsuite/antterm"
TARGETS = {"macos-arm64": "zip", "macos-x86_64": "zip",
           "linux-arm64": "tar.gz", "linux-x86_64": "tar.gz"}


def manifests(pages):
    candidates = {}
    for page in pages:
        for release in page:
            tag = release["tag_name"]
            if release["draft"] or not re.fullmatch(r"v[0-9]+\.[0-9]+\.[0-9]+", tag):
                continue
            channel = "preview" if release["prerelease"] else "stable"
            version = tuple(map(int, tag[1:].split(".")))
            if channel not in candidates or version > candidates[channel][0]:
                candidates[channel] = version, release

    result = {}
    for channel, (_, release) in candidates.items():
        tag = release["tag_name"]
        assets = {a["name"]: a for a in release["assets"]}
        def package(target, ext):
            name = f"antTerm-{tag[1:]}-{target}.{ext}"
            asset = assets.get(name, {})
            url = f"{REPO}/releases/download/{tag}/{name}"
            digest = asset.get("digest") or ""
            if (asset.get("state") != "uploaded" or asset.get("browser_download_url") != url
                    or not re.fullmatch("sha256:[0-9a-f]{64}", digest)):
                raise ValueError(f"Paquete incompleto o sin verificar: {name}")
            return {"url": url, "sha256": digest[7:]}

        platforms = {target: package(target, ext) for target, ext in TARGETS.items()}
        # Las primeras versiones solo ofrecen los archivos portables.
        if any(name.endswith((".dmg", ".deb")) for name in assets):
            for target in TARGETS:
                ext = "dmg" if target.startswith("macos-") else "deb"
                platforms[target]["installer"] = package(target, ext)
        result[channel] = {"version": tag[1:], "channel": channel,
                           "release_url": f"{REPO}/releases/tag/{tag}", "platforms": platforms}
    if not result:
        raise ValueError("No hay versiones publicadas")
    return result


def cask(data):
    # Mientras solo haya preliminares, el cask sigue ese canal.
    release = data.get("stable") or data["preview"]
    platforms = release["platforms"]
    return f'''cask "antterm" do
  arch arm: "arm64", intel: "x86_64"

  version "{release['version']}"
  sha256 arm:   "{platforms['macos-arm64']['sha256']}",
         intel: "{platforms['macos-x86_64']['sha256']}"

  url "{REPO}/releases/download/v#{{version}}/antTerm-#{{version}}-macos-#{{arch}}.zip"
  name "antTerm"
  desc "Terminal emulator with command cards and Git integration"
  homepage "https://antsuite.github.io/antterm/"

  depends_on macos: :sonoma

  app "antTerm.app"
end
'''


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--updates", type=Path)
    parser.add_argument("--cask", type=Path)
    args = parser.parse_args()
    data = manifests(json.load(sys.stdin))
    if args.updates:
        args.updates.mkdir(parents=True, exist_ok=True)
        for channel in ("stable", "preview"):
            path = args.updates / f"{channel}.json"
            if channel in data:
                path.with_suffix(".txt").write_text(data[channel]["version"] + "\n")
            else:
                path.with_suffix(".txt").unlink(missing_ok=True)
            path.write_text(json.dumps(data.get(channel), indent=2) + "\n")
    if args.cask:
        args.cask.parent.mkdir(parents=True, exist_ok=True)
        args.cask.write_text(cask(data))
