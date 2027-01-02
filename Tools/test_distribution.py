import unittest

from distribution import REPO, TARGETS, cask, manifests


def release(version, preview=True):
    assets = []
    for target, ext in TARGETS.items():
        name = f"antTerm-{version}-{target}.{ext}"
        assets.append({
            "name": name, "state": "uploaded",
            "digest": "sha256:" + ("a" if "arm64" in target else "b") * 64,
            "browser_download_url": f"{REPO}/releases/download/v{version}/{name}",
        })
    return {"tag_name": "v" + version, "draft": False, "prerelease": preview, "assets": assets}


class DistributionTests(unittest.TestCase):
    def test_channels_and_numeric_order(self):
        draft = dict(release("2.0.0"), draft=True)
        data = manifests([[draft, release("0.9.0")], [release("0.10.0"), release("0.8.0", False)]])
        self.assertEqual(data["preview"]["version"], "0.10.0")
        self.assertIn('version "0.8.0"', cask(data))

    def test_preview_cask(self):
        data = manifests([[release("0.3.0")]])
        self.assertNotIn("stable", data)
        self.assertIn('version "0.3.0"', cask(data))
        self.assertIn('arm:   "' + 'a' * 64, cask(data))
        self.assertIn('intel: "' + 'b' * 64, cask(data))

    def test_installers_are_a_complete_set(self):
        build = release("0.4.0")
        for asset in list(build["assets"]):
            ext = "zip" if asset["name"].endswith(".zip") else "tar.gz"
            new = "dmg" if ext == "zip" else "deb"
            build["assets"].append(dict(asset, name=asset["name"].replace(ext, new),
                                        browser_download_url=asset["browser_download_url"].replace(ext, new)))
        channels = manifests([[build]])
        self.assertTrue(channels["preview"]["platforms"]["linux-arm64"]["installer"]["url"].endswith(".deb"))
        self.assertIn(".zip", cask(channels))
        build["assets"].pop()
        with self.assertRaises(ValueError):
            manifests([[build]])

    def test_invalid_release_stops_publication(self):
        for change in [{"digest": None}, {"state": "new"}, {"browser_download_url": "https://example.org"}]:
            bad = release("0.4.0")
            bad["assets"][0].update(change)
            with self.assertRaises(ValueError):
                manifests([[release("0.3.0"), bad]])
        bad = release("0.4.0")
        bad["assets"].pop()
        with self.assertRaises(ValueError):
            manifests([[bad]])

    def test_reject_invalid_tags(self):
        with self.assertRaises(ValueError):
            manifests([[release("0.4.0/other")]])


if __name__ == "__main__":
    unittest.main()
