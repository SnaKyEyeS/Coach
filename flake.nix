{
  description = "Coach: native indoor-cycling trainer app";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";

  outputs = { self, nixpkgs }:
    let
      # Where the app is developed. The dev shell gives the same Rust on each: the one of
      # the lock's nixpkgs, which the public cache has ready with its clippy and rustfmt.
      systems = [ "x86_64-linux" "aarch64-darwin" ];
      forEach = shell: nixpkgs.lib.genAttrs systems (system: shell nixpkgs.legacyPackages.${system});
      linux = nixpkgs.legacyPackages.x86_64-linux;
      coach = linux.callPackage ./packaging/nix/package.nix { };
    in
    {
      # The app, to install (docs/install.md).
      packages.x86_64-linux = {
        default = coach;
        inherit coach;
        # The Mac package, built on Linux: `nix build .#macos` (packaging/macos/README.md).
        macos = linux.callPackage ./packaging/macos {
          darwin = nixpkgs.legacyPackages.aarch64-darwin;
        };
      };
      apps.x86_64-linux.default = {
        type = "app";
        program = nixpkgs.lib.getExe coach;
        meta.description = coach.meta.description;
      };

      devShells = forEach (pkgs:
        let
          inherit (pkgs) lib;
          isLinux = pkgs.stdenv.hostPlatform.isLinux;
          rust = pkgs.rustPackages;
        in
        {
          default = pkgs.mkShell {
            nativeBuildInputs = [
              rust.cargo
              rust.rustc
              rust.clippy
              rust.rustfmt
              pkgs.rust-analyzer
              pkgs.pkg-config
              # The gate: the worlds' path check and the stand-ins of the coach's agent in the tests.
              pkgs.python3
            ]
            # The linker of .cargo/config.toml, which is for Linux.
            ++ lib.optionals isLinux [ pkgs.mold pkgs.clang ];
            buildInputs =
              # For Bluetooth: libdbus-sys (under btleplug) finds it with pkg-config, and the
              # programs carry its path (RUNPATH), so no library path is set. A Mac has its own.
              lib.optionals isLinux [ pkgs.dbus ]
              # Rust's standard library links with it there.
              ++ lib.optionals (!isLinux) [ pkgs.libiconv ];
            RUST_SRC_PATH = "${rust.rustPlatform.rustLibSrc}";
          };
        });
    };
}
