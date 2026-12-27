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
          # D-Bus is for Bluetooth. The others were added for early prototypes, since removed,
          # that opened them at run time (dlopen); whether anything still needs them on
          # LD_LIBRARY_PATH has not been checked. A Mac has its own Bluetooth and graphics.
          runtimeLibs = lib.optionals isLinux (with pkgs; [
            wayland
            vulkan-loader
            libxkbcommon
            libxcb
            libx11
            fontconfig
            freetype
            libglvnd
            dbus
          ]);
        in
        {
          default = pkgs.mkShell ({
            nativeBuildInputs = [
              rust.cargo
              rust.rustc
              rust.clippy
              rust.rustfmt
              pkgs.rust-analyzer
              pkgs.pkg-config
            ]
            # The linker of .cargo/config.toml, which is for Linux.
            ++ lib.optionals isLinux [ pkgs.mold pkgs.clang ];
            buildInputs = runtimeLibs
              ++ lib.optionals isLinux [ pkgs.openssl ]
              # Rust's standard library links with it there.
              ++ lib.optionals (!isLinux) [ pkgs.libiconv ];
            RUST_SRC_PATH = "${rust.rustPlatform.rustLibSrc}";
          } // lib.optionalAttrs isLinux {
            LD_LIBRARY_PATH = lib.makeLibraryPath runtimeLibs;
          });
        });
    };
}
