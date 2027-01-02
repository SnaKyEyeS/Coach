# Architecture

The code as it is on 2026-12-31. Where this page and the code differ, the code is right:
mend the page. Each crate's `lib.rs` says more.

## Two processes

```text
  Godot interface (godot/) · command line · tests
        │ commands                     ▲ states, events
        ▼                              │       one JSON value a line, over a Unix socket
  coach-host ──────────────────────────────────────────────────────────────
  │  App (coach-app-core): devices, ride, recording, store, sync          │
  │  Services beside it: the MCP server and the chat (an agent)           │
  ─────────────────────────────────────────────────────────────────────────
        │ Bluetooth (or simulated)     │ files                  │ HTTPS
   trainer, meters, strap        SQLite, ride directories   intervals.icu, Strava, map tiles
```

The host owns everything. The interface draws what it is told and sends commands. A ride
survives a crash of the interface. One host serves one data directory; it goes 30 s after
its last client unless a ride is on.

## Principles

1. **`coach-core` does no I/O** and reads no clock: bytes or events in, values or commands
   out, time as an argument. So everything in it is tested without a device.
2. **Capabilities, not brands.**
3. **Every outside dependency is behind our own interface.**
4. **The ride never depends on the network or the interface.** It is journalled as it
   happens.
5. **What runs on the bike runs in a test**, on simulated or replayed devices.

## Crates

