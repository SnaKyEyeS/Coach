# The protocol between Coach's host and its clients

Version 1. The host (`coach-host`) owns the app: devices, ride, recording, store, sync, coach. A client shows it and passes on what the rider wants: the interface (`godot/core/core_client.gd`), the command line (`coach host …`), tests (`coach_host::client`).

The types are in `crates/coach-host/src/protocol.rs` (messages) and `crates/coach-app-core` (`wire.rs`, `command.rs`: states, commands, answers, failures). This page says what they mean to whoever writes a client.

## Finding the host

One host serves one data directory. Its address is in

```text
$XDG_RUNTIME_DIR/coach/<key>.json
```

`<key>` is made from the path of the data directory: absolute, without `.`, `..`, double slashes and a slash at the end, links not followed; of its SHA-256 the first 16 hexadecimal digits. For `/home/rider/.local/share/coach` that is `cdd9ec0848c4be00`. The data directory is `$COACH_DATA_DIR`, else `$XDG_DATA_HOME/coach`, else `~/.local/share/coach`. On macOS the last is `~/Library/Application Support/Coach`, and `run` in it stands for `$XDG_RUNTIME_DIR/coach` where that is not set.

The virtual worlds are looked for in the directory of `--worlds DIR`, else of `$COACH_WORLDS_DIR`, else in `share/coach/worlds` beside the directory of the program (`bin/coach-host` and `share/coach/worlds` of one installation; in the bundle of macOS, `MacOS/coach-host` and `Resources/worlds`), else nowhere. The rider has no say in it: the two ways of naming a directory are for development. `start` and `launch` hand the directory to the host they start, and `launch` to the interface as `COACH_WORLDS_DIR`. A host that already runs keeps its own. A world's `world.json` can say in `road_width_m` how wide its road is drawn, in metres, where it is narrowest (`godot/world/tools/make_world_json.gd` reads it from the mesh). Races there are ridden on so much road. Without it, or with null, the road is an ordinary one of 6 m, as every road is that is no world's; a number that no road has is reported in `worlds.problems`, and the road taken for an ordinary one.

```json
{
  "protocol": 1,
  "socket": "/run/user/1000/coach/cdd9ec0848c4be00.sock",
  "secret": "9f…64 hexadecimal digits…",
  "pid": 4711,
  "build": "5f1d0c9a7b3e",
  "run": "1c0a55f2b7e39d04",
  "data_directory": "/home/rider/.local/share/coach"
}
```

`build` names the sources the host was built from (the same sources, the same name); a host from before 2026-12-24, noon, has none.

The file and the socket can only be used by the user (mode 0600, directory 0700). The secret is another one in each run.

No file: no host. A file at whose socket nobody listens: the host was killed. In both cases a client may run

```text
coach-host start [--data-dir DIR] [--worlds DIR] [--sim]
```

which returns when a host listens (exit code 0), or fails with a sentence on standard error. It is safe to call at any time and by several at once: there is never more than one host. Then read the file again.

`start` and `launch` replace a host of another build by one of their own, unless a ride is on: then it stays until the next `start` after the ride, and `launch` says so. `launch` hands the interface the name of its build in `COACH_BUILD`. A package whose interface starts first has that name in the project setting `coach/build` instead. An interface whose `COACH_BUILD` is not `welcome.build` talks to an older core: some of what it shows may be missing. It should say so, and run `coach-host start` when no ride is on (`ride` is `idle` or `over`); if the builds still differ then, the interface itself is the old one, and has to be closed and opened.

## Transport

A Unix stream socket. Each message is one JSON value in UTF-8 on one line, ended by a line feed (0x0A); inside a message a line feed only appears escaped. A line from a client may be 4 MiB long. There is no limit in the other direction; a few hundred kilobytes occur.

A message is an object with one field, whose name is its kind, or the kind alone as a string if there is nothing to say: `{"command": {…}}`, `"alive"`. **Fields and kinds a client does not know are to be passed over**: they were added later.

## The conversation

```text
client                                  host
  hello  ─────────────────────────────▶
         ◀─────────────────────────────  welcome        (or refused, and the end)
  subscribe ──────────────────────────▶
         ◀─────────────────────────────  states         every area asked for
         ◀─────────────────────────────  states         what has changed, again and again
  command 7 ──────────────────────────▶
         ◀─────────────────────────────  states         what the command changed
         ◀─────────────────────────────  answer 7       (or failure 7)
  alive  ─────────────────────────────▶
         ◀─────────────────────────────  alive
         ◀─────────────────────────────  bye            the host ends
```

### Client to host

| Kind | Example | Meaning |
|---|---|---|
| `hello` | `{"hello":{"protocol":1,"secret":"9f…","client":"interface"}}` | First, once, within 5 s. `client` is for the log |
| `subscribe` | `{"subscribe":{"areas":["ride","live_ride"],"services":["chat"]}}` | What to be sent from now on, instead of what was asked before. Without `areas`: all. Without `services`: none |
| `command` | `{"command":{"id":7,"command":{"zoom":{"zoom":"in"}}}}` | Something to do. `id` is any whole number the client has not in use |
| `restart` | `{"restart":{"service":"chat"}}` | Have a service that failed started now, see below |
| `tell` | `{"tell":{"service":"chat","message":{"send":{"text":"How was my week?"}}}}` | Something for a service, see below |
| `alive` | `"alive"` | Nothing to say, but still there |

### Host to client

