"""Pin both published MacClean images after verifying their build checksums."""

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

hashes = []
for suffix in ("-x86_64", ""):
    image = Path(directory) / f"MacClean-{version}{suffix}.dmg"
    with image.open("rb") as stream:
        digest = hashlib.file_digest(stream, "sha256").hexdigest()
    if Path(f"{image}.sha256").read_text().split() != [digest, image.name]:
        sys.exit(f"Checksum mismatch for {image.name}")
    hashes.append(digest)

updated = source.replace(f'version = "{previous}"', f'version = "{version}"')
updated, count = re.subn(
    r'(if intel then\s+")[0-9a-f]{64}("\s+else\s+")[0-9a-f]{64}"',
    lambda m: f'{m[1]}{hashes[0]}{m[2]}{hashes[1]}"',
    updated,
)
if count != 1:
    sys.exit("Unexpected prebuilt.nix hash layout")
pin.write_text(updated)
