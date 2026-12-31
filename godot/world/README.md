# The virtual worlds (Godot 4.7)

Route in, world out: a route file is turned at load time into a road, terrain, vegetation, buildings
and a sky, and a rider rides it at a speed given from outside.

    ./run.sh                                   # ride the Holloway (keys: up/down speed, Esc quit)
    ./run.sh --speed 7 --from 1200 [--loop]
    ./run.sh --udp 47811                       # speed (m/s, as text) from datagrams; 0 after 3 s of silence
    ./run.sh --speed-file /tmp/speed           # speed re-read from a file
                                               # both take "speed [cadence]", e.g. "8.5 90"
    ./run.sh --no-cache                        # regenerate instead of reading the geometry cache
    ./run.sh --capture DIR [--shots 1234]      # the world's four stills at 1920x1080
    ./run.sh --film DIR --from 1270 --frames 90 --speed 5   # JPG frames at 30 per second
    ./run.sh --quality low                     # the cheaper look
    ENGINE="--gpu-index 0 --rendering-method forward_plus" ./run.sh --quality high   # the dedicated card's
    ./run.sh --bench 16 [--report FILE]        # frame times over the whole route
    tools/bench_all.sh [--seconds N] [--out FILE] [WORLD...]   # every world, quiet machine
    ENGINE="--gpu-index 1" ./run.sh ...        # another GPU (default: number 0, whatever it is)
    ./run.sh --hud                             # the app's tiles and the free rectangle over the picture
    ./run.sh --sheet DIR --every 100           # one film-camera frame every 100 m of the route
    ./run.sh --world NAME --prepare            # fill the geometry cache and quit (works --headless)

## Before handing a world over

When a window is covered or another agent is capturing, captures, sheets and films can hang for
minutes on vsync; prefix any of them with `ENGINE="--gpu-index 0 --disable-vsync"`.

    ./run.sh --world NAME --sheet /tmp/sheet --every 100 --hud    # look at every frame
    ./run.sh --world NAME --film /tmp/film --from M --frames 300  # the longest straight
    python3 -I tools/pops.py /tmp/film                            # bursts of change: pops
    python3 -I tools/flicker.py /tmp/film                         # shimmer: change that reverses the next frame (needs numpy, PIL; 300 frames)
    python3 -I tools/hud.py IN.png OUT.jpg panels                 # tiles with numbers (or: bare)
    tools/stills.sh DIR                                           # one still of every world
    godot --path harness --rendering-method mobile -s tools/check_fades.gd
    python3 -I tools/contract_test.py GODOT_BINARY [world]        # the app's side, over UDP
    tools/embed-test/run.sh GODOT_BINARY                          # the world inside a host project
    python3 -I tools/relative_paths.py --check                    # no res:// paths
    godot --headless --path harness -s tools/check_worlds.gd -- NAME    # the road carried, nothing turning or moving over it
    tools/check_ground.sh NAME                                    # nothing in the rider's or camera's way
    godot --headless --path harness -s tools/make_world_json.gd         # after a change to a route
    godot --headless --path harness -s tools/make_maps.gd -- NAME       # likewise, or to how it looks
    godot --headless --path harness -s tools/check_camera.gd -- NAME    # camera jerks over the whole route
    tools/load_times.sh GODOT_BINARY NAME                         # cached start under 5 s
    ./run.sh --world NAME --bench 16                              # within the budget (exit 1 if not)

`tools/stills.sh` before and after any change in `core/`, and look at both.

## Rules every world follows (core does its part)

**Budget.** On the Intel GPU at 1920x1080, alone, before the interface is drawn on top: p95 frame
time under 12 ms, at most 1200 draw calls in a frame, 3 million triangles, 300,000 instances.
`--bench` prints `BUDGET <world>: within` or `OVER ...` and exits 1. `--stats` says who is paying:

- a **cell** of a kind is a draw call: plant in large cells what is drawn far, and do not split what
  looks the same into several kinds. Core pools the two variants of a sparse cell and widens the
  cells of thin far kinds by itself (only for meshes that fade);
- **extras and own terrain** are yours to batch: one `MultiMesh` or one merged mesh per material, not
  one `MeshInstance3D` per object; pieces 300 to 400 m across, not one per object or per 40 m;
- the lower tier (`--quality low`) draws less dense and less far, without glow; a world can drop or
  thin whole kinds for it: `quality_rules(quality)` returns `{"drop": ["moss*"], "range":
  {"tuft*": 0.6}, "keep": {"flower*": 0.5}}`.
