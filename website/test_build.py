"""Build copies static assets into dist."""
import importlib.util
import json
import re
import tempfile
import unittest
import xml.etree.ElementTree as ET
import zipfile
from pathlib import Path
from unittest.mock import patch

import build

_spec = importlib.util.spec_from_file_location(
    "build_package", Path(__file__).resolve().parent.parent / "tools" / "mudlet" / "build_package.py")
build_package = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(build_package)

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

    def test_muddoc_markup_fixes(self):
        build.build()
        dist = ROOT / "dist"
        handbook = (dist / "muddocs" / "player-handbook.html").read_text(encoding="utf8")
        self.assertNotIn('href="muddocs/player-handbook.html"', handbook)
        self.assertIn('href="/muddocs/player-handbook.html"', handbook)
        races = (dist / "muddocs" / "races.html").read_text(encoding="utf8")
        self.assertNotIn("font-size: 8px", races)
        self.assertIn('name="viewport"', races)
        self.assertIn('name="viewport"', handbook)
        self.assertIn('Chapter 3:      "Your Health and Abilities"', handbook)
        self.assertIn("white-space: pre-wrap", handbook)
        self.assertIn("overflow-wrap: anywhere", handbook)
        self.assertIn("max-width: 720px", handbook)
        self.assertNotIn('color="cyan"', handbook)

    def test_build_writes_mapper_package(self):
        build.build()
        package = ROOT / "dist" / "mudlet" / "SavsoulMapper.mpackage"
        self.assertTrue(package.is_file())
        xml = (ROOT.parent / "tools" / "mudlet" / "SavsoulMapper.xml").read_bytes()
        version = json.loads((ROOT.parent / "data" / "mudlet.json").read_text(encoding="utf-8-sig"))["gui_version"]
        with zipfile.ZipFile(package) as archive:
            self.assertEqual(archive.namelist(), ["SavsoulMapper.xml", "config.lua"])
            self.assertEqual(archive.read("SavsoulMapper.xml"), xml)
            config = archive.read("config.lua").decode("utf-8")
        self.assertIn('mpackage = "SavsoulMapper"', config)
        self.assertIn('version = "%s"' % version, config)
        first = package.read_bytes()
        build.build()
        self.assertEqual(package.read_bytes(), first)
        with zipfile.ZipFile(package) as archive:
            self.assertEqual(archive.namelist(), ["SavsoulMapper.xml", "config.lua"])
            for info in archive.infolist():
                self.assertEqual(info.create_system, 3)
                self.assertEqual(info.date_time, (2026, 1, 1, 0, 0, 0))
        self._assert_no_temp(package)

    def _mapper_root(self, xml, version="1"):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        root = Path(temp.name)
        (root / "tools" / "mudlet").mkdir(parents=True)
        (root / "data").mkdir()
        (root / "tools" / "mudlet" / "SavsoulMapper.xml").write_bytes(xml)
        (root / "data" / "mudlet.json").write_text(
            json.dumps({"gui_version": version}), encoding="utf-8")
        return root

    def _assert_no_temp(self, output):
        leftovers = [p.name for p in output.parent.iterdir() if p.name.startswith(".mpackage-")]
        self.assertEqual(leftovers, [])

    def test_build_package_rejects_invalid_xml(self):
        xml_ok = (ROOT.parent / "tools" / "mudlet" / "SavsoulMapper.xml").read_bytes()
        for xml in (b"<NotAPackage/>", b"<MudletPackage", xml_ok.replace(b"MudletPackage", b"OtherRoot", 1)):
            with self.subTest(xml=xml[:40]):
                root = self._mapper_root(xml)
                output = root / "out" / "SavsoulMapper.mpackage"
                output.parent.mkdir(parents=True)
                with self.assertRaises((ValueError, ET.ParseError)):
                    build_package.build(root, output)
                self.assertFalse(output.exists())
                self._assert_no_temp(output)

    def test_build_package_rejects_invalid_gui_version(self):
        xml = (ROOT.parent / "tools" / "mudlet" / "SavsoulMapper.xml").read_bytes()
        for version in ('1"2', "1\n2"):
            with self.subTest(version=version):
                root = self._mapper_root(xml, version)
                output = root / "out" / "SavsoulMapper.mpackage"
                output.parent.mkdir(parents=True)
                with self.assertRaises(ValueError):
                    build_package.build(root, output)
                self.assertFalse(output.exists())
                self._assert_no_temp(output)

    def test_build_package_cleans_temp_when_replace_fails(self):
        xml = (ROOT.parent / "tools" / "mudlet" / "SavsoulMapper.xml").read_bytes()
        root = self._mapper_root(xml)
        output = root / "out" / "SavsoulMapper.mpackage"
        output.parent.mkdir(parents=True)
        with patch.object(build_package.os, "replace", side_effect=OSError("replace failed")):
            with self.assertRaises(OSError):
                build_package.build(root, output)
        self.assertFalse(output.exists())
        self._assert_no_temp(output)


if __name__ == "__main__":
    unittest.main()
