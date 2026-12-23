{
  lib,
  stdenvNoCC,
  fetchurl,
  _7zz,
}:
let
  intel = stdenvNoCC.hostPlatform.isx86_64;
  suffix = lib.optionalString intel "-x86_64";
in
stdenvNoCC.mkDerivation rec {
  pname = "macclean";
  version = "0.7.0";
  src = fetchurl {
    url = "https://github.com/osbyrne/macclean/releases/download/v${version}/MacClean-${version}${suffix}.dmg";
    sha256 =
      if intel then
        "f3b7aa964c91f580a8f76193ac01c2e33a51a487f95eff9ab19f05b47d513889"
      else
        "75021533cc43f1bd178975a38ecce4f73f5172be475f9626875b729ce65d7b09";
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
    platforms = lib.platforms.darwin;
    license = lib.licenses.mit;
  };
}