- the tier above (`--quality high`, for a dedicated card) is the same world with 4x MSAA, a real
  sun shadow and, under Forward+ only, lit haze under the leaves
  (`core/high.gd`). Painted shaders are given a lit twin at build time, which shows their own colours
  in the sun. A world tunes it with `"high"` in `settings()`: `shade`, `leaf_shade` (what a shadow
  multiplies by, linear), `elevation` (of the shadowing sun, degrees, at least), `reach` (m), `air`
  (`density`, `colour`, `sun`).
- in the app the rider chooses the tier in Settings, and it decides the graphics card: see
  `godot/README.md`. These tools do not: they take the card and the tier they are told.
- candidates for that level, off until one is measured and chosen (flags of the harness, keys of
  `WorldView.options`): `contact` (planted things darker at their foot), `glow-more` (a stronger
  bloom on the brightest), `long-shadows` (a lower, farther, softer sun shadow), and lit shafts, which
  are what Forward+ adds to `high`. `tools/bench_high.sh` measures them on the NVIDIA card (every
  world, 1440p and 1080p; a figure taken with a throttled clock is marked invalid);
  `tools/compare.gd` draws them for side-by-sides with time stopped, so that two runs of the same
  code give the same picture.

**Fades and the eye.** A shader that draws planted things includes `core/shaders/plants.gdshaderinc`
and multiplies in `vertex()`:

    VERTEX *= plant_scale(MODEL_MATRIX[3].xyz, CAMERA_POSITION_WORLD);

Plants then shrink away within 2.5 m of the eye, and every `begin`/`end` given to `Planting.put` is a
soft hand-over (+-8 % of the distance) instead of a swap. `Planting` does this for a mesh only if the
shaders of all its surfaces include the file. Give adjoining levels the same boundary (`0-60`,
`60-160`); make the far level a subset of the near one (same seed, fewer and larger parts). A kit that
had its own cross-over should drop it: two fades on one plant draw its cells twice as wide. Fading
costs draw calls; measure.

**Camera and rider** are core's. A world sets three numbers and no camera code:

    func camera_rig() -> Dictionary:    # eye height m, distance behind the rear wheel m, head turn rad
        return {"height": 2.8, "distance": 5.2, "turn": 0.22}

Lower height: more sky. `turn` is how far the head turns to a view (`settings().vista`). `camera()`
is still called after the rig, for tunnels and the like, but the rear wheel is then forced back into
the gap of the tiles. The rider pedals to the given cadence (0 stops the legs and tucks him), stands
above 8 % under 75 rpm (and in a race in a sprint), leans in bends, and throws a shadow away from the world's sun; a world gives
`rider_material` (colours and light) only.

**The rider's shadow** is the silhouette of rider and bicycle laid flat on the road: a second
drawing of his meshes, hard-edged, darkening each pixel once (stencil). Colour and strength are taken
from the world's `rider_material("shadow")` (shader parameters `colour`, `strength`). To style it,
return your own material from `rider_shadow()`: a shader that includes
`core/shaders/rider_shadow.gdshaderinc` and writes only `fragment()` (from `shadow_colour`,
`shadow_strength`, `shadow_amount` and the road position `shadow_at`: dither, strokes, a pattern);
`shadow_wobble` in metres breaks the edge. `shadow_amount(s)` returns 0 where the rider is in shade
already (under a cliff, in a tunnel) and the shadow should not show.

**Moving parts.** No landmark's moving part comes within 1.5 m of the road's edge in plan, at any
size it is drawn. A part that turns is a node with the meta `"turns"` (its axis, in its own
frame), which `tools/check_movers.gd` sweeps over a full turn; what `update()` moves is seen
without being named, and what it moves with time is followed over ten minutes of a ride. Every
world carries its road (`tools/check_support.gd`, which also reads what `extras()` builds: a
bridge's deck, a wall), and a torrent of a route file crosses the road at its `at`. All are run by
`tools/check_worlds.gd`.

**One moment, one picture.** What `update()` moves with time goes by `minutes`, the ride's, which
the view sets before every call, and never by the machine's clock (`check_movers.gd` asks a moment
twice). Shaders still run on the engine's `TIME` (painted skies, cloud shadows, water, wind), so two
stills of one moment are not the same pixel for pixel.

**Transitions.** Banks and canopy change over 70 m. In scatter rules use
`route.scenery_mixed(s, rng.randf())` instead of `route.scenery(s)`, and `route.weighted(s, table,
fallback)` for numbers, so that one kind gives way to the next.

