# The interface

Godot 4.7, GDScript, Mobile renderer. It draws what the core says and sends it
commands. **It computes no domain number**: no average, zone, bar height or
duration is worked out here. If a screen needs something the core does not give,
draw a marked placeholder and open an issue for what the core is missing.

## Running

```sh
godot/run.sh                        # the core's host if core/core_client.gd is there
godot/run.sh --core=fixture         # sample data, no core
godot/run.sh --core=fixture --ride --world
ENGINE="--gpu-index 0 --disable-vsync" godot/run.sh    # engine options
```

Arguments of `run.sh` go to the interface (after Godot's `--`); engine options go
in `ENGINE`. Godot comes from nixpkgs, kept as `.godot/engine` once fetched
(`GODOT` names another).

The owner starts the app with `./coach` (or `./coach --demo`) at the repository
root, which builds the host, points it at the worlds (`COACH_WORLDS_DIR`) and
opens this interface through `run.sh`. `./coach --check` closes again as soon as
the core has been heard from.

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
| `world/` | the virtual worlds: their scene, scripts, tools and a harness to run them alone (`world/README.md`) | the worlds' agents |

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
- A page's content stands in one centred column (`components/page_column.gd`): a screen
  names how wide it gets with `page_width()`, one of `Tokens.PAGE` (`narrow` 720, one
  card; `regular` 900, a list; `wide` 1280, pages of columns; `broad` 1684, the home
  page) or `"fill"` (the ride). `Screen` puts the column in, inside the
  page's scroll, and it centres in the window: the coach's drawer lies over it and
  moves nothing. No screen sets a widest
  width of its own. `page_height()` keeps a page of pictures from growing tall
  (`Tokens.PAGE_TALL`). The two bars stand outside the column: their contents span the
  window, with `Tokens.BAR_SIDE` at each end, the same on every page. The messages that
  lie over the page's top stand in the `wide` column, or in the page's own where that is
  wider (the home page, which is `broad`). The top bar holds the app's own things only:
  a page's controls are on the page, in its first row (`UI.page_heading`).
- Widths: below 1100 design px (`Tokens.NARROW`) the home page's parts go under
  each other; below 960 (`ONE_COLUMN`) its quick
  starts stack; the calendar keeps 760 and scrolls sideways; below 560 high the
  device bar goes.
  Zoom is kept in 80–175 %.
- The ride screen scales as a whole with the window; zoom below 100 % shrinks it,
  above 100 % changes nothing. It has no control that is not needed.
- Idle screens must not redraw: no `_process` or looping tween on them
  (`test_shell` checks).

## Home and calendar

The app opens on the home page (`screens/home/`); the mark in the top bar is the
button back to it. The core chooses the home page's layout (`home.layout`): `first_start`,
`today` (today's session leads), `rest` (a plan leads and nothing is on today:
today is one line and the ways into a ride are large) or `ride` (no plan). The page
draws what `home` says and sends its offers; it works nothing out. A day of the
week's strip opens one pop-up whatever it holds. The fitness card
(`screens/home/fitness_card.gd`), the calendar's line beside the month and the full
chart over either (`components/fitness_dialog.gd`) all draw the `fitness` state: the
figures, the zones of form, the stretches of one zone and what lies ahead are the
core's.

## Dragging sessions

A planned session is dragged to another day in a plan's week, to another week over its
bar, on the calendar and in the week of the home page. Dragging is the one way to move a
session. A page names what can be picked up and what takes it to a
`DragMove` (`components/drag_move.gd`), all from the core's state (`is_draggable`,
`drop_days`, `drag`, `drop_text`): it works out no rule. The drop sends `move_session` or
`move_plan_session`. The core answers `moved`, and until 8 s have passed or anything else
is done the shell says it with its undo in the bar at the foot, as every passing message,
so that it lies over nothing and nothing moves for it. The day the session landed on is
outlined.

## The two ride screens

