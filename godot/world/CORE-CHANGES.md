# Changes to core/ (file, what, why, when)

- core/main.gd: prints per-stage load times and time to first frame; to find where loading goes. 2026-12-24 01:20
- core/landscape.gd: into_stream returns at once away from the water (_wet cells); same result, much faster. 2026-12-24 01:35
- core/planting.gd: fork() and merge(); scatter jobs on threads. 2026-12-24 01:35
- core/world.gd: plant_jobs(), default [plant], so existing worlds need no change. 2026-12-24 01:35
- core/terrain.gd: land and corridor arrays built on worker threads; begin()/done()/finish(), build() kept. 2026-12-24 01:35
- core/main.gd: _build is now a coroutine with a progress bar and `progress_changed` signal; input and _process wait for it. 2026-12-24 01:35
- core/world.gd: make_land(), make_terrain(), camera() hooks with defaults equal to the old behaviour; for the Balcony Road's cliffs. 2026-12-24 01:25
- core/main.gd: calls make_land/make_terrain/camera; fov from settings (default 62). 2026-12-24 01:25
- core/landscape.gd: rules "own_relief" skips the built-in relief (for subclasses). 2026-12-24 01:25
- core/cache.gd (new), core/main.gd, core/landscape.gd (snapshot, near mask), core/terrain.gd, core/planting.gd (bake()/spawn(); flush() kept): generated geometry cached in user://world-cache, keyed by route, scripts and density; --no-cache skips it. Worlds: plant() must not leave state that update() or extras() needs. 2026-12-24 01:23
- note from the Holloway agent: build_ground (Flemish Sky entry) was not present in core/world.gd or main.gd at 01:22; re-add if it was lost to a concurrent write. Timestamps above 01:22 in earlier lines were estimates.
- (Flemish Sky) build_ground is not needed: the world uses make_terrain() instead. No core change by Flemish Sky; my two earlier lines here described an edit that never happened, removed. 2026-12-24 01:23
- core/rider.gd rewritten (same part names and advance()): lofted body and bike, pedalling tied to speed, optional Rider.cadence; core/main.gd: UDP and speed file accept 'speed [cadence]'. 2026-12-24 01:24
- core/buildings.gd: skips places without pos or offset (worlds' own set pieces). 2026-12-24 01:26
2026-12-24 01:35 core/rider.gd: thicker helmet vents, the helmet read as a cap (art review)
- (Balcony Road) kits/mountains/massif.gd (new, shared; not core): more uneven ridges and apex than its first version, and consistent outward winding so that materials may cull back faces; Larch Climb stills re-captured and looked at, fine. 2026-12-24 01:50
- (Balcony Road) core/route.gd: "loop": true in route.json joins the last point to the first (spline, smoothing, point(), nearest() wrap; new var loop); routes without it unchanged. core/terrain.gd: the road of a loop runs to the full length. core/main.gd: a loop rolls over without a snap, in the ride and in --film. 2026-12-24 01:44
- (core owner) core/shaders/plants.gdshaderinc (new), core/planting.gd (bake stores the cell slack; spawn sets lod_range for meshes whose shaders include the file), project.godot (instance uniform buffer), tools/check_fades.gd (new): level-of-detail fades and near-eye shrinking. No picture changes until a kit includes the file. 2026-12-24 01:50
- (core owner) core/camera.gd (new), core/main.gd (_place uses it; --free, --gap), core/world.gd (camera_rig(); camera() now gets the new eye and target and cannot move the rider out of the tiles' gap). Mechanical adaptation: removed the camera() override in kits/leafpaint/world.gd and worlds/larch_climb/world.gd, which undid the framing (the climb rule is now in core). 2026-12-24 01:50
- (core owner) core/rider.gd (hoods, out of the saddle above 8 % under 75 rpm, freewheel tuck with level pedals below -4 % or at cadence 0, lean in bends, three-part shadow laid away from the sun; set_ride(), cast_shadow_from(), roll), core/route.gd (blend(), weighted(), scenery_mixed()), core/landscape.gd (banks and canopy change over 70 m), core/world.gd (route_override, clock_keys(), apply_clock(), a broken world no longer hangs), core/cache.gd (one file per world and route), core/main.gd (--hud, --sheet/--every, --prepare, --route, --clock, --report-to, JSON input, seam fade), tools/stills.sh. 2026-12-24 02:02
- (Balcony Road) kits/mountains/massif.gd (shared; additive only): new optional spec keys fall, glacier_form "tongue" (surfaces ice, moraine), scree, forest; a massif without them is built as before. 2026-12-24 02:07
- (core owner) core/planting.gd, core/main.gd: --no-fades, to measure what the hand-overs cost (A/B at the same load: 5-10 % fps). README: rules, tools and the contract with the app. tools/{contract_test.py,pops.py,hud.py} (the last two from the art review). 2026-12-24 02:11
- (Holloway and Larch builder) no core file changed, kits/mountains/massif.gd not changed (the Larch Climb now builds its mountains with kits/leafpaint/peaks.gd). kits/leafpaint: lod bands go through the shared fade; new needles, peaks, cloudbank shaders; _shade_map and _batch in the kit's world.gd. Both worlds' plant jobs merge the two mesh variants of a cell into one. MeshKit.box takes full sizes, not half extents (the Holloway chapel was built wrong on that). 2026-12-24 02:45
- README.md: Kits section: added kits/paintedsky/ (text only). 2026-12-24 02:43
- (core owner) The world is now a scene to instance: core/world_view.gd + world_view.tscn (`WorldView`); core/main.gd is only the harness around it (same flags, same UDP). core/camera.gd: the picture's size is a variable. 2026-12-24
- (core owner) No `res://` paths anywhere in core/, kits/ or worlds/: core/world.gd `World.root()`, ids(), dir(), route_path(); core/cache.gd. Mechanical rewrite of preload/extends/#include/load in every kit and world by tools/relative_paths.py (builders: write relative paths, or run the tool; `--check` is part of tools/embed-test/run.sh). `const SHADERS` became `var SHADERS`. 2026-12-24
- (core owner) Draw calls: core/planting.gd pools the two variants of a sparse cell and widens the cells of thin far kinds (meshes that fade only); core/terrain.gd joins ground pieces by 384 m squares, road pieces 160 m (were 80); core/rider.gd merges each moving part into one mesh (113 calls to 24). --no-batch shows the difference; stills identical by eye. 2026-12-24
- (core owner) core/world.gd quality_rules(quality) (default nothing), applied in planting; igpu tier is now density 0.5, range 0.7, no glow. --bench holds a budget (p95 12 ms, 1200 calls, 3 M triangles, 300 k instances) and exits 1 over it; --stats bills calls and triangles by owner. 2026-12-24
- (core owner) Caching of own land and terrain: core/landscape.gd takes_snapshot()/restored; a Terrain that returns arrays() and takes begin(cached) is cached. Mechanical adaptations: worlds/balcony_road/{terrain,cliffs}.gd (tiles and cliff meshes), worlds/high_pasture/terrain.gd (tiles), worlds/hairpins/land.gd (snapshot). tools/load_times.sh: all six under 5 s from cache. 2026-12-24
- (core owner) "Invalid Group ID" on quit or release: core/terrain.gd forgets a collected group, core/world_view.gd waits each task once; checked for all six worlds (capture, quit during build, prepare). 2026-12-24
- (core owner) core/rider.gd: the throw of the bike out of the saddle was overwritten by the placing and never showed, and the shadow tilted through the road out of the saddle and in bends; both fixed (Rider.throw, applied by the view), rise 0.14 m, throw 0.085 rad. 2026-12-24
- (core owner) core/world_view.gd: an open route's rider is drawn 8 m in at its start (no road behind the first metre); core/route.gd: scenery and surface spans wrap on a loop. 2026-12-24
- (core owner) Camera at 11514 m on the Balcony Road: with tools/check_camera.gd (new) the shared camera is smooth there; jerks of up to 0.34 m a frame elsewhere on that route came from the world's camera() sway and were gone after its builder's change of 02:57. All six worlds now ride their whole route without one. 2026-12-24
- (core owner) tools/make_world_json.gd (new) writes worlds/*/world.json for the application core; run it after a route changes (`-- --check` says whether needed). Names and descriptions in the files are kept. 2026-12-24
- (core owner) The rider's ellipse shadow is gone: core/shaders/rider_shadow.gdshader(inc) (new), core/rider.gd draws each part's mesh a second time flattened along the sun (Rider.cast_shadow replaces cast_shadow_from), core/world.gd rider_shadow() (colour and strength from your rider_material("shadow"), which now only supplies those) and shadow_amount(s). kits/*/shaders/shadow.gdshader are no longer drawn by the rider. Balcony: return 0 from shadow_amount in the cliff's shade. 2026-12-24
- (core owner) worlds/balcony_road/world.gd (mechanical): the birds not added to the scene are freed; 29 nodes and their meshes leaked at every release. 2026-12-24
- (core owner) tools/flicker.py: the reviewer's strobing measure, beside pops.py. 2026-12-24

## For the builders: your bill (--bench / --stats, 2026-12-24 ~04:00; budget p95 12 ms, 1200 calls, 3 M triangles, 300 k instances)

### High Pasture
- 3475 draw calls at the worst place (1572 at igpu), 406 k instances. `stone` alone is 364 calls for 9600 pebbles: its shader lacks plants.gdshaderinc, so core cannot widen its cells; include it, or plant in cells of 128 m or more. (terrain) 329 calls: your tiles are one instance each, merge the far ones. `extras` takes 7 s on the main thread at every start (a host shows a stuck bar): make it cheaper or move it into plant_jobs. tuft + tuft_mid + tuft_long hold 308 k instances.

### The Holloway
- 947 k instances and 5.0 M triangles (4.6 M at igpu) since the route became 11 km. clump0/1/2 are 90 of the 137 Mtris planted; puff1 is 100 of 345 calls. A thinner `quality_rules("igpu")` would help at once: e.g. {"keep": {"clump*": 0.7, "herb*": 0.6, "grass0": 0.6}}.

### Flemish Sky
- 459 k instances (tuft_long, tuft, tuft_short, tuft_mid: 365 k). (extras) 203 calls and (terrain/polder) 208 calls of 594: one mesh or MultiMesh per material, in pieces of 300-400 m. extras 2.4 s on the main thread.

### The Balcony Road
- 912 calls, inside the budget now. Your terrain.gd and cliffs.gd were adapted to be cached (stash/replay of the cliff meshes): a mesh made outside `_add` is not cached and would be missing on a cached start. (terrain) 250 calls: the cliffs' 40 m chunks could be 160 m.

### The Larch Climb, The Hairpins
- Within budget in calls, triangles and instances. The far conifers are the Hairpins' largest bill (fir2: 80 calls, 0.3-0.7 Mtris).

### Poster Country (new)
- Within budget in counts. A first build spends 16 s in terrain and 9 s in land: override takes_snapshot() (and return after super() when `restored`), return your arrays from Terrain.arrays() and accept them in begin(cached).
- (Holloway and Larch builder) no core file changed. kits/leafpaint: clump(core), leaf shader `calm` (look.calm, Holloway only), fewer points per leaf, road_shade, sky cloud join. Holloway route 11.17 km, Larch 6.74 km, both loops. A stream in route.json that crosses the road can lie above it (seen on the Holloway, avoided by keeping the water clear). 2026-12-24 03:50

## Asked by the application's interface (godot/), 2026-12-24

- **A field `panel_colour` in `worlds/<id>/world.json`**, a string such as `"#13241b"`: the colour of the ride screen's panels over that world (the art review, `.plans/world-review-2026-12-24.md`, "The tiles over the worlds": the world's deepest shadow, darkened to a lightness under 15 of 100). The interface draws it at 0.90 opacity; without the field it draws its neutral panel, as it does now. The review's values: holloway `#13241b`, larch_climb `#15261f`, flemish_sky `#1b2733`, high_pasture `#1d2a35`, balcony_road `#2a2236`, hairpins `#0e2228`. `tools/make_world_json.gd` writes only the keys it knows and would drop the field: it has to carry it over, as it does the name. `godot/world/` links to `core/`, `kits/`, `worlds/` and `world_view.tscn` here, so the app reads the files as they are.
- core/main.gd _bench: --from METRES holds every stretch of the run at that place (worst-place frame time); nothing changes without it. (worlds builder) 2026-12-24 04:15

## A view freed while it builds can hang the app (2026-12-24, interface)

`WorldView._exit_tree` waits for its retired build threads with `delay_msec` on
the main loop, and the build thread can be waiting for that loop: freeing a view
about 2.5 s into the build of `larch_climb` never returns (seen with
`real-core.sh`, reproduced twice with a small script; freeing after 0.3 s returns
after 2.5 s). `release()` alone is fine, and `prepare` reaps the old thread
while the loop runs. The interface now keeps one view in the tree for as long as
it lives. What is left: closing the app while a world is building.
- core/world_build.gd (new), core/world_view.gd: the world is built on a thread, then hung in the scene a few nodes a frame before it is shown; release() no longer waits. World code up to extras() now runs off the main thread: nothing that needs the scene tree. (core owner) 2026-12-24 05:20
- core/planting.gd spawn(): off the main thread, instance buffers go to the renderer 2 MB at a time, with a pause (one flush of all of them held a frame 280 ms). (core owner)
- core/planting.gd, core/main.gd: stats' vertices and triangles are read by table(), not while spawning (each read waited for a frame). (core owner)
- core/main.gd: --bench without --from had been holding every stretch at 0 m since 04:15 (the default "0" read as given): every figure taken with it since then is of the start line only. Fixed; --worst FILE, --lap, --first-frame new; BENCH lines carry mode, at_m, first_frame_s. (core owner)
- worlds/*/world.gd: const PANEL_COLOUR; tools/make_world_json.gd writes panel_colour; tools/bench_all.{sh,py} new. (core owner)
- core/world_view.gd: after a long frame the road ridden is made up from the clock (the engine caps delta); ride() takes `lost`. main.gd --first-frame --watch; bench_all has longest-frame columns; contract_test.py takes a free port; embed test stalls frames. (core owner)
- (Holloway and Larch builder, round four) no core file changed. kits/leafpaint: land.gd (Landscape with tabled bank/canopy, returned by make_land), tnoise.gdshaderinc + ground and road drawn after the plants (render_priority 1; this was 5-10 ms of GPU: **worth checking in every world with its own ground shader**), profile.gd (GPU cost by layer), peaks and tree-shadow map cached in user://world-cache (peak-*, shade-*). 2026-12-24
  - **For the core owner, budget:** Holloway draws 3.4-3.6M triangles in its worst frames and holds 947k instances (11 km, three levels of detail per mass) at p95 7.2 ms, GPU 5.6 ms (bench, load 5). Instances are a total for the whole route (memory 61 MB, hidden cells cost nothing), so a fixed 300k punishes long routes; suggest instances per km of route (100k) or drop it for video memory (270 MB here), and 4M triangles for unshaded leaf worlds, p95 and GPU ms being what matters.
  - **For the core owner, load time:** `Landscape._make_base` takes 7 s single-threaded on an 11 km route (grid nodes x route samples), and the step between "extras" and the first frame ("stage") 3-10 s.
- core/world_view.gd, world_build.gd: a view freed or an engine quit mid-build no longer hangs: nothing waits on the main thread (but at the engine's own end, where nothing left needs the main loop), sources are loaded beforehand (load() from a task needs the main loop), the build is a pool task; views given up are collected on later frames. Answers "A view freed while it builds can hang the app": the interface's one-view workaround is no longer needed. sky_material() is made before terrain.finish and extras() again. main.gd --stats gives GPU ms by owner; bench_all has a start budget. (core owner) 2026-12-24 06:30
- core/rider.gd: the cranks turned backwards (the pedal's z had the wrong sign, against the chainring and the wheels); tools/check_pedals.gd new. Its own change, apart from the quality level. (core owner) 2026-12-24
- core/high.gd (new), core/world_view.gd, world_build.gd: a quality level "high" (HIGH, beside IGPU): msaa 4 (8 now accepted), real sun shadows through lit twins of the painted shaders, lit haze on Forward+ (follows the canopy), no-shadows/no-air switches. Nothing changes at "full" and below. (core owner) 2026-12-24
- core/main.gd: a harness run that lingers after quit() on Wayland is killed by a watcher (engine hang in ~DisplayServerWayland). tools/bench_all.py: --engine, --size, --tiers, --no-starts, COACH_BENCH_DIR, keeps a hung run's output. (core owner)
- tools/make_pictures.gd (new), worlds/*/world.gd const PICTURE_AT, picture.webp; tools/make_world_json.gd writes "picture". (core owner)
- core/world_view.gd: sources are preloaded with load() sliced over frames, not load_threaded_request, which left objects alive at exit; tools/check_leaks.sh. Committed as 7b8e305. (core owner) 2026-12-24
- core/high.gd: painted shade maps stay at "high" (Larch Climb lost its road shadows); worlds/holloway, old_forest: a lighter "high" shade. (core owner) 2026-12-24
- core/high.gd, world_view.gd, world_build.gd: switches contact, glow-more, long-shadows (off by default); tools/compare.gd, bench_high.sh/.py. (core owner) 2026-12-24
- worlds/*/world.gd const ANCHOR; tools/make_world_json.gd writes "anchor". (core owner) 2026-12-24
- core/world.gd: map_bounds, map_floor, map_parcel, map_ponds (only the map tool calls them); core/noise.gd (new), the shaders' noise in GDScript; tools/make_maps.gd, map_painter.gd (new) write map-{dark,light}.webp and "map" in world.json; make_world_json.gd keeps "map", and its --check fails for a world without one. (core owner) 2026-12-24
