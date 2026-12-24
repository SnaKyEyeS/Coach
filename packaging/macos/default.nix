# Coach for macOS, built on Linux: `nix build .#macos` gives result/Coach-macos-arm64.zip,
# which holds Coach.app and a README. See packaging/macos/README.md.
#
# Nothing is compiled for macOS by Nix itself: the standard library of Rust, Apple's SDK
# and Godot's template come ready-made from the binary cache, of the nixpkgs of the lock.
{
  pkgs, # of this computer
  darwin, # the same nixpkgs for Apple Silicon: only what the cache has is taken from it
}:

let
  inherit (pkgs) lib llvmPackages;
  fs = lib.fileset;
  root = ../..;
  version = (lib.importTOML (root + "/Cargo.toml")).workspace.package.version;
  target = "aarch64-apple-darwin";
  # The oldest macOS that Rust's standard library of nixpkgs runs on.
  oldest = "14.0";

  rust = pkgs.rust_1_100.packages.stable;
  sdk = "${darwin.apple-sdk}/Platforms/MacOSX.platform/Developer/SDKs/MacOSX.sdk";
  # The `libc` crate names it, nothing here calls it, and this SDK leaves it out: an empty
  # one to link with. Every Mac has the real one. (The linker could drop what no symbol is
  # taken from, but then CoreBluetooth too, whose classes are looked up by name.)
  stubs = pkgs.writeTextDir "libiconv.tbd" ''
    --- !tapi-tbd
    tbd-version: 4
    targets: [ arm64-macos ]
    install-name: '/usr/lib/libiconv.2.dylib'
    current-version: 7
    compatibility-version: 7
    ...
  '';
  clang = pkgs.writeShellScript "clang-for-macos" ''
    exec ${llvmPackages.clang-unwrapped}/bin/clang \
      -target arm64-apple-macos${oldest} -isysroot ${sdk} \
      -resource-dir ${lib.getLib llvmPackages.clang-unwrapped}/lib/clang/${lib.versions.major llvmPackages.clang-unwrapped.version} \
      -fuse-ld=lld --ld-path=${llvmPackages.lld}/bin/ld64.lld \
      -L${stubs} -Wno-unused-command-line-argument "$@"
  '';

  # The background program.
  host = pkgs.stdenv.mkDerivation {
    pname = "coach-host-macos";
    inherit version;
    src = fs.toSource {
      inherit root;
      fileset = fs.unions [
        (root + "/Cargo.toml")
        (root + "/Cargo.lock")
        # Compiled into the maker of the example data, which the program does not use.
        (root + "/examples/plans/ronde-van-vlaanderen.json")
        # The retired interface is no part of this.
        (fs.difference (root + "/crates") (root + "/crates/coach-app"))
      ];
    };
    cargoDeps = pkgs.rustPlatform.importCargoLock { lockFile = root + "/Cargo.lock"; };
    nativeBuildInputs = [
      rust.cargo
      rust.rustc
      pkgs.rustPlatform.cargoSetupHook
    ];

    CARGO_BUILD_TARGET = target;
    CARGO_TARGET_AARCH64_APPLE_DARWIN_LINKER = clang;
    # Its own compiler, with the standard library that the same version was built with there.
    CARGO_TARGET_AARCH64_APPLE_DARWIN_RUSTFLAGS = "--sysroot ${darwin.rust_1_100.packages.stable.rustc-unwrapped}";
    CC_aarch64_apple_darwin = clang;
    AR_aarch64_apple_darwin = "${llvmPackages.llvm}/bin/llvm-ar";
    MACOSX_DEPLOYMENT_TARGET = oldest;
    SDKROOT = sdk;

    # Few jobs: heavy builds have crashed the laptop this is built on.
    buildPhase = ''
      runHook preBuild
      # The hook of nixpkgs asks for the system's libraries. Ours are built in.
      unset AWS_LC_SYS_USE_SYSTEM LIBSQLITE3_SYS_USE_PKG_CONFIG
      jobs=$(( NIX_BUILD_CORES < 4 ? NIX_BUILD_CORES : 4 ))
      cargo build --offline --release -j "$jobs" -p coach-host
      runHook postBuild
    '';
    # `build` is the name that build.rs gave it: the interface wants a host of its own.
    installPhase = ''
      runHook preInstall
      install -Dm755 -t $out/bin target/${target}/release/coach-host
      grep -rhI '^cargo::rustc-env=COACH_BUILD=' target/${target}/release/build |
        sort -u | cut -d= -f3 > $out/build
      [ "$(wc -w < $out/build)" = 1 ]
      runHook postInstall
    '';
    # Those of Linux do not know the file format.
    dontStrip = true;
    dontPatchELF = true;
  };

  templates = "${pkgs.godot_4-export-templates-bin}/share/godot/export_templates";
