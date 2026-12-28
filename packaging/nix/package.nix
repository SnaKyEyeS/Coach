# Coach as an installable application for Linux (docs/install.md): `coach`, the launcher,
# with the background program and the command line beside it, the interface as an export
# of Godot, the worlds, the starter workouts, a desktop entry and the licences. Three parts, so that a change to
# the interface does not build the Rust again.
{
  lib,
  stdenv,
  stdenvNoCC,
  rustPlatform,
  pkg-config,
  cargo-about,
  autoPatchelfHook,
  bash,
  coreutils,
  gnused,
  godot_4,
  godot_4-export-templates-bin,
  dbus,
  udev,
  alsa-lib,
  libpulseaudio,
  libGL,
  vulkan-loader,
  libx11,
  libxcursor,
  libxext,
  libxfixes,
  libxi,
  libxinerama,
  libxrandr,
  libxrender,
  libxkbcommon,
  wayland,
  libdecor,
  fontconfig,
}:

let
  fs = lib.fileset;
  root = ../..;
  version = (lib.importTOML (root + "/Cargo.toml")).workspace.package.version;

  # The background program and the command line. The tests are the gate's (./check).
  host = rustPlatform.buildRustPackage {
    pname = "coach-host";
    inherit version;
    # Without .cargo/config.toml, whose linker is for the dev shell.
    src = fs.toSource {
      inherit root;
      fileset = fs.unions [
        (root + "/Cargo.toml")
        (root + "/Cargo.lock")
        # Compiled into the program, for the example data it can fill itself with.
        (root + "/examples/plans/ronde-van-vlaanderen.json")
        (root + "/crates")
        # What the list of the crates' licences is made with.
        ../macos/about.toml
        ../macos/licenses.hbs
        ../macos/crate-dirs.hbs
        ../macos/licenses.sh
      ];
    };
    cargoLock.lockFile = root + "/Cargo.lock";
    cargoBuildFlags = [
      "-p"
      "coach-host"
      "-p"
      "coach-cli"
    ];
    doCheck = false;
    nativeBuildInputs = [
      pkg-config
      cargo-about
    ];
    # For Bluetooth.
    buildInputs = [ dbus ];
    # The hook of nixpkgs asks for the system's libraries. Ours are built in, at the
    # versions of Cargo.lock, as in the dev shell.
    preBuild = ''
      unset AWS_LC_SYS_USE_SYSTEM LIBSQLITE3_SYS_USE_PKG_CONFIG
    '';
    postInstall = ''
      mv $out/bin/coach $out/bin/coach-cli
      bash packaging/macos/licenses.sh $out/licenses.txt \
        --target ${stdenv.hostPlatform.rust.rustcTarget} --workspace
    '';
  };

  # What Godot's template opens as it runs: none of it is named in the program.
  openedByGodot = map lib.getLib [
    alsa-lib
    dbus
    fontconfig
    libGL
    libdecor
    libpulseaudio
    libx11
    libxcursor
    libxext
    libxfixes
    libxi
    libxinerama
    libxkbcommon
    libxrandr
    libxrender
    udev
    vulkan-loader
    wayland
  ];

  # The interface with the worlds, from godot/ without its tests.
  interface = stdenv.mkDerivation {
    pname = "coach-interface";
    inherit version;
    src = fs.toSource {
      inherit root;
      fileset = fs.unions [
        # Without what only serves to work on the worlds.
        (fs.difference (root + "/godot") (
          fs.unions [
            (root + "/godot/world/harness")
            (root + "/godot/world/tools")
          ]
        ))
        ./export_presets.cfg
      ];
    };
    nativeBuildInputs = [
      godot_4
      autoPatchelfHook
    ];
    buildInputs = [ (lib.getLib stdenv.cc.cc) ];
    runtimeDependencies = openedByGodot;

    buildPhase = ''
      runHook preBuild
      export HOME=$TMPDIR/home
      mkdir -p "$HOME/.local/share/godot" app
      ln -s ${godot_4-export-templates-bin}/share/godot/export_templates \
        "$HOME/.local/share/godot/export_templates"

      # A copy without links, with what only the package needs.
      cp -rL godot project
      cp packaging/nix/export_presets.cfg project/

      # It says what went wrong and ends well all the same.
      run() {
        timeout 600 godot --headless --path project "$@" 2>&1 | tee log
        if grep -qE 'SCRIPT ERROR|Parse Error|^ERROR:' log; then
          echo "godot reported errors" >&2
          exit 1
        fi
      }
      run --import
      run --export-release Linux "$PWD/app/coach-interface"
      [ -s app/coach-interface.pck ]
      runHook postBuild
    '';
    installPhase = ''
      runHook preInstall
      install -Dm755 -t $out app/coach-interface
      install -Dm644 -t $out app/coach-interface.pck
      runHook postInstall
    '';
    # The template comes stripped, and Godot looks for its package beside the program.
    dontStrip = true;
  };