The plain one (`screens/ride/ride_layout.gd`, a ride without a world) and the one over
a world or a road (`screens/ride/b2/layout.gd`) share their parts: both are a
`ride_view.gd`, which makes the power display, the zone bar, the workout's profile, the
road's graph and the buttons and tells them from the typed layer. The steps' words and
drawing are `screens/ride/parts/steps.gd`, the keys `parts/ride_keys.gd`. A part's look
is its `page` flag (theme colours) or not (the ride's own, over a world), and where an
arrangement puts it. Something a ride gains goes into the shared part, not into one screen.

Over a world the buttons stand in the corners and under the rail, over the picture. The
plain screen has something everywhere, so they are one row (`controls.row`) in a band that
is reserved between the profile and the figures: they cover nothing and move nothing.

Whether the buttons may be there at all is the overlay's to say (`covers()`, with the
window's close question): a new question belongs in that rule, not in a flag on a button.
A `OverlayButton` gives the keyboard up after a click, so it never repeats on Enter.

## Keys of the ride

Space pause, up/right and down/left intensity, N next step, B back (begin the
step again, or the one before if it has just begun), E one minute more, P the
other power meter, Z zone bar. A held key is one press; none acts while a
question is asked.

## Adding a screen

1. `ui/screens/<name>/<name>_screen.gd` extending `Screen`.
2. `watched()` names the core areas it reads; `compose()` returns its controls
   from their content. It is rebuilt whenever one of them changes, so it keeps no
   state a rebuild may not lose. Give controls that may hold focus a `focus_key`
   meta and scrolls a `scroll_key` meta so that both survive.
3. Name its width in `page_width()` (see "Design rules"); a test fails without it.
4. Register it in `Shell.SCREENS` (and in `TopBar.PAGES` if it has an entry
   in the top bar; in `Shell.FULL` if it has no bars). A page under "Settings"
   instead extends `SettingsPage`, hands its content to `page`, and gets one
   line in `SettingsPage.PAGES`: `TitleSwitch` then names it with the others.
5. Handle: nothing there yet (connecting), the connection lost, empty content, a
   null where the core may leave a value out (`Format.text`, not `str()`).
6. Add its shots to `ui/dev/capture.gd` and a test to `ui/tests/`.

## The workout editor

The editor is a dialog over the page it was opened from, not a page: `Shell.open_editor`
(a command that makes a draft) and `Shell.show_editor` (the draft there is) put
`editor_dialog.gd` up, a `Popover` of its own that is 1200 by 640 design pixels in the
middle, or all the room above the device bar in a smaller window. Questions and menus of
the app go on top of it. Cancel, the cross, Escape, a click beside it and leaving for
another page are one way out, which asks when there are changes. A ride takes the screen
and leaves the draft waiting.

`ui/screens/workout_editor/` draws the core's `workout_editor` area and sends what the
hand did; it works out no figure. It is updated in place, not rebuilt, so that an edge
that is pulled and a field that is typed into stay under the hand. A screen that must not
be left without a question answers `Screen.holds_back`. Keys: Enter chooses a row,
Delete removes the chosen step when its row has the keyboard, Alt with up or down moves a
row, Escape lets go of what is carried or pulled and else is Cancel.

## The plan's grid

`ui/screens/plan_grid/` draws the core's `plan_grid` area and sends `edit_plan`; which
day takes what, every figure and sentence are the core's. A workout of the strip and a
session are carried with the engine's drag and drop; each has a pop-up or menu that does
the same from the keyboard. Every change is kept at once: there is no Cancel, only Undo
(Ctrl+Z).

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

The coach's chat is the host's `chat` service: `Core.tell("chat", command)` and
`Core.event(service, event)`. `ui/data/coach_chat.gd` is the only file that knows
the events; the fixtures play the same ones (`FixtureCore.FixtureChat`, scripted
by `script_name` and `readiness`).

The Settings screen is made from the core's `settings` schema: a new setting
needs no work here. A new group gets a card of its own name unless
`settings_screen.gd` places it. Devices updates its readings in place and is not
made anew while one of its lists is open.

## The world behind the ride

`Shell` owns a `WorldSlot` (`screens/ride/world_slot.gd`) while a ride has a
world, so that the ride screen can be made anew over it without building the
world again. The slot instances `res://world/world_view.tscn`, feeds it the
core's speed, cadence, gradient and distance, gives it the room the tiles leave,
pauses it with the ride and frees it when the ride ends, which may be while it
builds. The "Building…" note stays until a frame of the scene has been drawn.
Headless (the tests) it draws a plain backdrop. The quality is the core's setting
`worlds.quality`, as the core's `worlds` state says it is to be drawn now (below); the project setting `coach/world_layout` (`approved`, the
mock-up, or `compact`; also `-- --world-layout=compact`) chooses the layout. The
panels over a world take `panel_colour` of its `world.json`. They are drawn by
`ride_layout.gd`, apart from the pieces on them, so that numbers that are faded
keep their ground.

