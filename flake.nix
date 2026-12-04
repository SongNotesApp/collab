{
  description = "SongNotes collab";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";

  outputs = { self, nixpkgs }:
    let
      systems = [ "x86_64-linux" ];
      forAll = f: nixpkgs.lib.genAttrs systems (system: f nixpkgs.legacyPackages.${system});
    in
    {
      # The prebuilt release (packaging/nix/release.json): `songnotes-collab` with the desktop entry and icons,
      # `songnotes-collab-standalone` with only the binary.
      packages = forAll (pkgs: rec {
        songnotes-collab = pkgs.callPackage ./packaging/nix/package.nix { };
        songnotes-collab-standalone = pkgs.callPackage ./packaging/nix/package.nix { desktop = false; };
        default = songnotes-collab;
      });

      apps = forAll (pkgs: {
        default = {
          type = "app";
          program = "${self.packages.${pkgs.stdenv.hostPlatform.system}.songnotes-collab}/bin/songnotes-collab";
          meta.description = "SongNotes collab, the desktop app";
        };
      });
    };
}