in
stdenvNoCC.mkDerivation {
  pname = "coach";
  inherit version;
  src = fs.toSource {
    inherit root;
    fileset = fs.unions [
      ./coach.sh
      ../launch.sh
      ../coach.desktop
      ../icons
      (root + "/godot/ui/design/logo/logo.svg")
      (root + "/godot/ui/fonts/OFL.txt")
      (root + "/godot/world/worlds")
      (root + "/examples/workouts")
      (root + "/LICENSE")
    ];
  };
  dontBuild = true;
  # The programs are as the parts made them.
  dontStrip = true;
  dontPatchELF = true;
  # For the shebang of the launcher.
  buildInputs = [ bash ];

  installPhase = ''
    runHook preInstall

    # Copies, not links: the background program finds the worlds from where it is.
    install -Dm755 -t $out/bin ${host}/bin/coach-host ${host}/bin/coach-cli

    install -Dm644 -t $out/libexec/coach packaging/launch.sh
    substitute packaging/nix/coach.sh $out/bin/coach \
      --replace-fail @bash@ ${lib.getExe bash} \
      --replace-fail @tools@ ${
        lib.makeBinPath [
          coreutils
          gnused
        ]
      } \
      --replace-fail @interface@ ${interface}/coach-interface \
      --replace-fail @out@ $out
    chmod 755 $out/bin/coach

    # The background program reads the roads of the worlds, not the interface's package.
    for world in godot/world/worlds/*/; do
      install -Dm644 -t "$out/share/coach/worlds/$(basename "$world")" "$world"/*.json
    done
    # And the workouts an empty library is given.
    install -Dm644 -t $out/share/coach/workouts examples/workouts/*.json

    for png in packaging/icons/coach-*.png; do
      side="''${png##*-}"
      side="''${side%.png}"
      install -Dm644 "$png" "$out/share/icons/hicolor/''${side}x''${side}/apps/coach.png"
    done
    install -Dm644 godot/ui/design/logo/logo.svg $out/share/icons/hicolor/scalable/apps/coach.svg
    mkdir -p $out/share/applications
    substitute packaging/coach.desktop $out/share/applications/coach.desktop \
      --replace-fail @LAUNCHER@ $out/bin/coach

    # As the Mac package ships them.
    licenses=$out/share/doc/coach/licenses
    install -Dm644 LICENSE $licenses/Coach.txt
    install -m644 godot/ui/fonts/OFL.txt $licenses/IBM-Plex-OFL.txt
    cat ${godot_4.src}/LICENSE.txt ${godot_4.src}/COPYRIGHT.txt > $licenses/Godot.txt
    install -m644 ${host}/licenses.txt $licenses/Rust-crates.txt

    runHook postInstall
  '';

  passthru = { inherit host interface; };
  meta = {
    description = "Indoor cycling trainer app";
    mainProgram = "coach";
    license = lib.licenses.mit;
    platforms = [ "x86_64-linux" ];
  };
}
