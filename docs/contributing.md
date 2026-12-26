# Contributing

For a person and for that person's coding agent. Read this, then `decisions.md`.

## The project

A native indoor-cycling trainer app for private use: ERG workouts, free rides with virtual
gears, routes and virtual worlds, FTP tests, races against simulated riders, and a coach
that is a Claude model. A Rust core runs in a host process; a Godot 4 interface is its
client (`architecture.md`).

The quality bar, set by the owner: **clean, maintainable, bug-free, easily extensible**.
Refactor to keep it so. In practice:

- **Devices are capabilities** (power, cadence, heart rate, trainer control, ...), not
  brands. A vendor's quirk lives in one small adapter.
- **Standards first**: Bluetooth FTMS, Cycling Power, Heart Rate; FIT; the usual workout
  formats. Platforms sit behind one sync interface.
- **No tricks.** Model the real thing where it belongs. Where something stands in for the
  real effect, say so openly, in the code and in the pull request.
- **The interface draws and computes no domain numbers.** No average, zone, bar height or
  duration is worked out in GDScript.
- **Nothing a rider does needs a terminal.** The command line is a development harness.
- **Plans are data, never code.**

## Set-up

### Linux

Nix with flakes. `nix develop` gives the toolchain: Rust 1.100.0, clippy, rustfmt, mold,
clang and the libraries for Bluetooth and graphics. Godot 4.7.2 is not in the shell:
`godot/engine.sh` takes `$GODOT`, else a Godot 4.7 on the `PATH`, else fetches the one of
the flake's lock.

`.cargo/config.toml` caps the build at 4 jobs and links with mold and clang on x86-64
Linux. `coach-core` is built at opt-level 2 also in dev (see `Cargo.toml`).

### macOS (Apple Silicon)

The flake's dev shell is for x86-64 Linux only; a Mac does without Nix. On GitHub's Mac
runners (Apple Silicon) the workspace builds with these steps and `./check` passes whole
(2026-12-26). **Nothing has been run on a real Mac**: no window, no Bluetooth, no trainer.
Note here what turns out otherwise.

1. **Apple's command-line tools** (git, the C compiler that some crates need, `python3`):

   ```sh
   xcode-select --install
   ```

   If the build asks for CMake, install that too (unverified whether it does).