| Crate | What | Uses (of ours) |
|---|---|---|
| `coach-core` | Codecs, workouts, the engine, power matching, virtual gears, physics, the rise bound, metrics, courses and climbs, the domain model, the race simulator | nothing |
| `coach-devices` | Transports (Bluetooth, simulated, replay), profile drivers, trainer control, the device hub | core |
| `coach-record` | The ride journal, its summary, FIT files | core |
| `coach-session` | One ride: a pure `RideMachine` and the task around it | core, devices, record |
| `coach-store` | SQLite, ride directories, the rides' index, backups | core, record |
| `coach-sync` | File formats, route importers, platform traits, intervals.icu, Strava, the upload queue, map tiles | core, record, store |
| `coach-app-core` | The application: commands in, states out | all of the above |
| `coach-mcp` | The MCP server: the coach's tools | app-core, core, store |
| `coach-chat` | The chat: a client for agents of the Agent Client Protocol (Claude's is the one the app has), an installer of them and the coach on a model's API with a key, not used yet | app-core, core, mcp |
| `coach-host` | The process: socket, lock, services | app-core, core, devices, record, mcp, chat |
| `coach-cli` | Development harness (`coach`) | app-core, core, devices, record, session, host |

**No trace-level logging exists in a build of this workspace.** At that level the HTTP
client writes every byte it sends to the log, the rider's API key and the sign-ins of the
services among them; the workspace takes the level out at compile time (the feature
`max_level_debug` of `log`, in `Cargo.toml`). A developer who needs a dependency's traces
removes the feature for that build, and must not use a real key or account with it.

## Commands and states

`coach-app-core` is the boundary. Whatever a rider can do is a `Command`
(`command.rs`); whatever a screen shows is a **state** of an **area** (`wire.rs`, the
`areas!` list). Each area has a revision that counts its changes.

Areas: `calendar`, `coach_notes`, `devices`, `readings`, `fitness`, `launch`, `library`,
`notices`, `home`, `plan`, `open_plan`, `plan_grid`,
`preparation`, `race_setup`, `proposals`, `review`,
`ride`, `ride_setup`, `ride_stage`, `ride_review`, `chosen_route`, `route_picker`,
`found_routes`, `route_map`, `ride_road`, `ride_curve`, `live_ride`, `ride_race`,
`race_field`, `strava_post`, `strava`, `rider`, `gearing`, `settings`, `sync`, `system`, `worlds`,
`workout_editor`, `link_question`.

- What the rider can do stands in a state as an **offer**: a label, a ready command, why
  not, what to ask first. A client does not work it out.
- Commands are carried out **one after the other** by one queue (`work` in `app.rs`), on a
  thread that may wait. The states of the data and of the devices are published from there
  only: whoever looks later publishes later.
- Every other task shares **two threads**, not the ride's (below). None of them reads the store
  or a file on such a thread, or takes a lock that is held over one: it queues a job or uses
  a thread that may wait. A debug build fails where a task calls the store itself
  (`coach-store/src/waiting.rs`).
- The wire's rules (names, units, times) are at the top of `wire.rs`; the protocol is in
  `protocol.md`.
- Golden examples of every state, command, answer and failure are in
  `crates/coach-app-core/tests/golden/`. A test also writes the typed GDScript layer,
  `godot/ui/data/core/core_types.gd`.

## The interface (`godot/`)

Godot 4.7, GDScript. `godot/README.md` has its layout and rules.

| Where | What |
|---|---|
| `godot/core/core_client.gd` | The connection to the host |
| `godot/ui/data/` | The `Core` autoload, the `Screen` base, formatting, the chat |
| `godot/ui/shell.gd` | Navigation; `SCREENS` lists the screens |
| `godot/ui/screens/` | `home` (the page the app opens on), `calendar`, `start` (before a ride, races), `getting_ready` (the wait for a world), `ride`, `recover`, `workouts`, `workout_editor` (a dialog, not a page), `plans` (the list), `plan` (one plan), `plan_grid` (a plan edited by hand), `ftp`, `rider`, `devices`, `settings` (its General and Coach pages); `rider`, `devices` and `settings` are under one entry of the top bar, "Settings", switched by the page's title |
| `godot/ui/components/` | Reusable controls and pop-ups (pickers, maps, profiles); `page_column.gd`, the column every page stands in |
| `godot/ui/dev/` | Fixtures, recordings, capture, the stand-in `claude` |
| `godot/ui/tests/` | Headless tests; `tests/real/` against the real host |

## The worlds

In `godot/world/`, part of the interface's project. `godot/world/harness/` is a second
project around the same files, by links, to run them alone: the worlds' tools must not get
what the app gets at its start (`godot/world/README.md`). A world is
`worlds/<id>/`: `world.json` (name, length, climb, landmarks, real place, map), `route.json`
(the road and its altitudes), `world.gd` (the scenery, with further scripts beside it where a
world needs them), and pictures.
`core/` is shared by all. The core reads `world.json` and `route.json`
(`coach-app-core/src/worlds.rs`) and builds the road as the renderer does: what is felt is
what is seen. Nine worlds. See `godot/world/README.md` for the budgets and checks.

## Workouts made by hand

The editor's working copy is in the core (`coach-app-core/src/workout_editor/`), not in the
interface and not in the store: `open_workout_editor` makes it (new, of a workout of the
library, or a copy of one), the interface shows it in a dialog over the page it was asked from,
`change_workout_draft` carries what the hand did, and nothing of
the library changes until `save_workout_draft`. The tree with its numbered nodes, the
presets behind "Add" and the snapping are in `coach-core/src/workout/draft.rs`; what is
wrong is the format's own check, told node by node. A session holds its own
copy of its workout. Saving a workout that sessions to come ride writes nothing at first:
the editor's state carries a question (`workout_editor/used.rs` says which sessions count),
and the answer is a copy, or `save_workout_draft_in_sessions`, which renews their copies.
What was ridden or is past is never written.

## Differences with intervals.icu

What is not the same there is a row of the `sync` state (`coach-app-core/src/sync/differences.rs`):
its two values, what choosing each comes to and the command that chooses it. The rider chooses
and then settles (`sync/settle.rs`): the choices are held by the core in memory, under the `mark`
of the question they were made of, and write nothing; the state's `foot` words what they come to
and carries one command with the answers as shown. Each answer counts for its mark alone and is
done or refused on its own. What is taken over is applied at once, as a proposal already
accepted, so that it can be undone. The interface lists the rows in one dialog
(`components/differences_dialog.gd`), opened from the bottom bar, the settings and a card of the
Calendar, and forgets the choices when it is closed. A ride that was left as it is is
kept in the store with its mark and asked about again once the mark is another.

Of a planned session the queue (`coach-sync/src/queue/`) keeps what both sides had when they
last agreed, and compares each side with its own. What can be taken over is the day, the name,
the kind of entry and, of an entry without steps, the length; the text is only ever replaced or
left.

The rider's figures there are not among them: the app is the source of truth for the profile.
`App::pull_profile` reads them once, at his press on Settings > Rider, and makes a proposal of
those that differ. No comparison, start or timer reads them.

## Starter workouts

`examples/workouts/`: files in the workout format, targets in per cent of FTP. The library
is given them once in the life of the data (`coach-app-core/src/starters.rs`), each unless
a workout there has its name already; the store marks that it happened, in the database
beside the library. Who starts the app names
the folder (`$COACH_STARTERS_DIR`, as `./coach` does), else the one that is installed with
it is taken (`coach-host/src/place.rs`). Without the folder the log says so and nothing is
marked.

## The coach

- `coach-mcp`: tools over the application (`src/tools/`). Reading is free. Changes are
  **proposals** that the rider accepts or declines, unless a setting gives the coach that
  freedom. Deleting, the profile and settings always ask. Streamable HTTP on 127.0.0.1
  with a secret per run. The tools are reached through one `Toolbox`, by the server and
  by the loop of the API's way alike.
  Plans are read with `list_plans` and `get_plan`, made or replaced with `propose_plan`, and
  followed, stopped, duplicated, removed or changed session by session with `propose`. Following,
  stopping, removing and replacing are always asked, whatever the setting.
- `coach-chat`: the coach is an agent that runs as a long-lived child process with only the
  app's tools. The app installs its own copy and keeps its sign-in in its own data folder; it
  never drives a Claude Code of the rider's. An agent found on the computer is used only
  while the app has no copy of its own: one of its own that does not run is said to be
  broken, and offered to be installed again. Conversations and the coaching log are in the
  store.
- Whatever answers is behind `ChatBackend` (`coach-chat/src/backend.rs`). `AcpBackend`
  (`coach-chat/src/acp/`) is a client of the Agent Client Protocol for an agent of any vendor.
  What is a vendor's own is a value, its `Profile`; the rest knows the protocol only. One task
  has the agent and the conversation; all that the agent says goes through one short queue in
  its own order; an open request, the rider's cancel, the clock and the agent's death are
  waited for together. The rules are at the top of `acp/mod.rs`, each with its test in
  `tests/acp.rs`, where the agent is a script (`tests/fake/acp-agent`).
  The agent is given the app's MCP server and an empty directory, is offered no files and no
  terminal, and gets leave for the app's tools only, one call at a time. What it can do with
  tools of its own is not checked.
- The second way to a model, equal to the agents: `ApiBackend` (`coach-chat/src/api/`), a
  model's API with the rider's key, which nothing in the app uses yet. There is no child and
  no server: the one tool loop is the app's own and calls `coach_mcp::Toolbox`, which the
  MCP server uses too, so what is taken out of what the coach writes, the record of his
  calls and the wait for the rider's answer are one path. What one API says differently from
  another is behind the `Dialect` trait (`api/dialect.rs`); Anthropic's Messages API is the
  only one so far. A conversation is the API's own messages, only ever added to and held in
  memory: after a restart the coach is told of it in short. Whenever a turn ends, every call
  in the history has its result. A request is tried again only where the service says it is
  busy or failed, never for a key or a bill; a change of which nothing is known is not made
  again. The key is a value that cannot be printed, tied to one address; redirects are not
  followed. The rules each have a test in `tests/api.rs`, against a stand-in of the API;
  `tests/parity.rs` holds it to the agent's rows. Nothing of it has been tried against the
  real service.
- Claude's agent (`AcpConfig::claude`) is held to what the app promises of its coach in
  `tests/parity.rs`, against a stand-in. Its entry in `providers/agents.json` says what is
  Claude's own: the
  session's `_meta` with Claude Code's options (no tools of its own, no settings files, only
  the app's MCP server), the environment, the field that names a tool, the sign-in through
  `--cli` and the start check. The check (`claude_check.rs`) is made on the start message the agent passes on, and over the protocol it also
  asks for the mode the app chose. In a child's first turn words or a call before it, or an end
  without it, stop the turn; after that each further start message is checked again. A session
  that says it has left the mode is stopped too. Only a message of the session that is talked
  in counts. Model and effort are set in the session's options, the allowance is asked after
  each turn. With no model chosen, none is asked for; one that is chosen and not offered
  leaves the agent's default, and the rider is told.
  What holds the agent to the app's tools is that it has no others: `tools: []`, no settings
  files and only the app's MCP server at `session/new`, and the start check, which stops a
  turn whose start message lists anything else. The account chooses the mode a session starts
  in, which can be one where Claude decides by itself what to allow ("auto"); the app puts it
  in `default`, which asks, before anything is said, and talks in no session that cannot be.
  A path with `@` in what is sent would put that file into the conversation without any tool:
  the app sets `CLAUDE_CODE_DISABLE_ATTACHMENTS`, by which it stays text. Unverified: that a
  later version of Claude Code keeps it. It is also told to take what it is sent as written (`verbatimPrompts`).
  The adapter runs some commands itself (`/remote-control`, `/plugin`) when a message begins
  with one: what the app sends never does, and its list of commands is not used.
  The agent's sign-in opens the browser itself, with the rider's environment; its address is
  not passed on, as that one gives a code to paste, and the app asks for none. Unverified: what it prints where no
  browser opens. No variable of the rider's that begins with `CLAUDE` or `ANTHROPIC` goes to
  it, and "Sign out" on the card runs the agent's `auth logout` with the same. The agent has
  its settings
  and sign-in in `agents/<id>/settings` of the coach's folder and runs in `agents/<id>/work`
  (`AgentFolders`), apart from any Claude Code of the rider's. A conversation whose session
  the agent does not have, from before it was the coach or dropped by age, is told to the new session
  from the store: the last messages up to a bound, as part of the context block. A message
  stopped before it was handed over is not taken for told and goes with the next one. Deleting
  a conversation asks the agent to delete its session. The agent's idle compaction is off. The shapes its stand-in speaks are in
  `tests/golden/acp/`, each marked seen or guessed; `tests/real_acp.rs` is the trial with the
  real adapter, never run by the gate.
- The providers (`coach-chat/src/providers/`) are what the rider can choose from. A
  `Provider` says where its program is, whether the app can install it and what answers
  (`reach.rs`); the `Desk` holds what is known of each and owns the installation, and outlives
  the chat (`desk.rs`); a card is made from that by a function of it alone (`card.rs`).
  The chat's loop waits for no program: looking for one and asking how it stands run in tasks
  of their own, which end with the chat.
  `start_with` takes a desk where `start` takes one backend, and switches between turns once
  the chosen provider is ready (`service/offered.rs`). The host gives it Claude's agent only.
- `Installer` (`coach-chat/src/install/`) alone says which program is an agent's, and of
  which kind: the app's copy in `<data>/coach/agents/<id>/<version>/` where there is one, which
  is said to be broken where it does not run; only where there is none, one found where
  programs are, for a system that cannot run the downloaded one. The card of a found one says so and, unless it is ready, offers the
  installation of the app's own beside its other cure. It also
  installs the release that `coach-chat/src/providers/agents.json` names: https only, held to
  the release's SHA-256, unpacked beside its place with nothing let out of the folder, asked
  both its programs their version, synced to the disk, and only then renamed into place. The
  app's copy is asked again whenever it is looked for; one that does not run is offered to be
  installed anew. One writer at a time, by a lock of the
  system's. Its tests run against a server and archives of their own.
- The coach's drawer (`ui/components/coach_panel.gd`, placed by `coach_side.gd`) is the
  shell's: one of it, over the right edge of whichever page is shown, between the two bars,
  opened by "Coach" in the top bar, C, or a page's "Ask" button, and not shown during a ride.
  With no coach installed those buttons lead to Settings > Coach instead (`Shell.ask_coach`),
  and the drawer, which says what keeps the coach away, links there.
  It never changes the page's layout and is not modal. Closing it stops nothing; the button
  says whether an answer is being made or something waits unread (`coach_chat.gd`).
  Tab and the arrows do not go to what lies more than half under it. While something is
  carried over the page it is out of the way, and comes back when that is put down.
  Its left edge (`edge_grip.gd`) drags it wider; the core keeps the width
  (`interface.coach_width`, 0 until one is chosen), and the settings screen has no row for it.
- What is written to the coach in a sentence is written in a `GrowingField`: Enter sends,
  Shift+Enter makes a new line.
- Its head names three pages, switched as the pages under a title are (`title_switch.gd`):
  the conversation, the earlier ones (`coach_earlier.gd`: the chat's `list`, with the
  headings and days the core gives; a row's bin deletes after asking) and the coach's notes
  (`coach_notes.gd`: the `coach_notes` area, changed or deleted by the rider). The page shown
  stays while the drawer is closed; C and the "Ask" buttons show the conversation. What
  comes while another page is up stays marked unread.
- A proposal's card in the drawer gives the coach's reason before the changes, and can be
  answered in words: that declines it with them as its note, which the coach is told (by
  the tool that waits for the answer, else with the rider's next message). The card then
  is one line, the core's `closed_text`.
- Opening another conversation does not stop an answer under way: it goes on in its own,
  and the interface keeps track of where (`coach_chat.gd`).
- The chat says, with a conversation it shows, whether it is answering in it
  (`ChatEvent::Opened`'s `answering`); an interface that reads it again goes by that. An
  answer whose core process ended is said to be lost.
- Each message says which page it was sent from (`ChatCommand::Send`'s `at`: a page name,
  and the id of a ride). The core says what that page shows (`coach-app-core/src/open_page.rs`)
  and the chat tells the child one line of it, with every message: "The rider is looking
  at: the Calendar, December 2026." Nothing of the data is copied there; the tools read it.
- What he knows of the rider is one account (`coach-chat/src/digest.rs`) in the same block
  as the page: today's date goes with every message, the account only when it differs from
  the one the conversation last had (kept with the conversation, so a resumed one gets it
  too). The block is data, never instructions, but for one: the app's own request to look at
  a ride, which begins "The app asks you".
- While he works the chat says what he does (`ChatEvent::Working`), and keeps with each
  answer what he looked at (`Message::looked`). The words are the core's.
- With the pane open the interface says which page it is over (`ChatCommand::Looking`):
  the core answers with what may be asked there (`ChatEvent::Suggestions`), and has the
  agent started, if he can be talked to. Nothing is written to the child
  before the rider sends.
- **A look at a ride.** When the app saves a ride of five minutes or more that it recorded,
  and the setting `coach.looks_at_rides` is on, the chat runs a turn of its own for it, in
  a conversation of its own, and the answer's first paragraph is kept with the ride
  (`coach-app-core/src/look.rs` says which rides, `coach-chat/src/service.rs` runs it). Nobody
  is there, so the coach only proposes, and a proposal made in a look does not wait for an
  answer. One turn runs at a time: the rider's message comes first and the look waits, one
  ride at most, the latest. A ride under way, the setting, and a deleted ride or conversation
  stop it; nothing of it runs during a ride. Where it stands is kept with the ride. A failure
  is said on the ride's page and nowhere else. A look cut short by the app's end is made at
  the next start, for the latest ride only and within a day. A look that found no coach
  installed or signed in is not spent: it is made once there is one, then or at a later start
  within that day, and the ride's page leads to Settings > Coach.
- The drawer draws what the chat tells of the conversation it shows: one working line that
  changes in place, the line of what was looked at over an answer, the suggestions as chips
  above the field. Work in another conversation is said by the top bar's button alone. A
  look under way holds nothing up: the rider can go elsewhere and send.
- Beside a saved ride (the page after it, and its pop-up later) the card "Your coach" draws
  the ride's `coach_look` (`ui/components/coach_look_card.gd`). Where it offers to ask, it
  is the one way to; its commands are the chat's, and asking opens the drawer.
- In the host they are one service (`coach-host/src/coach.rs`). A service speaks to
  clients by **events**; one that dies is started again.

## Devices

```text
transport/      Bluetooth (btleplug) · simulated · replay
profile.rs      one ProfileDriver per characteristic: payload -> readings, buttons
control/        TrainerControl: FTMS; one command at a time; the last wish is put back
device.rs       one connected device and its reconnection
hub/            all devices, for as long as the app runs; the trainer is lent to one ride
vendors.rs      the one list of vendor adapters (today: zwift/, the shifter pods)
```

`zwift/trainer.rs` holds the messages of a trainer that does the gears itself. No ride uses
them: only the development command `coach gears-probe` (`load-safety.md`).

The control of a trainer is a **lease** with one holder. However the holder ends, the
trainer is released. A crash is covered at the next start.

The simulated devices (`transport/sim/`) ride on the same model of trainer and rider as the
tests of the gears, with a freewheel.

## The ride

`coach-session`. Every rule is in the pure `RideMachine` (`machine/`): inputs with their
time go in, effects come out. The `Session` around it only waits, passes on and writes; a
second task, the rig (`rig.rs`), talks to the trainer so that the ride never waits for it.

A `RideMode` is a **resistance source** (workout, slope, course, level, none) and a
**position source** (none, road, course, race), chosen independently. Speed and distance always
come from our physics and the reference power, never from the trainer's wheel.
`load-safety.md` says how the load is kept safe.

**Where it runs.** On a thread of its own (`RideThread`, "coach-ride"), with the devices and
nothing else: a call that blocks elsewhere in the app cannot hold it.

| Threads | What |
|---|---|
| `coach-ride`, one | The hub, its devices and their links (Bluetooth's too), the ride's loop, the rig, the release |
| `coach-host`, one | The clients' connections, signals, the host's own life |
| `coach-work`, two | The app's other tasks: what shows the ride and brings it home, synchronising, the services |
| of the runtimes, that may wait | The queue of commands; what a ride does with its files |
| `journal` | Writes the journal |

- An order goes from the ride's loop to the rig, to the trainer's control, to the link; a reading
  comes from the link through its driver and the hub to the loop: every step on `coach-ride`.
  Commands come in through a channel from whatever thread gives them, states go out through
  one that nobody is waited for at.
- **The rule: nothing that may wait runs on `coach-ride`**: no store, no file, no lock that
  somebody holds over one. The hub runs where it was made and the session where its hub is,
  whoever calls them; what is new there keeps to that by itself.
  The connection to the system's Bluetooth service (D-Bus) is made by a call that waits, also in
  a ride after the adapter has failed: it is made on a thread that may wait and then lives here
  (`transport/ble.rs`). It must not be made under a lock that this thread needs too, which is the
  library's part (`bluez-async` from 0.9.2 on; `tests/ride_thread_bus.rs`).
- Should something hold `coach-ride` for good, the program still ends: it waits for that thread
  for some seconds and says so in the log. The trainer keeps its load then, is written down as
  owed, and is released at the next start. What an order can be after a stall of that thread is in
  `load-safety.md`, "Open".
- The app is told where by `Options.rides`, the host by `HostOptions.work`. Tests that move the clock
  by hand name neither: one runtime has one clock, and everything runs in it.
- What shows the ride runs among the app's tasks: while both of their threads are blocked, the
  screen stands still and the ride does not.

## Recording and the store

- The **journal** (`coach-record`), one JSON line per entry, is the master record of a
  ride. The summary and the FIT file are made from it, also after a crash. So is what a new
  ride in virtual gears begins with of its trainer's flywheel: each journal has what its ride
  has shown (`coach-record/src/flywheel.rs`), and nothing of it is stored anywhere else.
- The **store** (`coach-store`): `coach.db` (SQLite) for everything but the rides, `rides/`
  for the journals, `backups/`. The database's index of rides can be made again from the
  journals. The data directory is `$COACH_DATA_DIR`, else `$XDG_DATA_HOME/coach` (macOS:
  `~/Library/Application Support/Coach`). Simulated rides go beside real ones, never among
  them.

## Strava

Upload only, with the two codes of a Strava API application that the rider types in
(`coach-sync/src/strava/`, `coach-app-core/src/strava/`). Without a link the ride is made
ready for an upload by hand (`strava_post.rs`), which also composes what the link sends.

- **Sign-in**: the authorisation-code flow, scope `activity:write`, with a listener on the
  loopback address for as long as it takes.
- **Sending**: the same queue as for intervals.icu, under its own name. A file that Strava is
  still at work on keeps its upload's number (`SyncState.upload`) and is asked about, never
  sent again.
- **Secrets**: `strava.json` in the data directory, readable by the user alone, replaced whole
  (`private_file.rs`, as intervals.icu's key). Not encrypted, and not in a keyring.
- **Nothing of its answers reaches the coach**, neither through the MCP server nor the chat.
- **No test can reach Strava**: the test builds have the feature `no-real-strava`, which
  refuses every address but a stand-in's. `tests/real_strava.rs` of `coach-app-core` is the
  one run by hand: the sign-in, an upload and a renewal were seen on the real service on
  2026-12-29. Who sees a ride is not said with an upload: the service ignores it.
- The addresses are in one place (`Servers`). Strava moves its interface to another host in
  2027, and its two pages about that do not agree on which.

## Where would I add ...

### a new kind of device

1. Its codec in `coach-core/src/codec/`, with tests on bytes.
2. A `Capability` and reading in `coach-core/src/sample.rs`, if it measures something new.
3. A `ProfileDriver` in `coach-devices/src/profile.rs`; for a vendor protocol a module of
   its own, listed in `vendors.rs`.
4. A simulated peripheral in `transport/sim/`.
5. A trainer that is not FTMS: implement `TrainerControl` (`control/mod.rs`). The load
   rule applies.

### a new platform to sync with

1. Implement what it offers of the traits in `coach-sync/src/platform.rs`: `SyncTarget`,
   `SessionSource`, `ActivitySource`, `RiderSource`, `AnnotationTarget` (to be told what
   the rider says of a ride that is there). `intervals_icu/` is the example.
2. Wire it in `coach-app-core/src/sync/` (intervals.icu) or beside it, as
   `coach-app-core/src/strava/` is.
3. Test against a mock server. No test writes to a real account.

Where data goes is a product decision: ask first.

### a new screen

`godot/README.md`, "Adding a screen". If the core lacks something the screen needs, add it
to the core: a field or area, a command, then regenerate (`contributing.md`).

### a new setting

`coach-core/src/model/settings.rs`. The Settings screen is made from the schema.

### a new tool for the coach

A function in `coach-mcp/src/tools/` and its entry in the list there.

### a new world

A directory in `godot/world/worlds/`; then `tools/make_world_json.gd`,
`tools/make_maps.gd` and the checks of its README. The core has a test that lists each
world's climbs (`coach-app-core/tests/climbs_of_the_worlds.txt`). Assets: free or made
here, recorded in `ASSETS.md`.

### something in the race

The simulator is pure code in `coach-core/src/race/`. Rules of a race are tests; the
harness `cargo run -p coach-core --example races` rides many of them.

| Module | What |
|---|---|
| `plan` | A race as it is written down (data) |
| `presets` | Races made from two words: strength and liveliness |
| `laps` | The course over its laps, and where an attack may start |
| `lane` | How much of the road's width can be ridden on |
| `room` | So that one rider's attacks do not overlap |
| `resolve` | A written race in plain numbers, for this rider on this course |
| `estimate` | About how long it takes the rider (an estimate, and shown as one) |
| `roll_out` | The neutral metres before it, behind a lead car |
| `lead_car` | That car as a body: how it drives off at the flag |
| `pace` | How the person is to its pace: the field waits, or he is held |
| `race` | The race while it is ridden; `race/race/view.rs` is what can be seen of it |
| `events` | What happens: attack, caught, dropped, ... |
| `result` | The order, during and after |
| `bot` | A bot: from what it sees to power and line (`mind`, `judgement`, `company`) |
| `burst` | Whether the person attacks |
| `drive` | From where a rider wants to be to pedals and brakes |
| `hold` | Holding a wheel for the person, who has no brakes and cannot steer |
| `moves` | Bicycles do not go through one another (the bots) |
| `sight` | What a rider sees: wheels, free lines |
| `shelter` | The drag that the others save a rider |
| `reserve`, `legs` | How long a rider can go hard (critical power, W') |
| `style` | The five kinds of bot, one table of numbers |
| `groups`, `gaps` | Who rides together, and how far apart |
| `road` | The road of a race, also across |
| `chance`, `curve` | Repeatable chance; curves through points |

Around it: `coach-session/src/machine/road/racing.rs` puts the race in the ride (one
bicycle: the race's); `coach-app-core/src/race_setup/` is the page before, `ride/race/finish.rs` says what is told of
the finish (the places of the banners, the notices, the mark beside the distance), `prepare/race.rs`
whether it may start (on any road since 26.12; the rule for a limit is kept), `ride/race.rs` the states during it.

The same race, seed and power give the same race, to the last bit. Where the model stands
in for something real, say so in the code.

### a sporting director who advises the rider during a race

A design that fits, not built:

- **Reads**: the race's view (`coach-core/src/race/race/view.rs`: every rider's place,
  speed, power, shelter, group and gap; the person's gradient, wheel and stance) and its
  `events`. Outside the core the same is in the states `ride_race` (riders, news, result),
  `race_field` (where everybody is) and the race part of `live_ride` (`LiveRace`).
- **Advice by rules** belongs beside the race in `coach-core`: a pure function from the
  view to a sentence or nothing, deterministic and tested. A director that knows only what
  a director would know should say so: the bots' own minds are not his to read.
- **Speaks** through the states: a field of `ride_race` or of `LiveRace` (or an area of its
  own), set in `coach-app-core/src/ride/race.rs`. The interface draws the text. If it is to
  be kept with the ride, it goes in the journal.
- **Advice by Claude** would be a service in the host (`coach-host/src/service.rs`) that
  reads states and speaks by events. The coach may follow a ride only if the rider switched
  on `coach.sees_live_ride` (off by default). Answers take seconds.
- It **advises**; it never changes the load or the rider's line.

What the app says and where on the screen is a product decision: ask the owner, with a
picture, before building it.
