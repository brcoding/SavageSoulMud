"""Build copies static assets into dist."""
import re
import unittest
from pathlib import Path

import build

ROOT = Path(__file__).resolve().parent
ASSETS = (
    "images/header.png",
    "plan/Master.jpg",
    "plan/RoyalOak.jpg",
    "plan/SouthOfRoyalOak.jpg",
    "muddocs/races.html",
    "muddocs/player-handbook.html",
)
MUDDOC_HREF = re.compile(r'href="/muddocs/([^"]+)"')
IMAGE_REF = re.compile(r"/images/[A-Za-z0-9._-]+")


class BuildAssetsTest(unittest.TestCase):
    def test_build_copies_assets(self):
        build.build()
        dist = ROOT / "dist"
        for rel in ASSETS:
            self.assertTrue((dist / rel).is_file(), rel)
        linked = set()
        for page in dist.glob("*.html"):
            linked.update(MUDDOC_HREF.findall(page.read_text(encoding="utf8")))
        self.assertTrue(linked)
        for name in linked:
            self.assertTrue((dist / "muddocs" / name).is_file(), name)
        for rel in ("images/scorched-skyline.jpg", "images/wasteland-party.jpg"):
            self.assertTrue((dist / rel).is_file(), rel)
        refs = set()
        for page in dist.glob("*.html"):
            refs.update(IMAGE_REF.findall(page.read_text(encoding="utf8")))
        refs.update(IMAGE_REF.findall((dist / "site.css").read_text(encoding="utf8")))
        self.assertTrue(refs)
        for ref in refs:
            self.assertTrue((dist / ref.lstrip("/")).is_file(), ref)
        index = (dist / "index.html").read_text(encoding="utf8")
        world = (dist / "world.html").read_text(encoding="utf8")
        self.assertIn("/images/wasteland-party.jpg", index)
        self.assertIn("/images/scorched-skyline.jpg", world)
        self.assertIn("hero-backdrop", index)


if __name__ == "__main__":
    unittest.main()