**Seam.** `"loop": true` in the route file closes it; an open route fades to black and back.

**The light over the ride** (off unless a world provides it):

    func clock_keys() -> Array:
        return [{"minute": 0, "sun": {"azimuth": 100.0, "elevation": 20.0, "colour": Color("#ffe8b0")}, "fog": Color("#c0d8d0")},
                {"minute": 60, "sun": {"azimuth": 180.0, "elevation": 45.0, "colour": Color.WHITE}, "fog": Color("#b0d0e0")}]
    func apply_clock(state: Dictionary) -> void:    # repaint: palette top steps, to_sun uniforms

Core moves its sun, the fog colour and the rider's shadow; anything painted is the world's to repaint.
`--clock MINUTES` starts the clock there.

## What each world costs

2026-12-24, about 05:00, Iris Xe at 1920x1080, stand-alone, with the rider's silhouette shadow
(`python3 -I tools/cost_table.py GODOT_BINARY`). The machine was never quiet (load average 9 to 20,
other agents on the same GPU): counts are exact, **frame times are upper bounds that varied by a
factor of two between runs** and must be measured again alone before a world is judged on them. High
Pasture's GPU time (28 ms medium) is high enough to be real. Worlds were being changed during the
night. Cached start to first frame: 2 to 5 s.

| world | tier | draw calls (max) | triangles (max, M) | instances (k) | p50 ms | p95 ms | GPU ms | load | budget |
|---|---|---|---|---|---|---|---|---|---|
| balcony_road | medium | 1033 | 2.0 | 259 | 9.0 | 21.4 | 8.5 | 20 | over: p95 |
| balcony_road | low | 1012 | 2.0 | 226 | 16.5 | 30.6 | 7.2 | 14 | over: p95 |
| flemish_sky | medium | 1106 | 1.6 | 458 | 8.8 | 12.6 | 8.5 | 12 | over: p95, instances |
| flemish_sky | low | 1066 | 1.4 | 281 | 6.7 | 8.9 | 5.9 | 11 | within |
| hairpins | medium | 663 | 1.8 | 267 | 20.9 | 24.6 | 12.1 | 10 | over: p95 |
| hairpins | low | 623 | 1.7 | 208 | 10.6 | 16.4 | 9.4 | 16 | over: p95 |
| high_pasture | medium | 267 | 1.2 | 238 | 28.3 | 38.5 | 28.4 | 15 | over: p95 |
| high_pasture | low | 244 | 1.0 | 143 | 12.2 | 16.6 | 11.7 | 9 | over: p95 |
| holloway | medium | 302 | 3.1 | 947 | 12.1 | 14.0 | 7.3 | 15 | over: p95, triangles, instances |
| holloway | low | 283 | 2.8 | 771 | 7.7 | 14.7 | 6.5 | 14 | over: p95, instances |
| larch_climb | medium | 476 | 2.3 | 284 | 7.7 | 10.5 | 7.1 | 15 | within |
| larch_climb | low | 438 | 1.9 | 185 | 21.6 | 24.0 | 5.1 | 13 | over: p95 |
| old_forest | medium | 314 | 0.8 | 151 | 5.2 | 16.0 | 4.9 | 11 | over: p95 |
| old_forest | low | 277 | 0.7 | 115 | 5.6 | 10.8 | 3.5 | 18 | within |
| poster_country | medium | 567 | 1.2 | 142 | 9.6 | 17.9 | 4.8 | 17 | over: p95 |
| poster_country | low | 552 | 1.1 | 111 | 4.5 | 18.9 | 4.2 | 12 | over: p95 |

## Embedding (how the app uses this)

The app's interface is Godot, in the same process and window as the world (decision 176). The world
is one scene, `world_view.tscn` (`class_name WorldView extends Control`); the interface instances it
behind the ride screen. `tools/embed-test/run.sh` does that from a second project, under another
path, and checks what follows.

    var view: WorldView = preload("<folder>/world_view.tscn").instantiate()
    view.set_anchors_preset(Control.PRESET_FULL_RECT)
    add_child(view)                                   # behind the tiles
    view.progress.connect(bar.set_value)
    view.error.connect(show_remark)                   # the ride goes on without a world
    await view.prepare("larch_climb", "", "medium")     # world, route file ("" = its own), quality
    view.set_free_rect(Rect2(...)); view.set_gap(Rect2(...))
    view.set_motion(speed, cadence, grade, distance)  # with every ride snapshot
    view.release()                                    # when the ride ends

