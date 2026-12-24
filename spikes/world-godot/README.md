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
  bands, light shafts, air specks and the camera on slopes come with the base.

- `kit.gd`: leaf, leaf clumps in three densities, herb rosettes, ferns, grass, flowers, sinuous
  trunks, larches, conifers, boulders, far rounded trees, fence posts. Surface names are the material hook.
- `shaders/`: `leaf` (six-tone ramp, sway, dapple), `puff` (far trees), `paint` (two-tone solids and
  rider), `ground` (fields, verge, woodland floor), `road` (earth, old tarmac, cobbles, grass crown),
  `coins.gdshaderinc` (dappled light), `massif` (far mountains for `kits/mountains/`), `sky`, `water`, `shaft`, `motes`, `falling`, `shadow`. All take
  their colours as uniforms. A world that needs a different shader adds its own under
  `worlds/<name>/shaders/`; change a kit shader only if both worlds of the pair should change.

`kits/poster/` (Balcony Road, later Poster Country): the flat-poster manner.

- `kit.gd`: firs, poplars, lumpy shrubs, grass tufts, flower heads, round trees, guard stones,
  boulders, houses, church, birds; one surface each, colours in the vertices, passed in by the world.
- `shaders/`: `solid` (everything that stands: four hard tones from a painted light, per-instance
  drawing distance), `land` (field patchwork, meadow, forest and rock zones), `road`, `water`,
  `fall`, `sky` (banded gradient, ringed sun, cloud bars), `massif`, `shadow`; `poster.gdshaderinc`
  holds the light and the flat haze of distance.

`kits/mountains/massif.gd` (any manner): geometry of a far mountain with ridges, gullies, a snow line
and an optional glacier. `Massif.build(parent, spec, material)`; the world supplies the materials of
the surfaces "rock", "snow" and "ice" (back faces culled; `kits/poster/shaders/massif.gdshader` is one).
Shared and additive only. Optional spec keys: `fall` (flank profile), `glacier_form: "tongue"`
(ice and moraine lying on the flank), `scree`, `forest`; absent, the massif is as before.

A route file with `"loop": true` is closed by `core/route.gd`. Where windows are covered, captures
and films can hang on vsync: run them with `ENGINE="--gpu-index 0 --disable-vsync"`.

A world whose relief the land rules cannot describe overrides `make_land()` and `make_terrain()`
(see `worlds/balcony_road/`), and may have the last word on the camera with `camera()`.

## Loading

Terrain and scatter run on worker threads behind a progress bar, and the result is cached under
`user://world-cache/`, keyed by the route, all scripts and world files and the engine version. A world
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

Keys 1..n switch between the worlds found under `worlds/`. Nothing else needs registering.

`core/` changes affect every world: keep them few and additive, and re-capture the other worlds after
one.

## Notes

- The environment sets no ambient light and the Holloway's materials are unshaded (painted light). A
  world with lit materials has to add ambient light in `core/main.gd` (`_environment`) through a new
  setting.
- Capturing needs a window on an unlocked desktop; it cannot run `--headless`.
