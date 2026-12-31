# Coach

A native indoor-cycling trainer app with Claude as the coach, for private use. A Rust core
and a Godot 4 interface, in two processes. Beta: nothing is kept compatible.

- `./coach --demo` opens it on example data with simulated devices, in a throwaway
  directory removed on exit. The coach is your real Claude Code (your subscription) if it
  is signed in.
- `./coach` opens it on your own data (`~/.local/share/coach/`) with your Bluetooth
  devices. Coding agents never run it like this.
- Installing it on Linux from the flake, without a clone: `docs/install.md`
  (`nix run github:SnaKyEyeS/Coach/develop`).
- `./check` is the gate: tests, lints, format and the interface's tests.
- Building it yourself, on Linux or on a Mac: `docs/contributing.md`, "Set-up".
- `nix build .#macos` makes a zip with the app for a Mac
  (`packaging/macos/README.md`). The app has been opened on a Mac by a second contributor. Bluetooth devices on
  a Mac are unverified.

| To read | |
|---|---|
| `docs/install.md` | Installing the app with Nix |
| `docs/contributing.md` | Set-up, the gate, branches and pull requests, the load rule |
| `docs/architecture.md` | The crates, the processes, and where to add things |
| `docs/decisions.md` | The decisions that stand, and what is open |
| `docs/load-safety.md` | What keeps the trainer's load from coming all at once. Read before riding a new build |
| `docs/protocol.md` | The protocol between the host and its clients |
| `godot/README.md` | How the interface is built |

Agents may keep private working notes in `.plans/`, which git ignores.