| Kind | Example | Meaning |
|---|---|---|
| `welcome` | `{"welcome":{"protocol":1,"run":"1c0a…","host_version":"0.1.0","build":"5f1d…","data_directory":"/home/…","is_simulated":false,"areas":["calendar",…],"services":["chat"]}}` | The client is let in. `run` is another one after a restart |
| `refused` | `{"refused":{"reason":"version","message":"This program speaks version 2 …","protocol":1}}` | It is not; the connection ends. `reason`: `version`, `secret`, `no_hello`. `message` is for the rider |
| `states` | `{"states":[{"revision":42,"state":{"live_ride":{"ride":{…}}}}]}` | Areas as they are now |
| `answer` | `{"answer":{"id":7,"answer":"done"}}` | The command was carried out |
| `failure` | `{"failure":{"id":7,"failure":{"kind":"not_now","message":"A ride is in progress.","details":[]}}}` | It was not. `message` is for the rider |
| `event` | `{"event":{"service":"chat","event":{"text":{"conversation":"01a2…","text":"Well "}}}}` | Something a service tells |
| `missed` | `{"missed":{"events":120}}` | The client was too slow and has missed so many events of services |
| `not_understood` | `{"not_understood":{"message":"unknown variant `dance`, …"}}` | A line that is no message, or a `tell` that makes no sense. It was passed over. A defect of the client |
| `alive` | `"alive"` | Nothing to say, but still there |
| `bye` | `{"bye":{"reason":"idle"}}` | The host ends in good order. `reason`: `idle` (nobody was there), `stopped` (by a signal), `defect` |

### Payloads

An example of every state, command, answer and failure is in `crates/coach-app-core/tests/golden/` (`states.json`, `commands.json`, `answers.json`, `failures.json`), long lists cut to three. A test compares them with the types. The rules for names, units and times are at the top of `crates/coach-app-core/src/wire.rs`.

**What can be done** stands in the states as offers, each ready for a button:

```json
{"action": "forget", "label": "Forget", "command": {"forget_device": {"address": "00:11:22:33:44:55"}},
 "refused_text": "In use by the ride.", "confirm_text": null, "about_text": null,
 "is_advised": false, "is_chosen": false}
```

A client draws the offers it is given and sends their `command` as it is, in a `command` message; it never works out from a status or a text whether something can be done. `command` is always an object, `{"stop_search": null}` where there is nothing to say with it (the bare word is read as well); it is null where the rider has to give something first: `action` says what. With `refused_text` the button is shown and cannot be pressed. `confirm_text` is to be asked before. `is_advised` marks the one that leads, the main button of those it stands among: at most one. `action` is one word for each thing that can be done, by which a client knows an offer again.

For GDScript, `godot/ui/data/core/core_types.gd` has a class for each object of the states; the test `reading` of `coach-app-core` writes it. `godot/ui/dev/fixtures/recorded/*.jsonl` are lines a host has really sent; the test `record` of `coach-host` writes them and says how they are to be read.

- A choice is its name, `"start_ride"`, or an object with one field, `{"zoom":{"zoom":"in"}}`. A name may also be written as `{"start_ride": null}`.
- Paths in commands (`import_file`) have to be absolute: the host's working directory is another one.
- Whole numbers have to be written without a point: `5`, not `5.0`. Godot writes the second for a float; `core_client.gd` puts it right.
- `connect_intervals` holds a key: do not log commands.

## States