| member | what it does |
|---|---|
| `prepare(world, route := "", quality := "medium", from := 0.0)` | builds, over some frames. Ends in `world_ready` or `error`. Calling it again replaces the world. `quality`: `"high"`, `"medium"` or `"low"` |
| `set_motion(speed, cadence := -1.0, grade := NAN, distance := NAN)` | m/s; rev/min (below 0 unknown, 0 coasting); rise over run on the trainer (posture only); metres since the route's start, laps included. A distance error is eased out, above 30 m jumped. Silent for `silence_timeout` (3 s), the rider stops |
| `set_free_rect(rect)`, `set_gap(rect)` | the band the tiles leave clear and the hole for the wheels, in the view's own coordinates; call on every layout or zoom change. Defaults: the ride screen's, scaled |
| `set_riders(list)` | the others of a race, told about five times a second; `[]` ends it. See "Races" below |
| `set_gantries(list)` | the banners of a race, `[{kind, at_m}]` with `kind` `finish` or `flamme_rouge`, metres as `set_motion`'s distance; `[]` takes them away. See "Races" below |
| `set_car(car)` | the lead car of a race's neutral start, `{rear_m, aside_m, length_m, speed_mps}`, `rear_m` as `set_motion`'s distance; `{}` takes it away. See "Races" below |
| `head_point(id)` | `{point, visible, distance}`: where a rider's head is on the view, for a name over him |
| `set_clock(minutes)` | the ride's minutes, for a world whose light moves (the view counts by itself from there) |
| `pause()`, `resume()` | stops riding and rendering; the last picture stays |
| `release()` | frees everything built, also in the middle of `prepare`, without waiting for a build. Leaving the tree does the same, and does wait |
| `progress(value)` | 0 to 1 |
| `world_ready(info)` | `{world, length, loop, build_s}`. Not `ready`: every Node has that signal |
| `lap(count)` | each time round (an open route fades to black and starts again) |
| `error(message)` | the world or route cannot be loaded |
| `ride_position`, `route_length`, `lap_count`, `state`, `paused` | read only. Not `position`: that is the Control's place on screen |
| `options` | the cost knobs and switches of the harness (`{"no-glow": "1"}`); set before `prepare` |

`World.ids()` lists the worlds; `worlds/<id>/world.json` describes each for the application core.

**Races.** `set_riders([{id, along_m, aside_m, speed_mps, power_w, cadence, colour}, ...])`: metres since
the route's start with every lap counted, metres right of the middle of the road, m/s; power,
cadence and the jersey's index where known (`RiderLooks.jersey(colour)` gives its colours, for the
interface's own lists). The rider himself is in it as `"me"`: he is not drawn twice, the others are
placed by their distance from him, and he takes his side of the road from the first telling. His own
reading still goes to `set_motion`, whose `distance` is then his place on the course. An entry's
number that is null or not finite is as if not told; without a place a rider keeps his last one.

`aside_m` is drawn as told: the application has the road's width. Further than 1.42 m from the
middle would be off the drawn road; such a rider is held at the edge.

Between two tellings the riders glide (`core/rider_field.gd`). A telling up to 0.5 s old is run
on; after 1.5 s without one they stop. One who is stopped (the start, a pause, silence) stands over
the bike with his left foot on the road. `pause()` in a race poses everybody so and draws that one
picture. One who sprints (from his power) gets out of the saddle.