### The graphics card

"Low" and "Medium" are drawn on the integrated card, "High" on the dedicated one; there
is no setting for the card. The engine takes a card by a number when it starts, and the
numbering is the system's, so the card is told by what it is
(`crates/coach-app-core/src/graphics.rs`, which holds the whole rule):

1. The launcher (`packaging/launch.sh`, of `./coach` and of the installed `coach`)
   starts the engine on the number in `<data>/graphics-card`, else 0, and names it in
   `COACH_CARD`.
2. `ui/graphics_card.gd` tells the core what runs there (`report_graphics`).
3. If it is the wrong kind, the core answers that the app is to end, and leaves the
   number to try in `<data>/graphics-card-restart`; the launcher starts it again. Only an
   interface that has just started is moved, never during a ride, and at most a few times
   in a row. The core keeps what it saw (`<data>/graphics-card.json`; delete it to have
   the cards looked at afresh, as after adding one).
4. Where there is no card of the kind wanted it stays on the best there is, and "High"
   says under the setting that there is no dedicated card.

A card that cannot open a window ends the engine with a failing status. An interface that
fails so before it has told its card, on another number than 0, is started again on 0; if
that comes up, the number is left alone until another quality is chosen. A window that is
closed, however early, and a crash later on say nothing of the card. Where Vulkan itself
cannot be had, the engine does not fail: it draws with OpenGL and says no kind of card,
which the core takes for a card that is not the one wanted.

With `ENGINE` set, on macOS (one card), and wherever the interface is started without the
launcher, nothing is moved.

With the real core, `screens/ride/world_preparer.gd` generates the worlds that
have no cache yet, one at a time while nobody rides, and says so above the device
bar; it gives way to a ride at once. When the window is closed the interface says
"Closing…" first (`main.gd`): the engine may wait for the build step under way.

The worlds are part of this project. No script outside `world/` may take a
`class_name` of theirs (`WorldView, World, Route, Landscape, Terrain, Planting, Rider,
RideCamera, WorldCache, MeshKit, Buildings` and the kits').

## Testing and pictures

```sh
godot/run-tests.sh            # headless scene tests; fails on any script error
godot/run-tests.sh ride       # the test files whose name contains "ride"
godot/real-tests.sh           # behaviour against coach-host, no window, simulated devices
godot/core/tests/run.sh       # core_client.gd against coach-host
godot/ui/tests/check.sh       # every script loads
godot/capture.sh              # every screen and state -> .plans/ui-godot/
godot/capture.sh --only=home,ride* --sizes=1440x900 --themes=dark --zooms=100
godot/real-core.sh            # walk, chat, rides and a killed host against coach-host
godot/ui/dev/slot_test.sh     # rides ended and the app closed mid-build (some minutes, a window)
```

The captures need a display to draw with: on Linux `capture.sh` starts a headless Weston of its
own, so no window shows on the screen (`COACH_CAPTURE_HERE=1` draws on the current one).

A GDScript error does not stop Godot: it can leave a process that never ends. The
tests log every script error as a failure and give each test 30 s; keep scripts
run from a shell under `timeout`. `real-core.sh` opens a small window for a while. A covered window can block on vsync (`--disable-vsync`).

`ui/tests/test_input.gd` drives the screens by pointer, wheel and keys at 100 %
and 150 %: every button must be what the pointer finds, large enough, reached by
Tab. `./capture.sh '--only=tiles*' --sizes=1920x1080 --themes=dark --zooms=100`
draws the tiles in their states over bright and dark worlds.

`real-core.sh` answers the chat with a stand-in for the coach's agent
(`ui/dev/fake_agent.sh`), put first on the `PATH` of the host it starts, with a
home of its own: no real agent is run.

Measuring: `godot/run.sh --core=fixture --measure=idle|ride|ride-world|race-world|race-above`
(`--world=NAME`, `--riders=N`, `--quality=low`, `--world-layout=compact`).