2. **Rust 1.100.0** (the flake's version), through [rustup](https://rustup.rs):

   ```sh
   rustup toolchain install 1.100.0 --component clippy --component rustfmt
   cd coach && rustup override set 1.100.0     # in your clone
   ```

3. **Godot 4.7.2** (the flake's version), the standard build, not the .NET one, from
   <https://godotengine.org/download/archive/4.7.2-stable/>. Put `Godot.app` in
   `/Applications`. The scripts look, in this order, at `$GODOT`; at `godot4` and `godot`
   on the `PATH` and then at `/Applications/Godot.app`, taking only a 4.7; then at Nix
   (`godot/engine.sh`). Elsewhere, name it:

   ```sh
   export GODOT=/path/to/Godot.app/Contents/MacOS/Godot
   ```

   If macOS refuses to start a downloaded Godot, open it once from the Finder.

4. **Claude Code**, signed in, for the coach. The app finds `claude` on the `PATH`, in
   `~/.local/bin`, `/opt/homebrew/bin` or `/usr/local/bin`. It runs without it.

5. **Try it**, then run the gate:

   ```sh
   ./coach --demo
   ./check
   ```

   The first run builds for some minutes. `./coach` asks for no Nix when `cargo` and Godot
   are found. `timeout` is not needed (the scripts fall back to `perl`).

6. **With your own devices** (`./coach`, by you, never by your agent): macOS asks whether
   the program that started the app may use Bluetooth, here the terminal. Expected,
   unverified; if nothing is found, look in System Settings, Privacy & Security,
   Bluetooth. Read `load-safety.md`, "Before you ride a new build", first.

Where things are on a Mac (`coach-store/src/data_dir.rs`, `coach-host/src/place.rs`):

| What | Where |
|---|---|
| Data | `~/Library/Application Support/Coach` (`$COACH_DATA_DIR`, else `$XDG_DATA_HOME/coach`, if set) |
| Socket and address file | `run` in `~/Library/Application Support/Coach` (`$XDG_RUNTIME_DIR/coach`, if set), also for the demo, whose data is temporary |

Kept awake during a ride by `caffeinate`, which cannot hold a closed lid.

#### What is known to assume Linux

Changed for the Mac, run on Linux only if at all: the Godot lookup and the time limit
(`godot/engine.sh`); in `coach`, the empty list under the Mac's old bash, the demo's
temporary directory and the data path it prints.

Not changed:

- `crates/coach-host/tests/awake.rs` is for Linux only: it stands in for `systemd-inhibit`,
  and on a Mac the host calls `/usr/bin/caffeinate` by its full path. That the whole host
  keeps a Mac awake during a ride is not tested; what it asks of `caffeinate` is
  (`coach-session/src/awake.rs`).
- On a slow machine an interface test may need more than its 30 s: `COACH_TEST_LIMIT=120`.
- `godot/real-tests.sh` and `godot/real-core.sh` use `unshare` to cut the network; a Mac
  has none, so they run with the network. They put a stand-in `claude` first on the
  `PATH`. `real-core.sh` also takes it away for a while, and the app would then find a real
  one in `/opt/homebrew/bin` or `/usr/local/bin`: **do not run `real-core.sh` on a Mac**.
- Development tools only: `godot/ui/dev/slot_test.sh` (`date +%s.%N`),
  `godot/ui/tests/worlds_exit.sh` (`timeout`), `godot/ui/dev/measure.gd` and
  `godot/core/tests/measure.gd` (`/proc`), and `--gpu-index 0` in the capture scripts.
- `godot/run.sh` passes `--gpu-index 0` unless `ENGINE` says otherwise (expected to be
  harmless with one GPU).
- `godot/ui/quit.gd`, which ends a Godot that hangs while it quits, acts on Linux only.
- `packaging/install.sh` (desktop entry) and `packaging/macos/` (a package **built on
  Linux**, not a way to develop on a Mac) are Linux's.

## Running

```sh
./coach --demo      # example data, simulated devices, thrown away on exit
```

`./coach` without `--demo` opens the rider's **real data and Bluetooth devices**. That is
for a person at his own computer. **An agent never runs it**, nor anything else against a
real data directory or real devices.

In the demo the coach is the real Claude Code of whoever runs it, on his subscription, if
it is signed in. Tests use a stand-in.

## The gate

```sh
./check
```

One script, the same for a person, an agent and CI: the workspace's tests, the build of
the host and the command line, clippy with `-D warnings`, the format check, the
interface's headless tests, the worlds' checks that need no window
(`spikes/world-godot/tools/check.sh`), and the interface's tests against the real host. It runs every step and
says at the end which failed. `COACH_JOBS` sets the cargo jobs (default 2): heavy parallel
builds have crashed a development laptop. A first run takes long.

GitHub runs it on Linux for every pull request into `develop` and on Linux and a Mac for
every push to `develop`, about 20 minutes each, with Rust from rustup and Godot from its
release: the Nix dev shell itself is not checked there.

A test that asks a real service or a real account is marked `#[ignore]` and stays so.

## Branches and pull requests

- `develop` is the one truth: verified work only. Never force-pushed, never rewritten.
- Work on a branch, one branch per topic. Commit small, at verified checkpoints.
- **Every change to `develop` is a pull request**, whoever makes it: the list of merged
  pull requests is the record of what changed and why. Not every pull request needs the
  owner's agent to review it; the load rule below says what must be reviewed.
- The owner's agent merges pull requests. A contributor's pull request is merged when
  GitHub's run of the gate is green (and, under the load rule, after its review).
- The owner's agent's own pull requests are merged on its local run of the same gate, to
  spare the runners' minutes; GitHub runs the gate again on `develop` after the merge. If
  that run fails, mending it comes before anything else.
- A pull request says: what changed; what was verified and how; what was **not** verified.
  There is a template.
- No AI-attribution lines in commits or pull requests.

### Not stepping on each other

- **What is outstanding is in the repository's Issues**: faults, open points, features
  wanted. Before starting on one, say so in a comment and put the label `in progress` on
  it; open an issue for what you find and do not mend at once. `load` marks what falls
  under the load rule; `idea` marks what the owner has not decided. No personal data there
  either: no ride journals, no device names.
- Say what you are working on early: open a **draft** pull request with a few lines.
- One branch per topic.
- **Generated files are regenerated, never merged by hand.** In a conflict take either
  side, finish the merge of the sources, then make the files again and look at the
  difference:

  ```sh
  COACH_WRITE_GOLDEN=1 cargo test -p coach-app-core      # golden examples, core_types.gd
  godot/ui/dev/refresh_fixtures.sh                       # the interface's fixtures
  COACH_WRITE_RECORDINGS=1 cargo test -p coach-host --test record   # recordings of a host
  ```

  In this order. The second needs `python3`, which the dev shell does not bring. These
  commands were read in the code, not run for this page. `coach-chat` has golden files of its own
  (`COACH_WRITE_GOLDEN=1 cargo test -p coach-chat --test wire`). The worlds' `world.json`
  and maps are made by tools in `spikes/world-godot/tools/`.

## Tests and data

- A test **never writes to a real data directory**. Use a temporary one.
- Fixtures are **synthetic**. A recorded ride of a person holds where he lives.
- **No personal data, device names or addresses, ride files or keys** in the repository:
  not in code, tests, fixtures, comments, commit messages or pull requests.
- Simulated devices go through the same interfaces as real ones. Device code comes with a
  simulated counterpart.
- What was not checked is marked **unverified**.

## The load rule

**Whatever changes the load that is sent to a trainer is reviewed independently of its
author, whoever wrote it, before it reaches anybody's bike.** A wrong load hurts legs.
Read `load-safety.md` first.

### What it covers

The test is simple: **can any order to a trainer differ?** (another value, another time,
or an order more or less). These paths decide it:

| Path | What |
|---|---|
| `crates/coach-core/src/rise.rs`, `road_load.rs`, `trainer.rs`, `physics.rs` | The bound, the road's load and its shelter, what is assumed of a trainer |
| `crates/coach-core/src/gears/` | Virtual gears, and the simulated road trainer |
| `crates/coach-core/src/control/` | Power matching (ERG), easing and starting, the simulated ERG trainer |
| `crates/coach-core/src/engine.rs`, `workout/resolve.rs` | Which target in watts a workout asks for, and when |
| `crates/coach-core/src/codec/ftms/` | How an order is written to the trainer |
| `crates/coach-core/src/race/` (above all `shelter.rs`, `hold.rs`, `race.rs`, `road.rs`) | The shelter and the place on the road that a race feeds in |
| `crates/coach-core/src/course.rs`, `crates/coach-sync/src/route/`, `spikes/world-godot/worlds/*/route.json` | The gradients of the roads that are ridden |
| `crates/coach-session/src/machine/` | The ride's decisions: `resistance/`, `road.rs`, `mod.rs`, `restore.rs` |
| `crates/coach-session/src/rig.rs`, `session.rs`, `config.rs`, `mode.rs`, `device.rs`, `recovery.rs` | Orders and answers, the figures, what the ride hears of legs and wheel |
| `crates/coach-devices/src/control/` | The trainer's control: requests, repeats, restore, release |
| `crates/coach-devices/src/device.rs`, `hub/` | Reconnection, who holds the trainer, how it is given back |
| `crates/coach-devices/src/transport/sim/` | The simulated trainer: it decides what the tests can see |
| `crates/coach-app-core/src/ride/`, `prepare/`, `gearing.rs`, `worlds.rs` | How a ride is set up and started, which races are allowed |
| `crates/coach-core/src/model/settings.rs`, `gear.rs` | Defaults of settings that reach the load |
| `crates/coach-cli/src/commands/erg.rs`, `ride/`, `gears_probe/` | The harness that commands a real trainer |
| `crates/coach-devices/src/zwift/trainer.rs` | What is written to a trainer that does the gears itself (the trial only) |

A change outside the list that can change an order falls under the rule too.

### What "reviewed independently" means

- The reviewer **did not write the change**.
- He does not only read it. He **runs experiments** through the ride machine, the device
  layer's control and the simulated trainer together, on the old code and the new, with
  awkward moments: pauses (also right after a sprint), a descent's end, a trainer or meter
  gone and back, another app taking the trainer, shifts, riders of little and much power.
- He **breaks the new safeguards on purpose**; each break must make a test fail.
- He gives **a verdict for each kind**: virtual gears, real gears, ERG (and races, if they
  are touched): land, land with conditions, or not yet; with figures.
- **Nothing is ridden before that verdict.**

## Decisions

- **Product** decisions (what the app does, where data lives, what is published) are the
  owner's. They are **asked, never assumed**. The same holds for anything that leaves the
  computer or the repository.
- **Engineering** decisions are made by whoever does the work and **recorded** at the end
  of `decisions.md`, with date and author.
