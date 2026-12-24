# Coach

A native indoor-cycling trainer app with Claude as the coach, for private use.

- `./coach --demo` opens it on example data with simulated devices, in a throwaway
  directory removed on exit. The coach is your real Claude Code (your
  subscription) if it is signed in.
- `./coach` opens it on your own data (`~/.local/share/coach/`) with your
  Bluetooth devices.
- `nix build .#macos` makes a zip with the app for somebody with a Mac
  (`packaging/macos/README.md`).

Notes and decisions are in `.plans/` (start with `decisions.md`); how the
interface is built is in `godot/README.md`.
