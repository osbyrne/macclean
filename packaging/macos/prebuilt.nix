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
  version = "0.6.1";
  src = fetchurl {
    url = "https://github.com/osbyrne/macclean/releases/download/v${version}/MacClean-${version}${suffix}.dmg";
    sha256 =
      if intel then
        "531ba661e33fe9d06df98f9417e9f334714ae0b258b6a3e7535cccac50a8c5e1"
      else
        "add329ad500d57851c38d0b1fb4cc2481e702d4e8f20f7e4c4c2df08380858cf";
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