in
pkgs.stdenvNoCC.mkDerivation {
  pname = "coach-macos";
  inherit version;
  src = fs.toSource {
    inherit root;
    fileset = fs.unions [
      (root + "/godot")
      # What godot/world links to.
      (root + "/spikes/world-godot/core")
      (root + "/spikes/world-godot/kits")
      (root + "/spikes/world-godot/worlds")
      (root + "/spikes/world-godot/world_view.tscn")
      ./export_presets.cfg
      ./README.txt
    ];
  };
  nativeBuildInputs = [
    pkgs.godot_4
    pkgs.rcodesign
    pkgs.zip
    pkgs.unzip
    llvmPackages.llvm
  ];

  buildPhase = ''
    runHook preBuild
    export HOME=$TMPDIR/home
    mkdir -p "$HOME/.local/share/godot" app
    ln -s ${templates} "$HOME/.local/share/godot/export_templates"

    # A copy without links, with what only the package needs.
    cp -rL godot project
    sed 's/@version@/${version}/' packaging/macos/export_presets.cfg > project/export_presets.cfg
    cat >> project/project.godot <<END

    [coach]
    build="$(cat ${host}/build)"

    [rendering]
    ; Godot asks for it on Apple Silicon.
    textures/vram_compression/import_etc2_astc=true
    END

    # It says what went wrong and ends well all the same.
    run() {
      timeout 600 godot --headless --path project "$@" 2>&1 | tee log
      if grep -qE 'SCRIPT ERROR|Parse Error|^ERROR:' log; then
        echo "godot reported errors" >&2
        exit 1
      fi
    }
    run --import
    run --export-release macOS "$PWD/app/godot.zip"
    unzip -q app/godot.zip -d app
    rm app/godot.zip

    contents=app/Coach.app/Contents
    # Apple Silicon only, as the background program is: an Intel Mac then says so itself.
    llvm-lipo -thin arm64 "$contents/MacOS/Coach" -output thin
    mv thin "$contents/MacOS/Coach"
    chmod 755 "$contents/MacOS/Coach"
    install -m755 ${host}/bin/coach-host "$contents/MacOS/"
    # The background program reads the roads of the worlds, not the interface's package.
    for world in spikes/world-godot/worlds/*/; do
      install -Dm644 -t "$contents/Resources/worlds/$(basename "$world")" "$world"/*.json
    done

    # Ad hoc: macOS runs no unsigned program on Apple Silicon.
    rcodesign sign app/Coach.app
    runHook postBuild
  '';

  doCheck = true;
  checkPhase = ''
    runHook preCheck
    for program in Coach coach-host; do
      file=$contents/MacOS/$program
      [ "$(llvm-lipo -archs "$file" | tr -d ' ')" = arm64 ] || {
        echo "$program is not for Apple Silicon alone" >&2
        exit 1
      }
      if llvm-otool -L "$file" | tail -n +2 | grep -vE '^\s*(/usr/lib/|/System/Library/)'; then
        echo "$program loads a library that a Mac does not have" >&2
        exit 1
      fi
      rcodesign print-signature-info "$file" | grep -q ADHOC || {
        echo "$program is not signed" >&2
        exit 1
      }
      # It misses a certificate, which an ad hoc signature has not; anything else is wrong.
      if rcodesign verify "$file" 2>&1 |
        grep -vE 'known to be buggy|^CMS error: missing further values|^Error: problems reported'; then
        echo "$program is not signed well" >&2
        exit 1
      fi
    done
    llvm-otool -L "$contents/MacOS/coach-host" | grep CoreBluetooth.framework
    # Without it macOS ends the program at its first use of Bluetooth.
    grep -A1 NSBluetoothAlwaysUsageDescription "$contents/Info.plist"
    runHook postCheck
  '';

  installPhase = ''
    runHook preInstall
    mkdir -p $out
    cp packaging/macos/README.txt app/
    find app -exec touch -hd @315532800 {} +
    (cd app && zip -qrXy $out/Coach-macos-arm64.zip README.txt Coach.app)
    runHook postInstall
  '';
  dontFixup = true;

  passthru = { inherit host; };
  meta = {
    description = "Coach for Macs with Apple Silicon, to be sent to somebody";
    platforms = [ "x86_64-linux" ];
  };
}
