# World spike (Godot 4.7)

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
    ./run.sh --quality igpu                    # the cheaper look
    ./run.sh --bench 16 [--report FILE]        # frame times over the whole route
    tools/bench.py GODOT_BINARY                # the whole measurement matrix
    ENGINE="--gpu-index 1" ./run.sh ...        # another GPU (default: device 0)
    ./run.sh --hud                             # the app's tiles and the free rectangle over the picture
    ./run.sh --sheet DIR --every 100           # one film-camera frame every 100 m of the route
    ./run.sh --world NAME --prepare            # fill the geometry cache and quit (works --headless)

## Before handing a world over

When a window is covered or another agent is capturing, captures, sheets and films can hang for
minutes on vsync; prefix any of them with `ENGINE="--gpu-index 0 --disable-vsync"`.

    ./run.sh --world NAME --sheet /tmp/sheet --every 100 --hud    # look at every frame
    ./run.sh --world NAME --film /tmp/film --from M --frames 300  # the longest straight
    python3 -I tools/pops.py /tmp/film                            # bursts of change: pops
    python3 -I tools/hud.py IN.png OUT.jpg panels                 # tiles with numbers (or: bare)
    tools/stills.sh DIR                                           # one still of every world
    godot --path . --rendering-method mobile -s tools/check_fades.gd
    python3 -I tools/contract_test.py GODOT_BINARY [world]        # the app's side, over UDP

`tools/stills.sh` before and after any change in `core/`, and look at both.

## Rules every world follows (core does its part)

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
above 8 % under 75 rpm, leans in bends, and casts his shadow away from the world's sun; a world gives
`rider_material` (colours and light) only.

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

## Contract with the app

Today the app starts the engine as a child process and talks UDP on localhost.

**Start** (arguments after `--`):

| argument | meaning |
|---|---|
| `--world NAME` | which world |
| `--route FILE` | a route file instead of the world's own (same format) |
| `--udp PORT` | where the engine listens for readings |
| `--report-to PORT` | where the engine sends events |
| `--free x,y,w,h` | the band the tiles leave clear, in 1920x1080 picture pixels; default `0,160,1920,490` |
| `--gap x,y,w,h` | the hole in the lower tiles for the wheels; default `690,650,500,250` |
| `--quality igpu` | the cheaper look; default full |
| `--from M`, `--clock MIN` | resume a ride |
| `--prepare` | only generate the cache for this world and route, then quit; run headless when a world or route is chosen |

**In**, one datagram each, about 4 to 10 a second; after 3 s of silence the rider stops. Either
`speed [cadence]` as text, or JSON with any of:

    {"speed": 8.2, "cadence": 88, "grade": 0.064, "distance": 12480.5}

`speed` m/s; `cadence` rev/min (leave out if unknown: it is then guessed; send 0 when coasting);
`grade` rise over run as set on the trainer (changes his posture, not the road); `distance` metres
since the route's start, laps included: errors are eased out, jumps above 30 m are taken at once.
The app's distance is the authority when sent.

**Out** (JSON datagrams to `--report-to`):

    {"event": "progress", "value": 0.42}
    {"event": "ready", "world": "holloway", "length": 2906.0, "loop": false, "build_s": 1.3}
    {"event": "position", "distance": 812.4, "length": 2906.0, "lap": 0, "grade": 0.031}   twice a second
    {"event": "lap", "lap": 1}
    {"event": "prepared", "world": "holloway", "seconds": 9.1}
    {"event": "error", "message": "cannot load world x"}

**Proposed for the product** (not built): keep this message set, carried over the same localhost
socket, plus `{"command": "pause"|"resume"|"quit"|"rect"}` from the app so that the rectangle can
change with the layout, and a version number in `ready`. UDP on localhost loses nothing in practice
and survives either side restarting; if the engine is later embedded in the app's window or process,
the same JSON can go over a pipe or a function call unchanged.


## Layout

    core/            shared by all worlds: route, landscape, terrain, scatter helper, camera, rider,
                     speed input, capture, film, counters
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

`kits/poster/` (Balcony Road, later Poster Country): the flat-poster manner.

- `kit.gd`: firs, poplars, lumpy shrubs, grass tufts, flower heads, round trees, guard stones,
  boulders, houses, church, birds; one surface each, colours in the vertices, passed in by the world.
- `shaders/`: `solid` (everything that stands: four hard tones from a painted light, per-instance
  drawing distance), `land` (field patchwork, meadow, forest and rock zones), `road`, `water`,
  `fall`, `sky` (banded gradient, ringed sun, cloud bars), `massif`, `shadow`; `poster.gdshaderinc`
  holds the light and the flat haze of distance.

`kits/patterned/` (The Hairpins, later The Old Forest): flat silhouettes carrying drawn, repeating
marks that fade into their ground colour when finer than the picture. `kit.gd` (fir with gold
stitches, tuft of arching blades, bedded rock and prism, house with lit windows); shaders `solid`
(mark chosen by UV.x), `ground` (level lines, grass arcs, scree, crag bands, first sun on crests),
`road`, `ribbon` (the road seen from afar, widened and tipped up), `sky`, `massif`, `shadow`;
`patterned.gdshaderinc` (haze, mist, antialiased stripes).

`kits/paintedsky/` (Flemish Sky, High Pasture): the painted-sky manner.

- `cloudscape.gd`: clouds strewn and baked once into two panoramas that the sky and the water read.
- `kit.gd`: painted dabs, grass, reeds, flowers, willows, poplars, crowns, firs, boulders.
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
`user://world-cache/`, one file per world and route, keyed by the route, all scripts and the engine
version (`--prepare` fills it ahead of the ride). A world
that provides `plant_jobs()` is scattered in parallel. A world whose own `world.gd` overrides
`make_land` or `make_terrain` has its land and terrain rebuilt each time.

## Adding a world

Create `worlds/<name>/` with:

- `route.json`: `points` ([x east, z south, elevation], metres), `surfaces` (from/to in metres along
  the route: tarmac, earth, cobbles), `scenery` (from/to, a `kind` the world understands), `water`
  (a polyline), `places` (hamlet, farm, farm_far, church) and four `capture` points.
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
| `update(s, canopy)` | called each frame with the rider's place |
| `camera_rig()`, `camera(s, eye, target)` | see above |
| `clock_keys()`, `apply_clock(state)` | see above |

Keys 1..n switch between the worlds found under `worlds/`. Nothing else needs registering.

`core/` changes affect every world: keep them few and additive, and re-capture the other worlds after
one.

## Notes

- The environment sets no ambient light and the Holloway's materials are unshaded (painted light). A
  world with lit materials has to add ambient light in `core/main.gd` (`_environment`) through a new
  setting.
- Capturing needs a window on an unlocked desktop; it cannot run `--headless`.
