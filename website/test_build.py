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


if __name__ == "__main__":
    unittest.main()
