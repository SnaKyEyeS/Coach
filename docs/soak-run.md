# The long run of the whole app

An unattended run of the real host with the real interface for hours, to find leaks, drift
and faults that only use over time shows. It is not part of `./check`.

## Run it

On Linux, with `python3`; the programs are built in the development shell:

```sh
nix develop -c cargo build -p coach-host -p coach-cli -j 2
godot/soak.sh --hours 6 --out <folder>
```

`--minutes 10` is the same run, small. Other options: `--seed N` (the same seed gives the
same sequence of actions; it is printed and in the report), `--ride-seconds 120:360`,
`--warmup-minutes 15`, `--only drag,sync` (these actions only, in this order), `--keep`
(keep the data directory; it is also kept when the run fails).

Rides are ridden in real time.

## What it is made of

- Data is a temporary directory with the example data, devices are simulated, the coach is
  `godot/ui/dev/fake_agent.sh`, and intervals.icu is a stand-in on this machine
  (`COACH_INTERVALS_SERVER`, taken with simulated devices only). The network is cut.
- The interface draws into a headless Weston, so nothing shows on the screen. Weston comes
  from the `PATH`, else from nixpkgs. `SOAK_NO_DRAW=1` runs the engine without drawing; the
  draw times then mean nothing.
- `godot/ui/dev/soak/driver.gd` does what a rider does, through the interface, with the
  means of the real tests. `soak.py` chooses the actions, kills and starts the programs
  from outside, and measures. `checks.py` judges.
- In a ride the driver presses keys at random. N, which skips a step, is held back where the
  workout could then be over before the ride is to end: past the last step it asks to end the ride.
  That is an action of its own (`workout_to_the_end`).

The report names the card that drew. NVIDIA's driver crashed the engine once in the headless
Weston, so on NixOS with an Intel card beside an NVIDIA one the Intel card draws.
`VK_DRIVER_FILES` and `__EGL_VENDOR_LIBRARY_FILENAMES` choose otherwise, as for any
program.

## Read the report

`report.md` in the output folder, in this order:

- **Actions**: how often each was done and how often it failed, and which were never
  reached (a short run does not reach all).
- **Checks**: pass, FAIL with what was wrong, or not judged. Among them: every ended ride is
  saved, as long as it was ridden and its file is read by the app; the database is whole and
  holds what was done; nothing is left behind; the interface shows what a fresh host has; no
  unexpected line; the ride's loop never stood longer than 1 s.
- **Slopes**: growth per hour of memory, threads, descriptors and the engine's counters,
  taken at rest between actions, after the warm-up. Judged only over an hour and 8 samples
  or more: before that the caches fill, above all the worlds'. Memory is what the process
  took for itself, swapped out or not. The interface's is known to fail in a long run (31
  December 2026): on Linux the C library keeps, for each thread, memory that the engine has
  freed after a ride in a world. Measured in one world: 883 MB after the first ride, 1,455
  MB after the seventh, while the engine's own count stayed at 235 MB. It is no leak of the
  app's.
  The nodes of the open conversation with the coach are left out (`other_nodes`): it stands
  in the drawer whole, so it grows with every message, which is data and no leak.
- **The same pages over the same data** (among the checks) is the sharper test for a leak in
  the interface: the action `rounds` goes over every page, pop-up and conversation seven
  times while nothing else happens, and from the fourth on nothing may be left from one
  round to the next (`rounds.csv`).
- **The ride's loop** and **Unexpected lines**: when, and during which action.

The CSV files beside it hold the series for a chart; `asked.csv` has every key and button
that was pressed and when, `loads.csv` the time from "Start" to a running clock;
`host.log`, `interface.log` and `soak.log` are whole.

The exit code is 0 only if no check failed.
