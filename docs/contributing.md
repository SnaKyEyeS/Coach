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

One way on Linux (x86-64) and on a Mac (Apple Silicon): [Nix](https://nixos.org/download/)
with flakes, and nothing else to install. `nix develop` gives the toolchain of the flake's
lock: Rust with clippy and rustfmt, pkg-config, Python 3, and on Linux mold, clang and D-Bus, for
Bluetooth. Graphics need no library from the shell. Godot is not in the shell: `godot/engine.sh` fetches the one of
the same lock, unless `$GODOT` names another or a Godot 4.7 is on the `PATH` or in
`/Applications`. `./coach` and `./check` enter the shell by themselves when there is no
`cargo` on the `PATH`.

```sh
./coach --demo
./check          # or: nix develop -c ./check
```

The Rust is the one that nixpkgs has as its default, so that the public cache has it ready;
it moves when the lock does (`nix flake update`, as its own pull request, with `./check`).
There is no second way: a Rust from rustup or a Godot from a download may differ from what
the gate runs with.

`.cargo/config.toml` caps the build at 4 jobs and links with mold and clang on x86-64
Linux. `coach-core` is built at opt-level 2 also in dev (see `Cargo.toml`).

### On a Mac

On GitHub's Mac runners (Apple Silicon) the workspace builds in this shell and `./check`
runs whole (2026-12-26), in the same parts as on Linux since 2026-12-30. The app has been opened on a Mac by a second contributor. Bluetooth devices on
a Mac are unverified. Note here what turns out otherwise.

1. **Apple's command-line tools** (git): `xcode-select --install`.

2. **Nix**, with flakes enabled, then the commands above. The first run fetches some
   hundreds of megabytes and builds for some minutes.

3. **For the coach**, nothing beforehand: the app downloads Claude's agent and signs in to
   it from Settings > Coach. It runs without.
4. **With your own devices** (`./coach`, by you, never by your agent): macOS asks whether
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
  has none, so they run with the network. They put a stand-in of the
  coach's agent (`claude-agent-acp`) first on the `PATH`. `real-core.sh` also takes it away
  for a while, and the app would then find a real one in `/opt/homebrew/bin` or
  `/usr/local/bin`: **do not run `real-core.sh` on a Mac**.
- Development tools only: `godot/ui/dev/slot_test.sh` (`date +%s.%N`),
  `godot/ui/tests/worlds_exit.sh` (`timeout`), `godot/ui/dev/measure.gd` and
  `godot/core/tests/measure.gd` (`/proc`), and `--gpu-index 0` in the capture scripts.
- `godot/run.sh` passes `--gpu-index 0` unless `ENGINE` or the app's launcher says
  otherwise; on a Mac the launcher does not.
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

The demo's data folder is thrown away, so the coach is not installed in it; a
`claude-agent-acp` on the `PATH` is used if there is one, and then has to be signed in to
again. Tests use a stand-in.

The app as installed, without a clone, is the flake's package (`install.md`,
`packaging/nix/`). Its launcher and `./coach` share `packaging/launch.sh`.

`godot/soak.sh --hours 6 --out <folder>` runs the whole app unattended for hours, on
invented data, to find leaks and drift (`soak-run.md`).

## The gate

```sh
./check
```

One script, the same for a person, an agent and CI: the workspace's tests, the build of
the host and the command line, clippy with `-D warnings`, the format check, the
interface's headless tests, the worlds' checks that need no window
(`godot/world/tools/check.sh`), and the interface's tests against the real host. It runs every step and
says at the end which failed. `COACH_JOBS` sets the cargo jobs (default 2): heavy parallel
builds have crashed a development laptop. A first run takes long.

`./check PART...` runs the named steps only (`./check clippy format`), to repeat what
failed. Only `./check` alone is the gate.

