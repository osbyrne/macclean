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
  version = "0.6.2";
  src = fetchurl {
    url = "https://github.com/osbyrne/macclean/releases/download/v${version}/MacClean-${version}${suffix}.dmg";
    sha256 =
      if intel then
        "27894c9d37eefbc1f12b65b1be1474e931f7a027ecd95602a1b5d26d4ec26369"
      else
        "b4e310fcc478e97a86790f4934a1a669582655e44345b6d3ee1fd80cc02461e0";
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
