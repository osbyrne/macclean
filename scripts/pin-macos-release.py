"""Pin the published Apple Silicon MacClean image after verifying its build checksum."""

import hashlib
import re
import sys
from pathlib import Path

tag, directory = sys.argv[1:]
if not re.fullmatch(r"v\d+\.\d+\.\d+", tag):
    sys.exit("Expected a stable vX.Y.Z release")
version = tag[1:]
pin = Path("packaging/macos/prebuilt.nix")
source = pin.read_text()
previous, = re.findall(r'  version = "(\d+\.\d+\.\d+)";', source)
if tuple(map(int, previous.split("."))) > tuple(map(int, version.split("."))):
    sys.exit("Refusing to downgrade the prebuilt release")

image = Path(directory) / f"MacClean-{version}.dmg"
with image.open("rb") as stream:
    digest = hashlib.file_digest(stream, "sha256").hexdigest()
if Path(f"{image}.sha256").read_text().split() != [digest, image.name]:
    sys.exit(f"Checksum mismatch for {image.name}")

updated = source.replace(f'version = "{previous}"', f'version = "{version}"')
updated, count = re.subn(
    r'(sha256 = ")[0-9a-f]{64}(")',
    lambda m: f'{m[1]}{digest}{m[2]}',
    updated,
)
if count != 1:
    sys.exit("Unexpected prebuilt.nix hash layout")
pin.write_text(updated)
