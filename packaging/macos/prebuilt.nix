{
  lib,
  stdenvNoCC,
  fetchurl,
  _7zz,
}:
stdenvNoCC.mkDerivation rec {
  pname = "macclean";
  version = "0.9.0";
  src = fetchurl {
    url = "https://github.com/osbyrne/macclean/releases/download/v${version}/MacClean-${version}.dmg";
    sha256 = "afe1b73e5f925324e1d095c05158fd21aead9801b8b2ef441cad4e0f76196117";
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
