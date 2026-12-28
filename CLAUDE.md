# CLAUDE.md

The rules for any coding agent in this repository, whoever it works for. What is about one
contributor and his computer is in `CLAUDE.local.md`, which git ignores.

**Read first:** `docs/contributing.md` and `docs/decisions.md`. Then `docs/architecture.md`,
and `docs/load-safety.md` before anything that can change what a trainer is told.

## What this is

A personal project, private use only: a native indoor-cycling trainer app to replace Zwift /
Rouvy / the Wahoo app, with training planned by a Claude coach.

## Roles

The **owner** decides the product: what the app does, where data lives, what gets published,
and every outward-facing action. Ask; never assume. Each contributor's agent does the
engineering and **records** it in `docs/decisions.md`, with date and author.

## Design principles

- Quality target set by the owner: clean, maintainable, bug-free, easily extensible.
  Refactor to keep it so.
- General, not tied to any hardware: model devices by capability (power source, heart-rate
  source, controllable trainer, ...) and platforms by a common sync interface, so other
  trainers, sensors, head units and platforms can be added.
- Use existing standards wherever one exists (Bluetooth FTMS, Cycling Power, Heart Rate,
  Environmental Sensing; FIT files; standard workout formats); keep vendor specifics in
  small separate adapters.
- No tricks: model the real thing where it belongs, and say openly what is an approximation.

## Requirements of the product

- A nice native interface (not a daemon serving a web page); no real-world road video.
- 100 % a graphical interface: nothing a rider does may require a terminal. The CLI is a
  development and test harness only.
- Plans are data, never code. New plans are designed with Claude through the app's own MCP
  server, which must work with a Claude subscription (no API key). The example plan is one
  example.
- A rider profile (weight, height, FTP, max and threshold heart rate, ...) editable in the
  app; the app proposes updates from measured values and never applies them silently.
- Power matching works from the pedals' power; the trainer's reported power is not trusted.
- Live monitoring: heart rate, power, temperature (nice to have), speed, climbed metres.
- ERG mode, free rides with virtual gears, routes and worlds, FTP tests, races.
- The power reference is switchable between pedals and trainer, pedals by default, and one
  can drive the other's target.
- The app works on its own, with its data on the rider's computer. intervals.icu is the
  synchronisation point, not the source of truth: nothing there is replaced or deleted
  without the rider settling it. Strava is for publishing only, when the rider wants to.
- The app is in beta: no effort goes into backward compatibility or upgrade paths. Recorded
  rides are the rider's: nothing deletes them on purpose.

## Design direction

- A Rust core and a Godot 4 interface, as two processes (`docs/architecture.md`).
- The interface draws; it computes no domain numbers. A ride must survive a crash of the
  interface.
- The FIT files that the app records are kept locally as well as uploaded.
- A spike (a trial to answer one question) is a stand-alone project in `spikes/`, not part
  of the workspace. It is removed once its answer is recorded: git keeps it.

## Working rules

- `./check` is the gate. It must pass before anything lands on `develop`.
- `develop` is the one truth: verified work only, never force-pushed, never rewritten. Work
  on a branch; small commits at verified checkpoints; a pull request into `develop`.
- **The load rule**: a change to what a trainer is told is reviewed independently of its
  author before it reaches anybody's bike (`docs/contributing.md`).
- Never run `./coach` without `--demo`, nor anything else on a rider's real data or
  devices. A test never writes to a real data directory.
- No personal data, device addresses, ride files or keys in the repository.
- Cap build parallelism (`cargo -j 2`, `COACH_JOBS`): heavy parallel builds have crashed a
  development laptop.
- Agents have no Bluetooth hardware in the loop: device code needs a simulated-device layer
  and recorded-session replay. Mark every claim that was not checked as unverified.
- On Linux, dependencies come from the flake's dev shell; on a Mac, see
  `docs/contributing.md`.
- No AI-attribution lines in commits or pull requests.
