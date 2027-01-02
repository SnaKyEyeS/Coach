# Installing with Nix

For Linux on x86-64. The repository's flake builds the app as a package; Nix builds it on
your computer (the Rust part takes some minutes the first time), and nothing else has to be
installed. To work on the app instead, see `contributing.md`; for a Mac, the zip
(`packaging/macos/README.md`).

It has the app, `coach`, with an entry in the application menu. Nothing a rider does needs
a terminal once it is installed.

## Three ways

Run it once, nothing kept in your profile:

```sh
nix run github:SnaKyEyeS/Coach/develop              # your own data and devices
nix run github:SnaKyEyeS/Coach/develop -- --demo    # example data, simulated devices
```

Install it in your profile:

```sh
nix profile add github:SnaKyEyeS/Coach/develop      # older Nix: nix profile install
```

As an input of a NixOS or home-manager flake:

```nix
{
  inputs.coach.url = "github:SnaKyEyeS/Coach/develop";

  # and, where `inputs` and `pkgs` are in reach, in NixOS:
  environment.systemPackages = [ inputs.coach.packages.${pkgs.stdenv.hostPlatform.system}.default ];
  # or in home-manager:
  home.packages = [ inputs.coach.packages.${pkgs.stdenv.hostPlatform.system}.default ];
}
```

The package is built with the nixpkgs of the repository's lock, which is what is tested.
`inputs.coach.inputs.nixpkgs.follows = "nixpkgs"` builds it with yours instead; that is not
tested.

## What the system must provide

- **Bluetooth**: BlueZ, which is a service of the system (NixOS:
  `hardware.bluetooth.enable = true;`), and D-Bus.
- **Graphics**: a Vulkan driver (NixOS: `hardware.graphics.enable = true;`), and a Wayland or
  X11 session. The quality of the worlds, in Settings, decides the graphics card: the
  integrated one for Low and Medium, the dedicated one, if there is one, for High.
  `ENGINE="--gpu-index 1" coach` names one instead. A system whose drivers are much newer than
  the nixpkgs of the lock may fail to load them: update Coach, or use `follows`.
- On a Linux that is not NixOS the system's graphics drivers are not found by a Nix program
  without a helper such as nixGL. Not tried.
- **Staying awake during a ride**: `systemd-inhibit`.
- **The coach**: installed from the app (Settings > Coach), which downloads Claude's agent
  into its data folder and signs in with your Claude account. Nothing has to be installed by
  hand, and a Claude Code of yours is neither used nor changed. The app runs without it.
- The download is a program built for common Linux. On NixOS it runs only with a loader for
  such programs (`programs.nix-ld.enable`); without one the card says that it does not run,
  and a `claude-agent-acp` on the `PATH` (nixpkgs has one, with an unfree licence) is used
  instead. The app's own, once it is installed, always goes before one on the `PATH`,
  also when it is damaged: the card then offers "Install", which makes it anew, or on a system
  that no longer runs it removes it, and the one on the `PATH` is used again after "Look
  again". Not tried on a system without the loader.

## Updating and going back

| | Update | Go back |
|---|---|---|
| `nix run` | `nix run --refresh github:SnaKyEyeS/Coach/develop` | name a commit: `github:SnaKyEyeS/Coach/<commit>` |
| Profile | `nix profile upgrade --refresh <name>` (`nix profile list` says the name) | `nix profile rollback` |
| Configuration | `nix flake update coach`, then rebuild | the previous generation, or the previous `flake.lock` |

Close the app before an update. The background program ends by itself half a minute after
the last window has gone; a new one is started with the app. One of an older build that is
still there is replaced, unless it has a ride: then it stays until the ride is over.

The app is in beta and keeps no upgrade paths: an older Coach refuses a database that a
newer one has changed, and leaves it as it is.

## Beside a clone of the repository

The installed `coach` and a clone's `./coach` use the same data
(`~/.local/share/coach/`) and so the same background program. Do not have both open: the
one started later replaces the other's background program if the two were built from
different sources, and says so where it was started (a terminal, or the session's journal);
the older window then says that it is out of date. With a ride on, nothing is replaced.

`packaging/install.sh`, for a clone, writes a menu entry of the same name in
`~/.local/share/applications`, which hides the installed package's one. Remove that file to
start the installed app from the menu.

## What is in the package

| | |
|---|---|
| `bin/coach` | the launcher; `--demo` as `./coach` |
| `bin/coach-host`, `bin/coach-cli` | the background program; the command line, a development tool |
| `share/coach/worlds/` | the descriptions and roads of the worlds, for the background program |
| `share/coach/workouts/` | the starter workouts, which the library is given once |
| `share/applications/`, `share/icons/` | the menu entry and its icon |
| `share/doc/coach/licenses/` | Coach, the fonts, Godot, the Rust crates |

The interface is an export with Godot's own Linux template, as the Mac package's is, in a
store path of its own that the launcher names. Data stay where they are for a clone; the
engine's cache of the generated worlds in `~/.local/share/godot/app_userdata/Coach/`.
