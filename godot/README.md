# The interface

Godot 4.7, GDScript, Mobile renderer. It draws what the core says and sends it
commands. **It computes no domain number**: no average, zone, bar height or
duration is worked out here. If a screen needs something the core does not give,
draw a marked placeholder and list it in `.plans/front-godot-2026-12-24.md`
under "Missing from the core".

## Running

```sh
godot/run.sh                        # the core's host if core/core_client.gd is there
godot/run.sh --core=fixture         # sample data, no core
godot/run.sh --core=fixture --ride --world
ENGINE="--gpu-index 0 --disable-vsync" godot/run.sh    # engine options
```

Arguments of `run.sh` go to the interface (after Godot's `--`); engine options go
in `ENGINE`. Godot comes from nixpkgs (`GODOT` names another).

## Layout

| Path | What | Who |
|---|---|---|
| `ui/design/` | tokens, fonts, the Theme built from them | interface |
| `ui/components/` | reusable controls | interface |
| `ui/screens/<name>/` | one folder per screen | interface |
| `ui/data/` | the `Core` autoload, the `Screen` base, formatting, chat | interface |
| `ui/shell.gd`, `ui/main.gd` | navigation, theme, zoom, global keys | interface |
| `ui/dev/` | fixtures, capture, measurement, the real-core walk | interface |
| `ui/tests/` | scene tests | interface |
| `ui/fonts/` | IBM Plex Sans and Mono, with their OFL licence | interface |
| `core/` | `core_client.gd`, the connection to `coach-host`, and its tests | core client; do not edit from here |
| `world/` | free: reserved for the 3D worlds | nobody yet |

## Naming

Godot's style: files and functions `snake_case`, classes `PascalCase`, constants
`UPPER_CASE`, private members with a leading `_`. A component used across screens
has a `class_name`; a piece of one screen is reached by `preload`. Every value
that has a type is typed (an untyped `var x := ...` is a parse error).

## Design rules

- Colours, sizes, spacing and radii come from `Tokens`; no literal colour in a
  screen. A new look for a stock control is a theme type variation in
  `theme_builder.gd`, not an override on the node.
- Text is greyscale antialiased with light hinting (see `fonts.gd` for why).
- Text on a background needs 4.5:1; `test_shell` checks the token pairs.
- Containers are built with the factory `UI`; things that need a shared baseline
  or exact geometry are drawn in `_draw` with `Draw`.
- Widths: below 1100 design px (`Tokens.NARROW`) the side column goes above the
  content and the coach takes the page; below 960 (`ONE_COLUMN`) columns stack;
  the calendar keeps 760 and scrolls sideways; below 560 high the device bar goes.
  Zoom is kept in 80–175 %.
- The ride screen scales as a whole with the window; zoom below 100 % shrinks it,
  above 100 % changes nothing. It has no control that is not needed.
- Idle screens must not redraw: no `_process` or looping tween on them
  (`test_shell` checks).

## Adding a screen

1. `ui/screens/<name>/<name>_screen.gd` extending `Screen`.
2. `watched()` names the core areas it reads; `compose()` returns its controls
   from their content. It is rebuilt whenever one of them changes, so it keeps no
   state a rebuild may not lose. Give controls that may hold focus a `focus_key`
   meta and scrolls a `scroll_key` meta so that both survive.
3. Register it in `Shell.SCREENS` (and in `TopBar` if it has a tab; in
   `Shell.FULL` if it has no bars).
4. Handle: nothing there yet (connecting), the connection lost, empty content, a
   null where the core may leave a value out (`Format.text`, not `str()`).
5. Add its shots to `ui/dev/capture.gd` and a test to `ui/tests/`.

## Data

Everything goes through the autoload `Core` (`ui/data/core_proxy.gd`):
`state(area)`, `revision(area)`, `changed(area)`, `send(command)` (await it),
`connection_changed(status)`, `areas()`. Screens use `object(area)` and
`act(name, args)`, which also announces a failure. Numbers arrive as floats. No
frame may wait for the core.

`--core=client|fixture` (or the project setting `coach/core`) picks the backend.
`ui/dev/fixture_core.gd` answers from `ui/dev/fixtures/`: `golden/` is a copy of
the core's golden examples, `mockup.json` the data of the mock-ups plus a replayed
ride, written by `make_fixtures.py`. `ui/dev/refresh_fixtures.sh` renews both.

The coach's chat is apart (`ui/data/coach_chat.gd`) and is fed by the fixtures
only until the core serves chat events. Keep it thin.

The ride world goes into `WorldSlot` (`screens/ride/world_slot.gd`): a scene named
by the project setting `coach/world_scene` with `setup(ride_setup)` and
`apply(live)`.

## Testing and pictures

```sh
godot/run-tests.sh            # headless scene tests; fails on any script error
godot/run-tests.sh ride       # the test files whose name contains "ride"
godot/ui/tests/check.sh       # every script loads
godot/capture.sh              # every screen and state -> .plans/ui-godot/
godot/capture.sh --only=home,ride* --sizes=1440x900 --themes=dark --zooms=100
godot/real-core.sh            # walk and ride against coach-host, simulated devices
```

A GDScript error does not stop Godot: it can leave a process that never ends. The
tests log every script error as a failure and give each test 30 s; keep scripts
run from a shell under `timeout`. Capture and `real-core.sh` open a small window
for a while. A covered window can block on vsync (`--disable-vsync`).

Measuring: `godot/run.sh --core=fixture --measure=idle|ride|ride-world`.