GitHub runs it in the same dev shell, on Linux and on a Mac, for every pull request into
`develop` and every push to it, and on any branch when asked by hand (Actions, "Run
workflow"). The repository is public, so the runs cost nothing.

On Linux the gate is split into jobs that run side by side: `tests-session` (the tests of
`coach-session`, the longest), `tests-rest` (the tests of the workspace without it), `lint`
(clippy and format), `interface` (build, interface, real host) and `worlds`. A last job,
`linux`, succeeds only if all of them did; it is the check that the rule on `develop` asks
for. The two shares of the tests are made of one package's name, so a new package is tested
without a change; `./check` fails if one of its steps is in no job. A share compiles the
dependencies with the features that its packages ask for, so `coach-session` gets fewer
there than in `cargo test --workspace`; the Mac's job runs `./check` whole.

A second job builds the Linux package (`nix build .#default`, `packaging/nix/`) for the
same pull requests and pushes. It is not the gate, and the rule on `develop` does not ask
for it; a red run is read before a merge.

Every push to `develop` also publishes the Mac package (`packaging/macos/`) on GitHub, as
the prerelease `rolling`. A pull request that touches the packaging, `flake.nix` or
`flake.lock` builds it and publishes nothing (`.github/workflows/rolling.yml`).

### What a test may reach

**This computer, and nothing else.** With `COACH_LOOPBACK_ONLY` set, the app's connections to
any other host are refused before the name is looked up, on redirects too
(`crates/coach-sync/src/net.rs`). `.cargo/config.toml` sets it for whatever cargo runs,
`./check` and the interface's test scripts set it as well; run cargo from within the
repository, or the configuration is not read (a test fails then).

- A test that needs a service starts a stand-in on `127.0.0.1` and names it. One that
  forgets to gets "cannot be reached".
- Every HTTP client is made by `coach_sync::net::agent`; a test looks through the sources
  and fails on another way to make one.
- A test that asks a real service or a real account is marked `#[ignore]` and stays so. Its
  command says `COACH_LOOPBACK_ONLY=0` (the head of each file).
- The rule is for the app's own connections. A program that is started connects for itself:
  what keeps a test from Claude's agent is the stand-in (`crates/coach-chat/tests/fake/`),
  named by its path or put first on the `PATH`.

In the app as a rider starts it the variable is not set. Is it in his environment all the
same, every service "cannot be reached" and the host's log says at its start why.

## Branches and pull requests

- `develop` is the one truth: verified work only. Never force-pushed, never rewritten.
- Work on a branch, one branch per topic. Commit small, at verified checkpoints.
- **Every change to `develop` is a pull request**, whoever makes it: the list of merged
  pull requests is the record of what changed and why. Not every pull request needs the
  owner's agent to review it; the load rule below says what must be reviewed.
- The owner's agent merges pull requests. A pull request is merged when GitHub's run of
  the gate is green, whoever made it (and, under the load rule, after its review). The
  rule on `develop` asks for the job `linux`; a red Mac job is read first, and what it shows
  is cured or gets an issue.
- The repository is public: an issue, a pull request, a comment and a run's log are read
  by anybody. Nothing personal goes there.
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

  In this order. The second needs `python3`, which the dev shell brings. `coach-chat` has
  golden files of its own (`COACH_WRITE_GOLDEN=1 cargo test -p coach-chat`, before the
  fixtures' script, which copies the providers' cards). The worlds' `world.json` and maps
  are made by tools in `godot/world/tools/`.
- **A plain test run compares**, and fails with the command that makes the file anew: the
  golden examples of both crates, `core_types.gd`, the recordings of a host, the interface's
  copies of the examples and `mockup.json`, and the orders to a trainer (`*_orders*.txt`,
  with a variable of their own, `COACH_WRITE_FIRST_ORDERS`: they change only if a trainer is
  to be told something else).
- **A regeneration without a change of code changes nothing; a difference is a finding**, to
  be cured at its cause. In the golden examples identifiers, the temporary directory and the
  areas' `revision` keep what the file has. Fractions that differ only in their last places,
  as between two maths libraries, are the same, there and in the recordings.
- **Not held: the numbers of `states.json`, `answers.json` and `pages.json`**, which hold
  rides that their tests ride. The store's threads work while the simulated clock goes on, and
  a ride is a second longer or shorter from run to run. There, an example that differs in
  nothing but numbers stays as it is; words, fields and lists are compared.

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
| `crates/coach-core/src/flywheel.rs`, `flywheel/`, `crates/coach-record/src/flywheel.rs` | What the trainer's flywheel weighs at most, by this ride and by earlier ones |
| `crates/coach-core/src/control/` | Power matching (ERG), easing and starting, the simulated ERG trainer |
| `crates/coach-core/src/engine.rs`, `workout/resolve.rs` | Which target in watts a workout asks for, and when |
| `crates/coach-core/src/codec/ftms/` | How an order is written to the trainer |
| `crates/coach-core/src/race/` (above all `shelter.rs`, `hold.rs`, `race.rs`, `road.rs`) | The shelter and the place on the road that a race feeds in |
| `crates/coach-core/src/course.rs`, `crates/coach-sync/src/route/`, `godot/world/worlds/*/route.json` | The gradients of the roads that are ridden |
| `crates/coach-session/src/machine/` | The ride's decisions: `resistance/`, `road.rs`, `mod.rs`, `restore.rs` |
| `crates/coach-session/src/rig.rs`, `session.rs`, `config.rs`, `mode.rs`, `device.rs` | Orders and answers, the figures, what the ride hears of legs and wheel |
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
