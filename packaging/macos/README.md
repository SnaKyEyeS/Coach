# Coach for macOS

```sh
nix build .#macos --cores 2        # result/Coach-macos-arm64.zip: Coach.app, README.txt, LICENSES/
```

Built on Linux, no Mac needed; about a quarter of an hour the first time. Send the zip as it is.
Neither `./coach` nor the development shell builds or fetches any of this.

- **For:** Macs with Apple Silicon, macOS 14 or later. nixpkgs has nothing for Intel any
  more.
- **How:** clang and lld with Apple's SDK, and the `aarch64-darwin` standard library of
  the same Rust, all ready-made from the binary cache of the nixpkgs in `flake.lock`; the
  interface is exported with Godot's own macOS template.
- **Signature:** ad hoc, not notarized (that needs a paid Apple developer account). The
  receiver allows it once in System Settings, as `README.txt` explains.

## The licences

`LICENSES/` in the zip, beside `README.txt`:

| File | Of |
|---|---|
| `Coach.txt` | Coach (MIT), the repository's `LICENSE` |
| `IBM-Plex-OFL.txt` | the fonts in the interface |
| `Godot.txt` | the engine and what it is built from: Godot's `LICENSE.txt` and `COPYRIGHT.txt` |
| `Rust-crates.txt` | the crates in `coach-host` (`licenses.sh`) |

A crate with a licence that `about.toml` does not name stops the build: look at it, then
add it.

## The bundle

| In `Coach.app/Contents` | What |
|---|---|
| `MacOS/Coach` | Godot; what the icon starts. It starts the next one if none runs |
| `MacOS/coach-host` | the background program |
| `Resources/Coach.pck` | the interface with the worlds, from `godot/` without its tests |
| `Resources/worlds/` | the descriptions and roads of the worlds, for the background program |
| `Resources/workouts/` | the starter workouts, which the library is given once |
| `Info.plist` | says why Coach needs Bluetooth: without that macOS ends a program that asks |

## What is different on macOS

| | Linux | macOS |
|---|---|---|
| Data | `~/.local/share/coach` | `~/Library/Application Support/Coach` (`coach-store`, `core_client.gd`) |
| Socket | `$XDG_RUNTIME_DIR/coach` | `run` in the same directory (`coach-host/place.rs`, `core_client.gd`) |
| Awake during a ride | `systemd-inhibit` | `caffeinate`, which cannot hold a closed lid (`coach-session/awake.rs`) |
| Sleep noticed | boot-time clock | monotonic clock against the standard library's (`coach-session/sleep.rs`, `coach-host/watch.rs`) |
| `claude-agent-acp`, without the app's own, looked for in | `PATH`, `~/.local/bin` | also `/opt/homebrew/bin`, `/usr/local/bin` (`coach-chat`) |

A change that breaks the macOS build shows in `nix build .#macos.host`, which compiles the
background program alone. What the exported interface needs besides scenes and scripts has
to be named in `export_presets.cfg` (`include_filter`), or be kept as it is in its
`.import` file, as the fonts are.

## Not tried

The tests run on a Mac on every pull request, and the app has been opened on one. Not known
to be tried there: Bluetooth and its permission, keeping awake, and how fast the worlds are
drawn.
