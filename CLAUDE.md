# CLAUDE.md

## What this is

A personal project, private use only: a native indoor-cycling trainer app to replace Zwift / Rouvy / the Wahoo app, with training planned by a Claude coach. It is unrelated to the PhD work in `~/Documents/PhD`; keep the two apart (no shared memory, no shared conventions unless stated here).

## Status

Core, host, coach and the Godot interface are built. On 2026-12-24 the owner rode on his own devices (trainer, pedals, heart-rate strap, both Zwift Click pods over Bluetooth): a workout with power matching from the pedals, and free rides with virtual gears. Since then, landed on `develop` and not yet ridden or seen on his screen: the gears for any bicycle (12-speed default), the Strava post, the import of several files, the worlds' maps, the Free ride page, the road's load with a shelter from the wind (the ground for races), power matching's alarm, one bound on a rising load for both kinds of gears (a calculated wheel for a rider who surges, a told speed counted when it can be true, the trainer's figures as a fact of the trainer), the race simulator in `coach-core`, the Race page and the ride of a race on a level road (the ride screen shows nothing of the race yet; races with climbs are refused at Start), one rule for Escape in a text field, both FTP tests rideable with their own page and result page, the ride summary with how it felt (intervals.icu's scale, 1 best), the plan page with its weeks, a ride that is on intervals.icu already known and not sent again. His history was imported into his data on his word; nothing has been written to intervals.icu by the app itself yet (rides were uploaded by hand on his request). He is away until about 2026-12-31. **Known on `develop` (decisions 576 to 596): the load coming back all at once is cured and reviewed for a pause, a trainer that reconnects, soft pedalling down a descent and another app that held the trainer (`f94613c`, 2026-12-25, in simulation only). Still open, and the reason races with climbs are refused at Start: with virtual gears, all sensors silent for a few seconds as a descent ends; single large orders in whole hilly races not traced; climbs that reach the legs late; on a trainer that never tells its speed a first cadence of 50 rpm in a hard gear.** Work in progress on side branches: the test matrix for the load and the climbs at the road's pace (`virtual-gears`), the race in the worlds with its screen, riders and road width (`race-next`; the session `coach-bots` was deleted by the owner on 2026-12-25 and its work is the main session's), White Rim Road's cliffs and river and the worlds' own checks (`world-white-rim`, frame times not measured). A friend of the owner (macOS, his own trainer) may join with his own Claude: everything in flight is tied up first, then collaboration rules. `coach-core` is built at opt-level 2 in dev (see `Cargo.toml`). **Read `.plans/decisions.md` before doing anything**: it holds the current status, every decision with its date and author, the facts that were checked and the open points.

## The `.plans/` folder

Same method as in murphy, by the user's request. It is ignored by git and is where agents leave what the next one needs:

- `decisions.md`: status and the decision log. Append a dated entry for every decision; do not rewrite old ones.
- One file per topic or piece of work, `<topic>[-<date>].md`: status line first, then what the user asked and decided, the design, a progress table, what was verified and how, what was not.
- Mark every claim that was not checked as unverified.

## Roles

The user delegated the architecture: Claude designs it, supervises the work and may use subagents freely. Engineering choices are made and recorded in `.plans/decisions.md`; product choices (what the app does, where data lives, what gets published) and outward-facing actions stay with the user.

## Design principles

- Quality target set by the user: clean, maintainable, bug-free, easily extensible. Refactor to keep it so.
- General, not tied to this hardware: model devices by capability (power source, heart-rate source, controllable trainer, ...) and platforms by a common sync interface, so other trainers, sensors, head units and platforms can be added.
- Use existing standards wherever one exists (Bluetooth FTMS, Cycling Power, Heart Rate, Environmental Sensing; FIT files; standard workout formats); keep vendor specifics in small separate adapters.

## Hardware

- Trainer: Wahoo Kickr Core v2
- Power meter: Favero Assioma pedals
- Heart rate: Polar H10 (the user wrote "HRM10"; H10 is an assumption)
- Head unit for outdoor rides: Bryton Rider S510 (the user's recollection of the model)
- Development machine: Linux laptop (NixOS, NVIDIA GPU). A later iOS/iPadOS port is a possibility, not a commitment.

## Requirements stated by the user

- Nice native interface (not a daemon serving a web page); no "real-world road" video needed.
- The product is 100 % a graphical interface: nothing a rider does may require a terminal. The CLI is a development and test harness only.
- Plans are data, never code: the RVV plan is one example. New plans are designed with Claude through the app's own MCP server, which must work with a Claude subscription (no API key).
- A rider profile (weight, height, FTP, max and threshold HR, ...) editable in the app; the app proposes updates from measured values, never applies them silently.
- Power matching works from the pedals' power; the trainer's reported power is not trusted.
- Live monitoring: heart rate, power, temperature (nice-to-have), speed, climbed metres.
- ERG mode first; free rides and simulated climbs later.
- Power reference switchable between pedals and trainer, pedals by default, one able to drive the other's target.
- The app works on its own, with its data on this computer. intervals.icu is the synchronisation point, not the source of truth (the user, 2026-12-23): rides go up and the calendar can be mirrored there, and nothing there is replaced or deleted without the rider settling it. Strava is for publishing only, when the user wants to publish a ride.
- Beta (the user, 2026-12-24): "no need to ensure backward compatibility or data storage for now: this app is in its beta version." So no effort goes into upgrade paths, old formats kept for older clients, or preserving stored data across versions, until he says otherwise. His recorded rides remain his: nothing deletes them on purpose.
- Installation (the user, 2026-12-24): in the end Coach is installed on his computer through his Nix configuration, the way murphy-viz is. A late step, not to be done before the app's parts have landed.
- Training programmed in the app, with Claude as the coach; goal event is RVV (We Ride Flanders 160 km, 2027-04-03). The training plan is a Claude doc, linked from `.plans/decisions.md`.

## Design direction

- Since 2026-12-24 (decisions in `.plans/decisions.md`; `.plans/architecture.md`, "Version 2"): a Rust core and a Godot 4 interface, as two processes.
  - Core, UI-agnostic crates: `coach-core` (codecs, workout, engine, control, metrics, physics, domain model), `coach-devices` (Bluetooth, simulator, device hub), `coach-record` (journal, FIT), `coach-session` (one ride), `coach-store` (SQLite + ride directories), `coach-sync` (formats, imports, intervals.icu), `coach-app-core` (the application: commands in, state snapshots out), the MCP server and the coach chat. A host process owns them and serves the interface over a local socket.
  - Interface and virtual worlds: one Godot 4 window. It draws; it computes no domain numbers. A ride must survive a crash of the interface.
  - `coach-cli` is a development harness and another client of the same core. The earlier GPUI front end was removed on 2026-12-25 and is in git's history.
- The FIT files the app records are kept locally as well as uploaded.
- Spikes live in `spikes/` (stand-alone projects, not part of the workspace).

## Machine notes

- NixOS: dependencies come from a flake dev shell.
- Heavy parallel builds have crashed this laptop before; cap build parallelism (cargo `-j`), do not use all cores.
- The user tests on the bike; an agent has no Bluetooth hardware in the loop, so device code needs a simulated-device layer and recorded-session replay.
- The main checkout (branch `develop`) is the copy the owner runs with `./coach`, on his real data. Agents never edit, build or run there. Whoever merges into it checks at that very moment that no `coach-host` or interface from it is running (`pgrep -af Documents/Coach/target`), and waits if one is (on 2026-12-24 a merge landed two seconds after he had started the app and left him with a mixed interface). The owner, the same day: "You have priority for development purposes. I'll let you know explicitely when I open it next time!"
- Commits: allowed freely since 2026-12-24 (the user: "Don't hesitate to commit as much as you need"). Work on a branch, small commits at verified checkpoints.
- GitHub: `origin` is `git@github.com:SnaKyEyeS/Coach.git`, private, created by the user on 2026-12-24 for this project: "push/pull to/from is as you want: it's yours to play around with, you can use it as you see fit (including force-pushing, other than on the main "protected" branch that we'll call develop". So: `develop` is the main branch (verified, merged work only; never force-pushed, never rewritten); any other branch may be pushed, force-pushed or deleted. Nothing that is ignored by git goes there (`.plans/`, `.env`, the owner's ride files). Pull requests and anything outside this repository still need asking.