- Each area has a revision that counts its changes from 1 **in one run of the host**. After a connection to another `run` they begin again: replace what you have.
- After `subscribe` the present state of every area asked for comes in one message, then only areas that have changed, whole. A state is not changed in part and never needs the one before. Whoever asks again may still get what was on its way for the earlier `subscribe` first: take every state for the area it names, and wait for no order.
- **The areas in one `states` message belong together.** Take all of them in, then act on them. `live_ride` changes about five times a second during a ride, everything else at most once a second.
- Changes less than 16 ms apart are sent together.
- `ride_setup` follows the ride: it is told again when a step begins, the rider changes something or the ride pauses. It has the workout with its steps and sets as they are now, and what can be done. `live_ride.ride.step` counts into `ride_setup.ride.workout.steps`.
- `ride_road` has the road of the ride, null without one: its whole profile as altitudes at even distances (every 10 m, or wider on a road of more than 80 km), its map, and its climbs with their stretches. It is told once, when the ride starts. On a loop a climb may go on past the end of the lap: its `end_m` is then larger than `length_m`. `live_ride.road` says where on it the ride is, and which climb is near.
- `live_ride.graph` says which part of the workout or of the road the graph shows now, movement included: draw from `from` to `to` and glide from one state to the next. For a road both are metres since the start of the ride; the place in the lap is what is left after whole laps. It is null in a ride with neither.
- `ride_curve` has the power of the whole workout so far, in up to 600 places along the strip, and the times in the zones. It is told again when another place is full, and at least every ten seconds.
- `preparation.ride.page` is the kind of page a ride has before it, in the words of `choose`: `workout`, `ftp_test`, `free` or `race`. On the page of a test `preparation.test_page` has a line about where the rider stands (`head_text`) and the `tests` to choose from: each with its `name`, `duration_text`, its `workout` as it would be ridden (`blocks` to draw, `lines` in words) and the `offer` that takes it (what it is like in `about_text`, why it cannot be ridden in `refused_text`, the one taken with `is_chosen`); on every other page it is null. `rider.test_offer` leads to that page from elsewhere; `past_tests` are those that were ridden, the latest first, each with the offer that opens its ride: the page needs no other area. The `ftp_text` of each says what its figure is, by what became of the proposal ("FTP 190 → 196 W proposed", "FTP 190 → 196 W", "FTP 190 → 196 W, declined", "FTP 190 W confirmed"), counted from the FTP it was ridden with; null if the test says nothing, and `outcome` says why. For a session that is planned they change the setting, and it stays the session that is ridden. `ride_kind` says something else: what makes the ride hard.
- `choose` {`ride`, `place`} chooses the next ride and, with `place` (the words of `choose_place`), where it is ridden, in one. Without `place` the place stays what it would be.
- `home` is the home page. `layout` says which it is: `first_start` (until the first ride, or until a trainer is remembered and weight and FTP are set), `today` (a plan is followed) or `ride` (none is); null until the calendar has been read. It has `heading_text` and `line_text`; `today` (its `sessions`, each with its `offer`, a done one with the offer that opens its ride) and `tomorrow`; `quick_starts`, always free ride, race and workout, each with what was chosen last (`ride`, the command that rides it; null without a workout) and `choose`, the way to another (`change_place` and `new_race` carry a `choose` for the page before the ride, where the client opens the road picker; `choose_workout` has no command: the library); the one to fill is the offer with `is_advised`. `goals`, `ftp`, `last_ride`, `week` (seven `days`, each with its day of the calendar), `coach` (the last line with its offers, how many proposals wait) and, in a first start, `steps`. What was chosen last is read from the recorded rides and the saved race; nothing is stored for it.
- `preparation.ride_offers` are the ways into a ride, for a menu: `ride` (the session that is next, whichever day it is of; it alone has `is_advised`, and `about_text` says which it is), `ride_free`, `ride_race`, `ride_test` and `choose_workout` (no `command`: which one is asked in the library). Without a session to come the first is missing, and none leads.
- A line that puts several things together comes ready, and is shown as it is: `facts_text` (a session, a card, a workout, a plan, a route, a climb), `head_text`, `about_text`, `load_label`, `headline_text` with `detail_texts` (what stands beside a week), `step_text`, `step_done_text`. A client joins none itself. `…_number_text` is a number whose unit stands apart.
- A setting of `form_kind` `folder` holds the whole path of a folder, or nothing; `value_text` is that path, or "None". It is not typed: the client asks for it with the computer's own dialog.
- `problem_text` of a pod of shifters says when Zwift has locked it, as the pod tells itself: it is connected then and its buttons do nothing. Nothing is sent to it, nor to Zwift, because of that.
- The answer `imported` has a sentence for the rider in `text`, whatever kind of file it was.
- `battery_low_text` of a device, in `devices.remembered[]` and `preparation.devices[]`, is there only when its battery is getting low (20 % or less). Nothing else says anything of batteries, but for the number in `battery_percent`.
- A block of a workout with `is_free` has no target on purpose: the rider chooses his power there. It is no rest. Its height is the power it is meant for, if there is one, as the long effort of the 20-minute test has; `has_height` says so. A free stretch in any other workout has none: `has_height` is false, its sides hold half of the FTP only so as to be numbers, and no height is to be drawn. The steps of a ride (`ride_setup.ride.workout.steps`) have both words as well. What was ridden never has it.
- A training plan has a length in weeks and sessions by week and day, and no dates until it is **followed**: then its sessions are entries of the calendar. Several plans can be followed at once.
- `plan.plans` lists every plan, the followed ones first: name, `goal_text`, `weeks_text`, `hours_text`, `shape` (a bar per week, its planned load as a share of the highest), `state_text`, `progress` while it runs, and its `offers` (open, follow or stop following, rename, duplicate, export, delete). `plan.goals` has the goal of every followed plan that is today or later, the nearest first: what the home shows, under `goals_title_text`.
- `open_plan` has one plan as a whole and one of its weeks in full, null until `open_plan` {`id`} and after `close_plan`. `weeks` are all of its weeks, each with the offer that shows it (`open_plan_week` {`week`}); `week.days` are seven, Monday first, with the plan's sessions, each with what can be done with it and, while the plan is followed, the calendar's card of it and the day that entry stands on (`calendar_date`). The week comes with its `heading_text`, `totals_text` and `about_text`. `move_weeks` and `move_days` are the choices for `move_plan_session`; `replace_plan_session_workout` takes a workout of the library. It follows every change, and closes by itself if the plan is gone.
- `plan_grid.grid` is one plan as a grid to be edited by hand, null until `open_plan_grid` {`id`} and after `close_plan_grid`. `weeks` are all of its weeks: each day says whether it `accepts` a session, the words for adding (`add_text`) and moving (`move_text`) there, and its sessions, each with `refused_text` when it cannot be changed or moved (it was ridden, or is being ridden) and its `remove` offer. `create_plan` {`name`, `weeks`, `goal`, `goal_date`} makes an empty plan and answers `made_plan`. `edit_plan` {`id`, `change`} takes one thing the hand did: `{"add": {week, weekday, session}}` (`{"workout": id}`, `{"test": "ftp"}` or `{"plain": {title, length}}`), `{"move": {session, week, weekday}}`, `{"set_workout": {session, workout}}`, `{"remove": id}`, `"add_week"`, `"remove_last_week"`, `{"name_phase": {first_week, last_week, name, notes}}` or `{"rename": text}`. The length of a plain session and the date of a goal are sent as typed; the core reads them. It goes through the same changes as the coach's tools, is kept at once, and `last_change.offer` takes it back (`undo_plan_edit` {`id`}), one change after another while the app runs. A followed plan takes nothing on a past day.
- `preview_follow` {`id`, `starts`, `ends_on_goal`, `from_week`} answers with `follow`: the Mondays and first weeks that can be chosen, which are chosen, what follows from that in sentences, and the offer that follows it (`follow_plan`), refused with its reason if the start is not before a goal still to come. A goal that has passed is left out of it (`goal_passed_text` says so). Ask again for every choice; nothing is decided by the client. `starts` and `from_week` may be null, for the usual ones.
- `stop_plan` and `delete_plan` take off the calendar what was not ridden; their offers say so in `confirm_text`, and that it leaves intervals.icu too if the calendar is mirrored. So do the warnings of a proposal that would do it, once. While a session of the calendar is being ridden, or an interrupted ride of one is neither saved nor discarded, whatever would take it away, move it to another day, change its workout, test or length or have it done by another ride is refused with the reason: `delete_session`, `move_session`, `fulfil_session`, `replace_plan_session_workout`, `remove_plan_session`, `move_plan_session`, `stop_plan`, `delete_plan`, `undo` and the accepting of such a proposal, whose card says the reason too.
- `plans` of a proposal: the plans it concerns.
- `workout_editor.editor` is the workout that is being made or changed by hand, null unless `open_workout_editor` {`of`: `"new"`, `{"edit": id}` or `{"duplicate": id}`} opened one, and again after `save_workout_draft` and `close_workout_editor`. Nothing of the library changes before the save. `change_workout_draft` {`change`} takes one thing the hand did: `{"name": text}`, `description`, `add_tag`, `remove_tag` (its place); `{"add": preset}` (`warm_up`, `steady`, `ramp`, `intervals`, `cool_down`, `free_ride`, after the chosen step), `{"add_into": {repeat, preset}}`; `remove`, `duplicate`, `group`, `ungroup`, `choose` (an `id` of a row); `{"carry": {id, before, into}}`, `{"nudge": {id, down}}`, `{"times": {id, times}}`; `{"step": {id, change}}` with `minutes`, `seconds`, `kind`, `value` {index, value}, `unit`, `"add_cadence"`, `"remove_cadence"`, `cadence` {index, rpm} or `cue`. An edge of the shape is pulled with `{"drag_start": {block, edge}}` (`length`, `target`, `from`, `to`), `{"drag": share}` (of the time axis for a length, of the plot's height for the others) and `{"drag_end": {keep}}`: the core snaps (a length to 30 s under 10 min and to a minute above, a target to whole per cent or 5 W) and says in `drag.text` what it stands for. `shape` has its positions and heights as shares of the plot. `save.refused_text` says why it cannot be kept; `cancel.confirm_text` is there when something would be lost. A save over a workout that was changed or deleted meanwhile is refused; `overtaken_text` then says so and `save` is `save_workout_draft_as_copy`. `is_incomplete`: only a name or a step is missing, which is no warning.
- A ride that was found at intervals.icu without the app having sent it stands there as a sent one does (`upload_state` is `sent`, `upload_page_url` leads to it, nobody is asked about it), and `upload_text` says "Already on intervals.icu" and no time.
- What the rider says of a ride is in `ride_review.ride`, of any ride, one taken in from elsewhere included. `feel_offers` are the five words for how it felt and `effort_offers` the ten steps of how hard it was: their commands are ready, and the one he gave has `is_chosen`; `feel_text` and `effort_text` say it, null before he did. `note_text` is his note; for `note_offer` the text is asked for and sent with `annotate_ride`. The scale of the feel is that of intervals.icu and has its direction: 1 is the best, 5 the worst.
- What he says of a ride follows it to intervals.icu (how it felt as `feel`, the effort, and the note as the activity's `description`): with it when it is sent or found there, and whenever he says it later. The note goes only to a ride that the app uploaded, never to one only found there. `ride_review.ride.annotation_state` is `waiting`, `sent`, `kept` (the service has something else, which is never replaced unless the app set exactly that itself) or `refused`, and `annotation_text` says it; both are null if nothing is said of it or the ride is not there. `upload_state` and `upload_text` stay those of the ride. What he clears here is not cleared there. Of a ride found there nothing goes while rides are set never to go. Nothing of it goes to Strava.
- `plan.plans[].file_name` is what to call the file when a plan is exported; its text is the answer to `export_plan`. An imported plan is not followed.
- `ride_review.ride.page` says what a ride was, in the words of `preparation.ride.page`. After an FTP test `test_text` says what it rests on and `test_stretch` where that is on the chart (`from` and `to`, 0 to 1); the zones that would follow are in the proposal of the new FTP, `power_zones_after`, in the rows of `rider.power_zones`, with `power_zones_after_text` for the heading over them (it is another one once the proposal is answered).
- `ride_review.ride.planned.text` is the line of what was planned and how close the ride came to it.
- `chosen_route` has the route the next ride goes along, whether a picker is open or not: its title, a line about it, the world's picture, and `preview`, which is the same object as in the pickers. It is an area of its own because it is large and changes with the choice only. `preview` is one lap of a road that has laps; whoever shows several repeats it. Its `figures` are in the order they are shown, each with its name; its `bands` are the coloured pieces of the profile, as shares of the way; its `landmarks` have their share and their kilometre. **North is up, and nothing is turned**, neither here nor in the positions of a ride: the top of a world's plan is north on Earth. `backdrop` is the world's own map, with its edges in the scale of the line and the colour around it, or null: then the line stands on the plain ground. An imported route has `track` instead, and is shown over a map of the streets with `open_route_map`.
- `route_picker` has the worlds and routes to choose from, with a preview of each. It is null until `open_routes` and after `close_routes`, because it is large. `choose_route` chooses a world and a route in one; every route comes with that command. What is chosen is in `preparation.chosen_place`, whether the picker is open or not.
- `ride_stage` has where the ride is, as a word, and how it ended; `ride_review` has the ride that is open. They replace `ride` and `review`, which are a word at one time and an object at another, and which stay until protocol 2.
- Fields that go are marked "Old" in `godot/ui/data/core/core_types.gd`, with what to read instead.
- `route_map` has one imported route large over a map, null until `open_route_map` {`route_id`, `width_px`, `height_px`, `view`} and after `close_route_map`. The line is there with the answer to the command; the tiles are paths of files that follow one by one, each with its place in the picture (parts of its width and height, from the upper left). **`attribution_text` has to be on the picture whenever it is there, and behind nothing.** `landmarks` have their place in the picture, and `scale_text` and `scale_share` are its scale. An imported route has the waypoints of its file as landmarks, those within 100 m of the road. There is one such map at a time: whoever shows one asks for it, in its size. `close_routes` puts it away too, unless it is that of the chosen route. Close it when it is not looked at: until then the core asks a public server for what is missing.
- **A view of that map**, zoomed or moved: `view` is left out or null for the whole route, else {`of`, `x`, `y`, `zoom`}. `of` is the `view` of a `route_map`, handed back as it was told (the interface does nothing else with it); `x`, `y` is the place of that picture, in parts of its width and height, that is to be in the middle; `zoom` is how many times as large as there. It may be asked in another size than `of` was. The core brings it within the route's surroundings: the middle stays within the route's bounds widened by a fifth of their longer side, no closer than tiles of zoom 17 drawn as they are, no further out than the whole route. The answer is a `route_map` as ever: `asked` is the `view` of the command, to tell which request a picture answers; `is_whole`; `reach` says in parts of this picture how far one can go from it (`closer` and `wider`, how many times as large or as small; `left`, `top`, `right`, `bottom`, where the middle may be; `home_left`, `home_top`, the middle of the whole route); `line`, `landmarks` and the scale are those of the view (closer up, the line has every bend of the road, so it may have many more points). `under` has the tiles of the picture before, in their places in this one, to be drawn below `tiles` while those are on their way; it is empty once they are there. A view has no more tiles than any picture, and only those it shows are asked for. **Ask only for a view that has come to rest**, not while it is being dragged or zoomed: the tiles come from a public server.
- `found_routes` has the GPX files in the folder of the setting `routes.folder`, which is looked at every few seconds while one is chosen: `arrived` came since, to be offered one by one; `there_already` was there when the folder was chosen, to be shown once as a list, with `put_away` for the rest of it. Nothing is taken in without `import_found`; `ignore_found` settles a route for good. `problem_text` says why the folder cannot be looked at.
- `live_ride.ride.gears` has the virtual gear, null in a ride or a step without gears: its teeth and `text`, who shifts (`mode`: `synchro`, `manual`), and its place in the sequence of gears (`index` of `count`, both null for a combination chosen by hand that is not part of it). What can be done stands in its `offers`, for keys and buttons alike: `shift_up` and `shift_down`, always there, refused at the end of the gears; `larger_chainring` and `smaller_chainring` in `manual`; `choose_shifting`, one for each mode, the one of now with `is_chosen`. On a bicycle with one chainring only the first two are there: nothing else makes a difference. The four `can_shift_…` are old. The actions of a ride (`act`) behind them are `shift` {`by`}: up or down the sequence, in `manual` the sprockets; `shift_front` {`by`}: the chainring, in `manual` only; `set_shifting` {`mode`}. While there are gears, `held_text` is the slope of the road, not the one the trainer is told for the gear.
- `race_setup` has the race that is prepared, null unless one is chosen as the next ride (`choose {"ride": "race"}`). World and route are chosen as for any ride, by the same commands, and `preparation` has the devices, the power source and the `start_offer` as always. For now races are ridden on level roads only: on any other `start_offer` says so in `refused_text`, and the race can be prepared all the same. The offer "Race" among `preparation.ride_offers` opens the page.
  - All distances (`length_m`, `at_m`) are metres from the beginning of the course, every lap counted. The profile is that of `chosen_route.preview`, which is one lap, repeated `laps.value` times; on the flat road there is none, and a lap is 5 km. `figures` are those of the whole race, in the order they are shown. The time among them is an estimate: the race is ridden beforehand with a stand-in for the rider, on the side. Until that is done `duration` is null, and the figure has no `value` and the words "estimating…"; the state is then told again. Every change of the race drops it, and the same race has the same one.
  - `laps`, `bot_count` and of each rider `level` and `mass` are numbers to be stepped: `value`, `value_text`, `min`, `max`, `unit`. They are sent with `set_race_laps` {`laps`}, `set_race_bots` {`count`} and `edit_race_bot`. On a road that is no loop `laps` is 1 of 1; the laps wanted elsewhere are kept.
  - `roll_out` is the neutral stretch before the race: the field behind a lead car up to kilometre zero. `lengths` has what can be chosen (none, 250 m, 500 m, 1 km, 2 km; 500 m at first), each an offer ready to be sent, the one that is wanted with `is_chosen`; the command is `set_race_roll_out` {`metres`}, 0 for none, and any other number of metres fails with the kind `invalid`. It is kept with the race, and changes nothing about its riders (`is_customized` stays as it is). `length_m` and `length_text` are what it is on this road. `about_text` says what it means: the car's own time where the rider has an FTP, that the race counts from the flag, and, from the core's reading of the road, that it runs downhill (more than 4 % over 100 m somewhere in it: the gear on the trainer is not learned there) or climbs (more than 6 %); `is_told` says whether to write that out in a line (a roll-out is chosen and there is a road). `start_m` is where the race begins, counted as the marks are. **On a loop** the field starts so far before the line, and `start_m` is 0: laps, finish, marks and attacks are those of the race without it. **On a road that is ridden once** its first metres are the roll-out, a quarter of the road at most and none where that would be less than 50 m; the race is what remains. The `figures` are then those of the race (distance, climbing, steepest 100 m, and the climbs that begin past `start_m` or still gain what makes a climb from there), while `length_m` of the race and its profile go on being those of the whole road, so whoever draws the profile mutes it up to `start_m`; an attack within these metres is left out and says why. The time among the figures is that of the race, from the flag on.
  - `levels` and `tempers` make the riders and their attacks anew, for this road and every other one that is chosen. Once something about them was changed by hand (`is_customized`) none is chosen, they ask before (`confirm_text`), and another road or number of laps leaves the race as it is: an attack that has no place there has a `problem_text` and no `at_m`, is left out of the race, and is back where it fits.
  - The commands for riders: `add_race_bot`, `remove_race_bot` {`bot_id`}, `edit_race_bot` {`bot_id`, `change`} with one of `{"name": "Anna"}`, `{"style": "climber"}`, `{"level_percent": 98}` (of the rider's FTP), `{"mass_kg": 55}` (null: as the rider, which `mass_as_you` offers). The `id` of a rider and of an attack says nothing: it stays whatever is changed about them, and no other one ever gets it. A command with one that is gone fails with the kind `conflict` and changes nothing. No two riders have the same name. `styles` has the styles ready to be sent.
  - Those for attacks: `add_race_attack` {`bot_id`, `at_m`} (null: where the core thinks best), `move_race_attack` {`attack_id`, `at_m`}, `edit_race_attack` {`attack_id`, `change`} with `{"duration_s": 60}` or `{"strength_percent": 160}` (of his own FTP), `remove_race_attack` {`attack_id`}. The first two answer `{"placed_attack": mark}`, the mark as it is now: at the foot of a climb close by, never in the rows of the start or in the sprint, and beside the other attacks of the same rider if it would overlap one; where there is no room it is refused, and so is a change that would make it reach into the next. `attacks` are in the order of the road. `durations` and `strengths` have the usual ones ready to be sent. A rider can have five at most; the offer to add one says so then.
  - `attack_count` counts the attacks that take place on this road, not those left out.
  - If the file of the road cannot be read, `problem_text` says so, and `laps`, `length_m`, `start_text`, `end_text`, `attack_count` and `attack_count_text` are null; there are no figures, no marks and no attacks. Level, temper and the number of riders can be chosen; nothing can be changed by hand, and the offers for it say so in `refused_text`.
  - `marks` stand along the profile in the order of the road, `kind` `lap` (where a lap begins) or `attack`; those with `is_movable` can be dragged.
  - `shuffle_race`: the same riders, and other events. Without it the race is the same one again. What was prepared last is there the next time.
- **A race while it is ridden** is in three places. Riders have the same `id` in all of them: `me`, and `b1`, `b2`, … in the order of the race; `colour` counts the jerseys from 0, the rider's, and the colours are the client's own.
  - `live_ride.ride.race`, null in any other ride: his place (`rank`, `rank_text` "7th", `rider_count_text` "of 12") and the last `change` of it with its age, null while he has a place that he has not held for two seconds; the lap; `place_m`, what is left; the shelter as a share of the air drag saved (`shelter_percent`, a little below 0 level with another), in words, and as how full its bar is (`shelter_fill`, 0 to 1: full with what the best place behind one wheel saves); what he does about the wheel ahead (`stance`: `free`, `holding`, `passing`, `falling_back`) and that `wheel`, with its gap and the power that holds it: show them together. `wheel` is null while he passes, and whenever he is not behind a wheel, in its line and with a gap: beside somebody, or on his way to a wheel in another line. Its `hold_power_w` is what it takes to go with that wheel now: to keep his own speed in the air he has there, to gain and lose speed as the wheel does, and where he has become slower than it, what brings him up to its speed in 3 s; 0 behind a wheel that brakes. The last two are smoothed over 4 s, and what he lacks begins at nothing with every new wheel, so a wheel that has just begun to sprint takes more than it says for a second or two. It moves with the wheel, and somebody who sprints past can make it more than anybody has. It commands no trainer; besides the rider, only the estimate of his race's time reads it. `hold_power_w` and `hold_power_text` are null unless he is held on it (`holding`), under way and moving, and once he is home; they are null too where it takes more than the best sprinter with his FTP gives for 5 s (an estimate of what nobody of his level has), and `rides_away` is then true, with `rides_away_text` "Rides away": show that in the number's place; `live_ride.ride.target_mark` is that power on the zone bar, and null in a race without it. `groups` are those on the road, the foremost first: `gap_s` is from the rider, negative behind him; a group of one has its `rider_id`. `news` is what happened last with its age in seconds of riding: how long it stays on a screen is the client's. Once he is home, `result` is his line of the result.
  - **While the field rolls out** `live_ride.ride.race.roll_out` is there, and null from the flag on and in a race without one: `left_m` to kilometre zero; `title_text` ("Neutral start"); `left_number_text` and `left_word_text`, that distance as a figure to be shown large and the words after it ("320" and "m to the start", "1.2" and "km to the start", in steps of ten metres); `waits` with `waits_text` ("The field waits for you", else null) when he does not ride and everybody stands behind the car. `stage` is `racing` all the while. Nobody has a place or a gap yet: `standing_number_text` and `standing_word_text` count the riders, as on the grid, `change` is null, `groups` is empty, no rider of `race_field` has a gap, and `rank` and `rank_text`, which are always there, say only where he is among the others: do not show them. `lap_text` is "Neutral start", `left_m` is the race's own distance, and `left_mark` and `notice` are null. `place_m` and the `along_m` of the riders are **below 0 before the line of a loop**: that is the end of the lap before, so whoever draws takes them modulo the lap. `road.lap_distance_m` is below 0 too, with the words "before the start". When the flag drops, `notice` says "Racing" (below). Times of events and results, and `at` of the news, are those of the race: they count from the flag. The distance and the time of the ride, and its FIT file, have all of it.
  - **The lead car** of a roll-out is `live_ride.ride.race.car`: from the grid on, **and after the flag** until it is 500 m ahead of everybody (some 50 s, longer behind a sprinter), then null; null in a race without a roll-out. `ahead_m` is the clear road from the rider's front wheel to its rear; `rear_m` is where its rear is, counted as `place_m` (below 0 before the line of a loop, and beyond the end of a road that is ridden once if the race is very short); its front is `length_m` beyond that. `aside_m` is how far its middle is to the right of the middle of the road, 0 for now. `speed_mps` is to glide by from one state to the next, 0 while the clock stands; `is_leaving` is true from the flag on. The first riders are 0.7 m behind it, and the rider himself comes up to 0.25 m.
  - **The pace** is `live_ride.ride.race.pace`, null from the flag on and in a race without a roll-out: how the rider is to the lead car's. `value`, 0 to 1, is where he is; from `on_pace_from` to `on_pace_to` (0.3 and 0.7) is the middle band in which he is on the pace. In its middle he sits close behind somebody and nothing is done about him. Below that he drops off, and below the band the field goes slower for him: 0 is half as fast, or that it stands. Above the middle the brakes that are put on for him take a part of his power, and above the band they do so right behind the car: 1 is some 200 W, or as much as the pace takes, whichever is more. `state` is `field_waits`, `on_pace` or `held`, with `state_text` "The field waits for you" and "Held behind the car", null on the pace, before the first stroke and while the clock stands. Near an end of the band the state keeps the word that it had: do not work it out from `value`. It is no power that he ought to give, and there is none to be shown. It is to stand where the shelter's bar stands later. `shelter_percent`, `shelter_text` and `shelter_fill` hold all the while, the car's shelter in them, and that shelter is in the load.
  - **The finish.** `left_text` (and `left_number_text`, `left_word_text`) says what is left in "km to go" with one decimal above 1000 m; from 1000 m in hundreds of metres, rounded up ("1 km to go", then "900 m to go" from 900 m on); from 100 m in tens, and from 10 m in metres, rounded up too: it never says less than there is, and "0 m" only on the line. `left_mark` is what stands beside it: null, `last_kilometre` (in the last 1000 m of a race that has a flamme rouge: a red pennant) or `finish` (under 100 m: the chequers); null once he is home.
  - **Notices** are brief words across the race's card, one at a time: `live_ride.ride.race.notice` is null or has a `kind`, its `text` and its `age_s`, and is told for 10 s of riding; a later one takes its place. `flag`: "Racing", at the flag of a roll-out. `laps_to_go`: "2 laps to go" or "Last lap", as he crosses the line at the end of a lap that is not the last. `last_kilometre`: "Last kilometre", as it begins, in a race with a flamme rouge. None before the start, during the roll-out, or once he is home. A ride carried on after an interruption does not repeat those of what was passed before.
  - `ride_race` has the `riders`, the latest 50 `events`, and the `result` as it grows. It also has where the race's places are, along the course, every lap counted, as `length_m` is (the finish): `flamme_m`, one kilometre before the finish, null in a race shorter than 1200 m; and `zero_m`, kilometre zero where there is a roll-out (the `start_m` of the race: 0 on a loop), else null. The road graph marks them, and a world or the view from above puts the gantries of the finish and the flamme rouge there, taking them modulo the lap on a loop. It is told when one of them changes.
  - `race_field` has where everybody is, about five times a second: `along_m`, `aside_m` (to the right of the middle of the road; the wheels stay a quarter of a metre from the edge of a road of 3 m, and half a metre from that of one of 6 m), `speed_mps`, to glide by from one state to the next, and `gap_m` with `gap_text`, the clear road between a rider and the rider himself, ahead or behind ("46 m"; null for himself and for who is alongside). `road_width_m` is the width the race is ridden on. Subscribe to it only to draw them.
  - **`place_m` is where he is on the course and what profile, map and graph go by; `distance_m` is what he has ridden.** The riders line up along the road, so the two differ by up to 24 m, and by a roll-out before the line. `live_ride.ride.road` and `graph` go by the place.
  - The finish does not end the ride: `stage` goes from `racing` to `finished` when he is home and to `over` when everybody is, and he rides on until he ends it. Before the finish the offer `save` is "End the race"; what to ask is in `ride_setup.ride.end_question`, as in every ride.
  - Nobody moves while the clock stands, and all speeds are 0. `live_ride.ride.pause` says why it stands, `standstill` in words how it goes on: besides `asked`, `not_pedalling` and `trainer_lost` there are `power_lost` (in a race: nothing tells his power, and the others would ride away) and `slept` (the computer did; it stays the cause until he rides again, and `standstill` names what has not come back). In a race resting legs never stop the clock. From the finish until everybody is home nothing stops it by itself but the computer's sleep, so that the results of the others come in; once `stage` is `over` it is a ride like any other, with its auto-pause and its words.
  - Afterwards `ride_review.ride` has `page` `race`, and `race` with what came of it, the riders, events and the result: everybody, with `unfinished_text` in the place of a time. A ride that was interrupted and not carried on knows only who was home, and himself. The card in the calendar has "Race, 7th of 12" as its `title`, or as its `description` if he has given the ride a name.
- `gearing` has the gears of the bicycle, to be shown and changed whether a ride is on or not. `chainrings` and `cassette` have the same shape: `teeth` (smallest first), `text`, `presets` (groups with a `name`, "2×" or "11-speed", and their `offers`, ready to be sent; the one the bicycle has with `is_chosen`), `own` (the offer `set_teeth` to give any other teeth, which are to be asked for; chosen if no preset is), and the limits as numbers for an editor (`teeth_min`, `teeth_max`, `count_max`) and in words (`limits_text`). `gears` are those that synchro goes through, the easiest first, each with `front`, `rear`, `text`, `ratio`, `ratio_text`, `development_m` and `development_text` (metres for a turn of the cranks); `gears_text` sums them up and says where the chainring changes. The commands are `set_chainrings` {`teeth`} and `set_cassette` {`teeth`}: whole numbers in any order. What cannot be fails with the kind `invalid` and a sentence for the rider, and changes nothing. A ride takes the gears when it starts and keeps them; `applies_text` says so.
- `strava_post` has a ride made ready for Strava, null until `prepare_strava_post` {`ride_id`} and after `close_strava_post`: the file, written to the rider's folder for downloads, the title and the description to paste, the road as he rode it (`preview`, the object routes have everywhere; its map is empty if the file has no positions), the page to upload it on, and what to know before. Nothing is sent: he uploads it himself, and `note_publication` {`ride_id`, `is_published`} notes what he says of it. `ride_review.ride.publication_question` is there right after a ride, until he has answered or looked at something else.
- A client that attaches during a ride draws it from the first message (`ride`, `ride_setup`, `ride_road`, `ride_curve`, `live_ride`); the chart of the last ten minutes is the answer to `ride_trace`.

## Commands

- Commands of one client are begun in the order they are sent. Answers come as they are ready, perhaps in another order: match them by `id`.
- Each command has exactly one `answer` or `failure`, unless the connection ends first; then it is not known whether it was carried out. A command goes on when its client is gone.
- **Whoever has the answer has seen the effect:** changed states that the client asked for are sent before the answer.
- **`done` means that something was done, or that it was so already.** An action in the ride (`act`) that changes nothing fails with the kind `not_now` and a sentence for the rider: a step skipped in its first second, no other power meter, no ride.
- A command that cannot be read fails with the kind `invalid`, and nothing else is harmed.
- 64 commands of a client may be without an answer; the host does not read the next line before one of them is answered and taken.
- While the host ends, commands fail with the kind `closed`.

Client libraries make up one more failure for commands cut off by the end of the connection; `core_client.gd` gives it the kind `disconnected`. The host never sends that.

## Services

Beside the app the host runs services, which define their own messages. The host passes them on and does not read them. `welcome.services` has those that run; it names every service of the host, running or not. The log of the host repeats nothing that a client sent: what is wrong with a message is told to the client alone.

| Service | `tell` | `event` |
|---|---|---|
| `chat`, the coach | `ChatCommand` in `crates/coach-chat/src/service.rs` | `ChatEvent`, same file |

### A service that fails

One that does not start, or stops working, is in the area `system` (`unavailable`) with a sentence for the rider. The host starts it again by itself after 1, 5 and 30 seconds, then waits to be asked:

```json
{"restart":{"service":"chat"}}
```

There is no answer: when it runs again its entry in `unavailable` is gone. A request while it runs does nothing; a request for a service the host does not have gives `not_understood`. One that has run for a minute gets its three tries again.

What is said to a service that does not run is answered, never dropped. The chat answers with the event `failed`, kind `not_running`, remedy `restart`, and the same sentence; it sends that too at the moment it fails, followed by `turn_ended` if an answer was waited for. A chat that is started again opens the conversation that was shown (event `opened`). Rides are not touched by any of this.

That Claude Code is not installed or not signed in is no failure of the service: the chat runs, says so in the event `connection`, and `check_status` finds it usable once that is put right. The area `system` has the sentence in `coach_state_text`. The chat's events `status`, `failed`, `tool_started` and `tool_finished` are older shapes of `connection`, `trouble` and `tool`, and go with protocol 2.

### Signing in

`{"tell":{"service":"chat","message":"sign_in"}}` runs `claude auth login`. The events: `sign_in_page {url}` (to be opened for the rider), then `sign_in_ended {cancelled}` and, unless cancelled, `status`. `{"sign_in_code":{"code":"…"}}` hands in the code if the page shows one; `"cancel_sign_in"` gives it up. It ends by itself after ten minutes. Not tried with the real program.

Events are sent in order, to those who asked for them in `subscribe`. States that changed before an event are sent before it. The last 4096 are kept for a client that is slow; after `missed` ask the service how things stand (for the chat: `{"open":{"conversation":"…"}}`).

## Who is still there

Each side sends something at least every 3 s, `"alive"` if there is nothing else.

- A client takes a host for gone that says nothing for 15 s. One that ends or is killed closes the socket, which is noticed at once.
- The host takes a client for gone that says nothing, or takes nothing of what it is sent, for 60 s. It is that patient because an interface that loads a world may not get to its socket for half a minute.

**A slow client** gets fewer states, never old ones: the host remembers which revisions the client was sent and makes the next message from the states of that moment. It slows down neither the host nor another client.

## When a host ends

- Thirty seconds after the last client has gone, if no ride is on and no service is busy. A service at work, such as the coach in the middle of an answer, keeps it for ten minutes at most.
- On SIGTERM, SIGINT or SIGHUP, or after a defect. A ride is then ended, saved, and the trainer released. The clients see that in the area `ride`, then hear `bye`.
- Never because of a client, and never while somebody pedals.

A ride that is left standing (paused, finished and not saved, or never begun) for three hours is ended and saved and the trainer released, with a client or without; the time the computer sleeps counts. A sentence about it is among the `notices`, also of the hosts after this one, until it is dismissed.

## Versions

One number, `protocol`, for messages and payloads together.

- It stays when something is added: a field, a kind, an area, a command, an answer, a failure. Clients pass over what they do not know.
- It goes up when something is renamed, removed or means something else.
- Host and client have to have the same one. A client with another is refused in words and does not count as a client, so an old host goes half a minute after the old interface was closed, and the next interface starts a new one. During a ride it stays until the ride is over.
- In every version to come these stay as they are, so that the refusal is always understood: lines of JSON; `hello.protocol`; `refused.message`; `protocol`, `socket` and `secret` in the address file.

## When a host has died

A client that was cut off without `bye` and finds the process gone (`pid` in the address file) knows that nothing is recorded any more and that the trainer may hold its last load. It should run `coach-host start` at once, and again after a pause if the next one dies too: after 5 s as a rule, and not again by itself after three within a minute, but on a press of a button. The next host frees the trainer as soon as it is connected and offers the ride in `launch.unfinished`; whether it goes on is the rider's to say (`carry_on`).

## By hand

```text
coach host status
coach host state ride live_ride --watch
coach host send start_ride
coach host send '{"choose":{"ride":"free"}}'
```

or, byte by byte, `socat - UNIX-CONNECT:$XDG_RUNTIME_DIR/coach/<key>.sock`.
