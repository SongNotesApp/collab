# SongNotes collab from the GitHub release tarball (prebuilt, no Rust), patched for Nix.
# `desktop = true` keeps the desktop entry and icons; `false` is the standalone form with only bin/songnotes-collab.
{ lib, stdenv, fetchurl, autoPatchelfHook, makeWrapper
, libxkbcommon, libxcb, libX11, wayland, vulkan-loader, fontconfig, freetype, zlib, alsa-lib, pipewire, desktop ? true }:

let
  release = lib.importJSON ./release.json;
  src = release.${stdenv.hostPlatform.system} or (throw "songnotes-collab: no release for ${stdenv.hostPlatform.system}");
in
stdenv.mkDerivation {
  pname = if desktop then "songnotes-collab" else "songnotes-collab-standalone";
  inherit (release) version;

  src = fetchurl { inherit (src) url sha256; };

  nativeBuildInputs = [ autoPatchelfHook makeWrapper ];
  buildInputs = [ libxkbcommon libxcb libX11 wayland fontconfig freetype zlib alsa-lib pipewire stdenv.cc.cc.lib ];

  dontConfigure = true;
  dontBuild = true;

  installPhase = ''
    runHook preInstall
    install -Dm755 bin/songnotes-collab $out/bin/songnotes-collab
    install -Dm644 LICENSE $out/share/licenses/songnotes-collab/LICENSE
  '' + lib.optionalString desktop ''
    cp -a share/applications share/icons $out/share/
  '' + ''
    runHook postInstall
  '';

  # GPUI loads Vulkan, Wayland and xkbcommon at run time (dlopen).
  postFixup = ''
    wrapProgram $out/bin/songnotes-collab --prefix LD_LIBRARY_PATH : ${lib.makeLibraryPath [ vulkan-loader wayland libxkbcommon libX11 libxcb ]}
  '';

  meta = {
    description = "Run SongNotes sessions: share links, people, roles and talkback, desktop app";
    homepage = "https://songnotes.weirdbrains.com";
    license = lib.licenses.bsd3;
    platforms = [ "x86_64-linux" ];
    mainProgram = "songnotes-collab";
    sourceProvenance = [ lib.sourceTypes.binaryNativeCode ];
  };
}
