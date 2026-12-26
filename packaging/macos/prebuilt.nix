{
  lib,
  stdenvNoCC,
  fetchurl,
  _7zz,
}:
stdenvNoCC.mkDerivation rec {
  pname = "macclean";
  version = "0.11.0";
  src = fetchurl {
    url = "https://github.com/osbyrne/macclean/releases/download/v${version}/MacClean-${version}.dmg";
    sha256 = "d3af446f0a966e093c8288f92fe4d8b489f589b87d453e3fae93a11afb50d5cb";
  };

  # Release images use APFS. Extract only the signed app, skipping the Applications link.
  unpackPhase = ''
    ${_7zz}/bin/7zz x "$src" MacClean.app
  '';
  # Preserve the release signature and sealed resources.
  dontFixup = true;
  installPhase = ''
    mkdir -p "$out/Applications" "$out/bin"
    test -x MacClean.app/Contents/MacOS/MacClean
    cp -R MacClean.app "$out/Applications/"
    ln -s ../Applications/MacClean.app/Contents/MacOS/MacClean "$out/bin/MacClean"
  '';

  meta = {
    mainProgram = "MacClean";
    platforms = [ "aarch64-darwin" ];
    license = lib.licenses.mit;
  };
}