Who comes from behind is seen. A rider is left out only when he is nearer to the eye than the rider
and covers 15 % of the rider's outline, or 14 % of the picture, or is at the lens; he fades over
0.25 s. With the world's camera, straight behind, this leaves out whoever is in the rider's own
line a few metres back: he cannot be shown without hiding the rider. `race_camera` (metres right
and up; zero, the default, is the world's camera) moves the eye while there are riders. With the
eye moved up, a host also ends its gap higher (the app: by 100 of 1080), or the rider's wheels are
cut by the foot of the picture and who is just behind is under it.

`expect_riders()` says a race is coming: meshes, materials and one empty drawing are made then
(with the world, if it is not built yet), so that the first `set_riders` costs no stall.

The names are the interface's to draw, at `head_point(id)`, every frame. `visible` is false beyond
60 m (`NAMED_WITHIN`), for one left out, and behind the ground; leaves, rocks, houses and other
riders are not looked at.

**The lead car** of a neutral start is drawn by `core/lead_car.gd` (`class_name
LeadCar`): a world names its model and paint in `lead_car_style()` and its material in
`lead_car_material()` (by default the gantries'). `tools/check_lead_car.gd` stands all of them
on their roads.

**The gantries** of a race stand across the road at the finish and, where the host says, one
kilometre before it (`core/gantry.gd`, `class_name Gantry`): two posts, a beam, the finish's board
and chequers, or the flamme rouge's plain red pennant under the middle. On a loop each stands at its
place of the lap all along. One mesh and one draw each, no shadow; a world gives colours and `timber`
or `steel` in `gantry_style()` and its paint in `gantry_material()` (`core/world.gd`). Posts stand
2.25 m from the middle and reach 0.8 m under the road's level.

**Nothing planted stands where a gantry does, or hangs before it.** `Planting` takes out, in every
world and every ride, what was put where a post, the beam, the board or the pennant is, or between
them and the eye up to 50 m before (`Gantry.Space`): a world's scatter rules need say nothing of
gantries. It goes by the two places of a lap (`Gantry.places`); all that was put at one spot goes
together. Seen from further off, a bend may still hide a gantry behind the hedge beside the road.
Check a new world or route with `tools/check_gantries.gd -- --planted` (ground, the eye under
them, and no plant in or before them; some minutes, so not in the gate) and `tools/check_ground.sh`
(nothing of `extras()` through them).

They are drawn as one mesh per level of detail (18 m, 60 m) and one per level of shadows, at most
six draw calls for any number (`core/riders.gd`, `rider_shader.gd`): the world's own
`rider_material("jersey")` and `rider_shadow()` with each rider's place and colours read from a
texture. A world's rider shader therefore keeps its `uniform vec3 albedo` (and `rim`, if any), and
takes no `MODEL_MATRIX[3]` for more than "where the rider is". Without `set_riders` nothing of
this exists.

    godot --headless --path harness -s tools/check_riders.gd          # gliding, looks, names, the view
    tools/check.sh                                              # what `./check` runs of these: no window, quick
    godot --path harness -s tools/count_riders.gd -- [WORLD...]       # draws, triangles, nodes (needs a window)
    godot --path harness -s tools/rider_shots.gd -- OUT WORLDS SCENES [--camera high] [--at M]

**A host must**

- use the Mobile renderer (`rendering/renderer/rendering_method="mobile"`);
- set `rendering/limits/global_shader_variables/buffer_size=1048576` (instance uniforms of the plants;
  the default overflows with errors) and may set `textures/default_filters/anisotropic_filtering_level=2`;
- have the folder inside its project and imported (`--import` or one editor start), so that the class
  names are known. It can lie anywhere: there is no `res://` path inside
  (`python3 -I tools/relative_paths.py --check`; run it without `--check` to fix).

**A host must not**

- define classes named `WorldView, World, Route, Landscape, Terrain, Planting, Rider, RideCamera,
  WorldCache, MeshKit, Buildings, Riders, RiderPose, RiderField, RiderLooks, RiderMesh,
  RiderShader, Gantry`, or the kits' classes;
- prepare two views at once (the scatter and the cache use one thread pool and one hand-over to the
  land), or set `render_size`, `manual`, `cache_only` (harness);
- call `prepare` before the view is in the tree.

**The view does not** read input, take focus, touch the window, pause the tree, use autoloads or
global shader parameters. It draws into a `SubViewport` with its own 3D world at the view's size on
screen, up to 1080 lines, and follows resizes. It writes only its cache, under `user://world-cache/`.

**Preparing does not hold the host's frames.** Loading, land, terrain, scatter, planting, `extras`
and the rider are made on a thread, in nodes that are in no tree; they are then added to the scene a
few a frame, drawn but not shown, so that the first sight of each thing is spread too. The embed test
asserts that no frame is held more than 30 ms, but for the one in which the new scene is first drawn
(150 to 250 ms seen; held to 250), and on a machine with load above 0.6 per core it only prints the
figures. `release()` during a build returns at once; the build is collected when it ends.
`WorldView.cache_only = true` fills the cache without showing anything (works headless).

In order: `make_land`, `settings`, `make_terrain` and its tasks, `sky_material`,
`terrain.finish` (`ground_material`, `road_material`, ...), `quality_rules`, `plant_jobs`, `mesh`,
`extras`; then, back on the main thread, `update` and the camera. A world may bake into its sky
material in anything after `sky_material`.

So everything a world does up to and including `extras` runs **off the main thread**: build nodes and
resources freely, but use nothing that needs the scene tree (`get_tree`, `global_position`,
`look_at`: use `look_at_from_position`), and do not read meshes back where it can be avoided (each
read waits for a frame).

`world_ready` comes after all of that. A frame that is long all the same does not lose road: the
view makes up from the clock what the engine's capped `delta` leaves out (up to 5 s), counted from
the app's last `distance` if it sends one. The embed test stalls frames on purpose to check both.

**The panels' colour.** Each world's `world.gd` has `const PANEL_COLOUR := "#13241b"` (its deepest
shadow, lightness under 15 of 100); `tools/make_world_json.gd` writes it to `world.json` as
`panel_colour`. The app draws its panels over that world in it, 0.90 opaque, and in its neutral
colour without it.

**The picker's picture.** `tools/make_pictures.gd` (needs a window) writes each world's
`picture.webp`, 960x540, at the place its `world.gd` names in `const PICTURE_AT`; then
`tools/make_world_json.gd` names it in `world.json` as `picture`. Run both after a change to how a
world looks. `const PLAN_PLACES := [[name, metres], ...]` names the places of the lap; it goes to
`world.json` as `landmarks`, `[{"name", "at_m"}]`. `const ANCHOR := {"place", "lat", "lon"}`
sets the start of the route at a real place; the top of the plan (-z) is north, there as on every
map; it goes to `world.json` as `anchor`, for the positions of a ride's file. The picture is read with `Image.load_from_file` on its path on disk: no import step.

**The route's map.** `tools/make_maps.gd` (no window: `--headless`) writes each world's
`map-dark.webp` and `map-light.webp`, a drawn relief of the built world (hill shading, contours,
woods, crops, fields, water, rock, walls, whatever stands on the ground), north up, without the
route, names, arrow or scale. It names them last in `world.json`:

    "map": {"dark": "map-dark.webp", "light": "map-light.webp",
            "west": x0, "east": x1, "south": y0, "north": y1,
            "paper": {"dark": "#23272b", "light": "#f1efe9"}}

The four numbers are the outer edges of the picture in the plan metres of the route's preview: x to
the east, y to the north (y = -z of `route.json`). The picture has one scale in both directions.
Whoever draws it fits the *route* to the pane as before, lays the picture by this rectangle under it,
cuts it at the pane and fills the rest of the pane with `paper`: the picture fades into that colour
at its edges. It is drawn smaller than it is (up to 6 times on a small card): load it with mipmaps.
A world has four hooks for what its meshes do not show (`core/world.gd`): `map_bounds`, `map_floor`,
`map_parcel`, `map_ponds`. `map_parcel` repeats the field shader's arithmetic: change both together.
Run it after a change to how a world looks or to its route.

## The stand-alone harness

`run.sh` is a thin program (`core/main.gd`) around the same scene, for builders, reviewers and tests.

| argument (after `--`) | meaning |
|---|---|
| `--world NAME`, `--route FILE`, `--from M` | what to ride |
| `--udp PORT`, `--report-to PORT` | readings in, events out (`tools/contract_test.py`) |
| `--free x,y,w,h`, `--gap x,y,w,h` | the two rectangles, in 1920x1080 picture pixels |
| `--quality low` | the lower tier |
| `--clock MIN`, `--clock-rate MIN_PER_S` | the light's time, and how fast it runs |
| `--prepare` | fill the cache and quit; prints `progress 0.42` lines (headless is fine) |
| `--stats` | build stages, instances per kind, and draw calls, triangles and GPU ms by owner (each hidden in turn; run it on a quiet machine) |
| `--bench S`, `--from M` or `--worst FILE`, `--lap` | frame times: over the route, held at a place, or held at the dearest place of the lap (kept in FILE); `--lap` adds the whole lap in S seconds |
| `--first-frame [--watch S]` | quit once a frame is up, to time a start; or ride S more seconds and print the longest frame |
| `--no-batch`, `--no-fades` | to see what batching and fading cost or save |

A datagram in is `speed [cadence]` as text or JSON with any of `speed, cadence, grade, distance`.
Events out are JSON: `progress`, `ready`, `position` (twice a second), `lap`, `prepared`, `error`.

## Layout

This folder is part of the interface's project (`godot/`), where it is `res://world/`.
`harness/` is a project of its own around the same files, reached by links; `run.sh` and
the tools open it (`godot --path harness`, where `-s tools/x.gd` is `res://tools/x.gd`).
Godot leaves out a folder with a `project.godot` of its own, so the interface does not see
it. The packages ship neither `harness/` nor `tools/`.

**Why two projects, and it stays so** (looked at for issue 82, 2026-12-27). Run from the
interface's project, a tool would get what the app gets. Godot 4.7.2 makes a project's
autoloads also for a `-s` script, and the interface's `Core` then starts `coach-host` on the
default data directory, the rider's own (`./check` names a host and unsets `COACH_DATA_DIR`).
Only an argument on every run (`-- --core=fixture`, which the tools would read as a world's
name) would hold it off, and a run that forgot it would not be stopped by anything. Further,
`user://` goes by the project's name, so the tools would write their world cache into the
app's; and the app's settings are not the tools' (low processor mode, which changes what a
frame time means; the window's size; the renderer: a windowed tool run without
`--rendering-method` draws with Forward+ in the harness and would draw with Mobile there).
The harness keeps all of that apart for the price of `project.godot`, `main.tscn` and the links.

    world_view.tscn  the one scene a host instances
    harness/         project.godot, main.tscn and links: the stand-alone project
    core/            shared by all worlds: the view, route, landscape, terrain, scatter helper,
                     camera, rider, the riders of a race, cache; main.gd is the harness
    kits/<manner>/   generators and shaders shared by the worlds of one manner
    worlds/<name>/   everything that belongs to one world; no world reads another's files

## Kits

Worlds come in pairs by manner (leaf painting, flat poster, painted sky, patterned). What a pair
shares lives in a kit; colours, scatter rules, sky settings and landmarks stay in the world.

`kits/leafpaint/` (Holloway, Larch Climb):

- `world.gd`: base class of both worlds. A world fills `look` (sun, ramps, paints, sky, ground, road,
  grass, water, ridges, haze, rider colours) and writes its scatter rules; materials, level-of-detail
  bands, light shafts and air specks come with the base.

- `kit.gd`: leaf, leaf clumps in three densities, herb rosettes, ferns, grass, flowers, sinuous
  trunks in three habits, larches and arolla pines (four levels), shrubs, boulders, far rounded trees, fence
  posts. Surface names are the material hook.
- `peaks.gd` (with `shaders/peaks`): heightfield mountains from crest lines (Larch Climb).
- `shaders/`: `leaf` (six-tone ramp, sway, dapple), `puff` (far trees), `paint` (two-tone solids and
  rider), `ground` (fields, verge, woodland floor), `road` (earth, old tarmac, cobbles, grass crown),
  `coins.gdshaderinc` (dappled light), `needles` (larches), `peaks`, `cloudbank`, `sky`, `water`, `shaft`, `motes`, `falling`, `shadow`. All take
  their colours as uniforms. A world that needs a different shader adds its own under
  `worlds/<name>/shaders/`; change a kit shader only if both worlds of the pair should change.

`kits/poster/` (Balcony Road, Poster Country): the flat-poster manner. Poster Country adds the
`fields`, `road_evening` and `ridge` shaders.

- `kit.gd`: firs, poplars, lumpy shrubs, grass tufts, flower heads, round trees, guard stones,
  boulders, houses, church, birds; one surface each, colours in the vertices, passed in by the world.
- `shaders/`: `solid` (everything that stands: four hard tones from a painted light, per-instance
  drawing distance; near shrubs and poplars are flat cut shapes turned to the camera, rock carries
  drawn beds and joints close up; the core's plant fades), `land` (field patchwork, meadow, forest and rock zones), `road`, `water`,
  `fall`, `sky` (banded gradient, ringed sun, cloud bars), `massif`, `shadow`; `poster.gdshaderinc`
  holds the light and the flat haze of distance.

`kits/patterned/` (The Hairpins, The Old Forest, which adds `floor` and the kit's `trunk` and `bough`): flat silhouettes carrying drawn, repeating
marks that fade into their ground colour when finer than the picture. `kit.gd` (fir with gold
stitches, tuft of arching blades, bedded rock and prism, house with lit windows); shaders `solid`
(mark chosen by UV.x), `ground` (level lines, grass arcs, scree, crag bands, first sun on crests),
`road`, `ribbon` (the road seen from afar, widened and tipped up), `sky`, `massif`, `shadow`;
`patterned.gdshaderinc` (haze, mist, antialiased stripes).

`kits/paintedsky/` (Flemish Sky, High Pasture): the painted-sky manner.

- `cloudscape.gd`: clouds strewn and baked once into two panoramas that the sky and the water read.
- `kit.gd`: painted dabs, grass, reeds, flowers, willows, poplars, crowns, firs, boulders.
- `batch.gd` (with `shaders/prop.gdshader`): built things merged into one mesh per square of map, their
  colours in the vertices.
- `shaders/`: `sky`, `weather` (cloud shadows), `brush` (strokes that keep their size on screen),
  `fields`, `foliage`, `solid` (and `solid_planted`, the same with the core fades), `road`, `water`,
  `bank`, `land`, `horizon`, `flyer`, `shadow`, `cloudbake`.

`kits/mountains/massif.gd` (any manner): geometry of a far mountain with ridges, gullies, a snow line
and an optional glacier. `Massif.build(parent, spec, material)`; the world supplies the materials of
the surfaces "rock", "snow" and "ice" (back faces culled; `kits/poster/shaders/massif.gdshader` is one).
Shared and additive only. Optional spec keys: `fall` (flank profile), `glacier_form: "tongue"`
(ice and moraine lying on the flank), `scree`, `forest`; absent, the massif is as before.

A route file with `"loop": true` is closed by `core/route.gd`. Where windows are covered, captures
and films can hang on vsync: run them with `ENGINE="--gpu-index 0 --disable-vsync"`.

A world whose relief the land rules cannot describe overrides `make_land()` and `make_terrain()`
(see `worlds/balcony_road/`).

## Loading

Terrain and scatter run on worker threads behind a progress bar, and the result is cached under
`user://world-cache/`, one file per world and route, keyed by the route, all scripts, the engine
version and the density of the plants (`--prepare` fills it ahead of the ride). "Low" has fewer plants,
so its file takes the place of the other two's: whoever fills the cache ahead does it at the quality
that will be drawn (`WorldView.detail_of`). A world
that provides `plant_jobs()` is scattered in parallel. A world whose own `world.gd` overrides
`make_land` or `make_terrain` keeps its terrain cached if its `Terrain` returns its arrays from
`arrays()` and takes them back in `begin(cached)`, and its land if `takes_snapshot()` returns true and
`_init` returns after `super()` when `restored`. `tools/load_times.sh` shows the result: every world
should reach its first frame within 5 s from cache.

## Adding a world

Create `worlds/<name>/` with:

- `route.json`: `points` ([x east, z south, elevation], metres), `surfaces` (from/to in metres along
  the route: tarmac, earth, cobbles), `scenery` (from/to, a `kind` the world understands), `water`
  (a polyline), `places` (hamlet, farm, farm_far, church) and four `capture` points.
- `world.json`: what the application core shows of the world; generated by
  `tools/make_world_json.gd` from the route (run it after a change to the route; then `make_maps.gd`,
  which adds `map`), name and description
  editable; `panel_colour` comes from the world's `PANEL_COLOUR`.
- `world.gd`, `extends World` (see `core/world.gd`, which documents and defaults each method):

| method | gives |
|---|---|
| `land_rules()` | relief, banks, drops and woodland per scenery kind, ridge lines |
| `settings(time)` | sun, fog, glow, shadows, where the camera lifts for a view |
| `sky_material()`, `ground_material(land)`, `road_material(surface)`, `water_material()`, `ridge_material(layer)` | the look of the shared geometry |
| `rider_material(part)` | frame, black, shorts, jersey, stripe, skin, helmet, shoe, rim, shadow |
| `mesh(kind, variant)` | the meshes of its own plant kit |
| `plant(planting)` | scatter rules: `planting.put(kind, transform, cell, begin, end, custom)` |
| `extras(root, planting)` | landmarks, light shafts, particles |
| `update(s, canopy)` | called each frame with the rider's place; `minutes` is the ride's |
| `camera_rig()`, `camera(s, eye, target)` | see above |
| `rider_shadow()`, `shadow_amount(s)`, `quality_rules(quality)` | see above |
| `clock_keys()`, `apply_clock(state)` | see above |

Keys 1..n switch between the worlds found under `worlds/`. Nothing else needs registering.

`core/` changes affect every world: keep them few and additive, and re-capture the other worlds after
one.

## Notes

- The environment sets no ambient light and the Holloway's materials are unshaded (painted light). A
  world with lit materials has to add ambient light in `core/main.gd` (`_environment`) through a new
  setting.
- Capturing needs a window on an unlocked desktop; it cannot run `--headless`.
