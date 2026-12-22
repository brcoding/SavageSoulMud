"""Build a deterministic Mudlet mapper package."""
import argparse
import json
import os
import re
import tempfile
import xml.etree.ElementTree as ET
import zipfile
from pathlib import Path

PACKAGE_NAME = "SavsoulMapper"
FIXED_ZIP_TIME = (2026, 1, 1, 0, 0, 0)


def build(root, output):
    root, output = Path(root), Path(output)
    xml_bytes = (root / "tools/mudlet/SavsoulMapper.xml").read_bytes()
    if ET.fromstring(xml_bytes).tag != "MudletPackage":
        raise ValueError("Expected MudletPackage")
    settings = json.loads((root / "data/mudlet.json").read_text(encoding="utf-8-sig"))
    version = settings.get("gui_version", "1")
    if not isinstance(version, str) or not re.fullmatch(r"[A-Za-z0-9._+-]+", version):
        raise ValueError("Invalid gui_version")
    config_bytes = (
        'mpackage = "SavsoulMapper"\n'
        'author = "The Savage Soul"\n'
        'title = "The Savage Soul Mapper"\n'
        'description = "Follows GMCP Room.Info for the Savage Soul Mudlet map."\n'
        'version = "%s"\n' % version
    ).encode("utf-8")
    output.parent.mkdir(parents=True, exist_ok=True)
    fd, pending = tempfile.mkstemp(prefix=".mpackage-", dir=output.parent)
    try:
        with os.fdopen(fd, "wb") as raw:
            with zipfile.ZipFile(raw, "w", compression=zipfile.ZIP_DEFLATED) as archive:
                for name, data in (("SavsoulMapper.xml", xml_bytes), ("config.lua", config_bytes)):
                    info = zipfile.ZipInfo(name, date_time=FIXED_ZIP_TIME)
                    info.compress_type = zipfile.ZIP_DEFLATED
                    info.create_system = 3
                    info.external_attr = 0o644 << 16
                    archive.writestr(info, data)
            raw.flush()
            os.fsync(raw.fileno())
        os.chmod(pending, 0o644)
        os.replace(pending, output)
    finally:
        if os.path.exists(pending):
            os.unlink(pending)
    return output


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--root", type=Path, default=Path(__file__).resolve().parents[2])
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    build(args.root, args.output)


if __name__ == "__main__":
    main()
