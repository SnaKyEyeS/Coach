{
  description = "Coach: native indoor-cycling trainer app";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";

  outputs = { self, nixpkgs }:
    let
      system = "x86_64-linux";
      pkgs = nixpkgs.legacyPackages.${system};
      # gpui 0.3.0 needs Rust 1.100 (`str::trim_prefix`); nixpkgs' default is older.
      rust = pkgs.rust_1_100.packages.stable;
      # Libraries GPUI opens at run time (dlopen), so they must be on LD_LIBRARY_PATH.
      runtimeLibs = with pkgs; [
        wayland
        vulkan-loader
        libxkbcommon
        libxcb
        libx11
        fontconfig
        freetype
        libglvnd
        dbus
      ];
    in
    {
      # For a friend with a Mac, built here: `nix build .#macos` (packaging/macos/README.md).
      packages.${system}.macos = pkgs.callPackage ./packaging/macos {
        darwin = nixpkgs.legacyPackages.aarch64-darwin;
      };

      devShells.${system}.default = pkgs.mkShell {
        nativeBuildInputs = with pkgs; [
          rust.cargo
          rust.rustc
          rust.clippy
          rust.rustfmt
          rust-analyzer
          pkg-config
          mold
          clang
        ];
        buildInputs = runtimeLibs ++ (with pkgs; [ openssl ]);
        LD_LIBRARY_PATH = pkgs.lib.makeLibraryPath runtimeLibs;
        RUST_SRC_PATH = "${rust.rustPlatform.rustLibSrc}";
      };
    };
}
