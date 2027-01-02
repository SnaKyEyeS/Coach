# Decisions that stand

A summary, by topic, of what holds on 2026-12-25. "Owner" decided the product;
"engineering" was decided by whoever built it and may be changed for a good reason, with a
new entry. Dates are of 2026. **New decisions are appended at the end**, with date and
author; a changed one gets a new entry that says which it replaces.

## Product

- Owner, 23.12: a native app, private use. Linux first; a port to iOS or iPadOS is a
  possibility, not a commitment. No real-world road video.
- Owner, 23.12: the product is 100 % graphical; the command line is for testing only.
- Owner, 23.12: ride modes: ERG workouts, free ride with virtual gears, slope, routes
  (GPX), FTP tests. 24.12: races too.
- Owner, 23.12: plans and workouts are data, designed with Claude through the app's MCP
  server on a subscription, or imported from files. The example plan is only an example.
- Owner, 23.12: the app opens on a calendar with the next session and the coach. Analysis
  is left to intervals.icu; a past ride shows its basic data.
  (Replaced by the entry of 2026-12-28: the home page is a page of its own.)
- Owner, 23.12: a single FTP. A rider profile with dated values; the app proposes changes
  from measured values and never applies them silently.
- Owner, 23.12: English and metric.
- Owner, 25.12: after a ride a summary page asks how it felt (intervals.icu's scale and
  words, 1 best), the effort and a note; a past ride's pop-up shows and changes them.
- Owner, 25.12: the plan page shows the season, each week opening. The plan is changed only
  through the coach there, for now.
  (Replaced by the entry of 2026-12-28: a plan is edited and made by hand in a grid.)
- Owner, 25.12: the FTP test page shows both tests side by side, with past tests.
- Owner, 23.12: the coach's freedom is a setting; 24.12: three steps, and deleting always
  asks, at every step. The coach may read ride notes; it follows a live ride only if
  switched on.
- Owner, 24.12: after a crash the rider can carry an interrupted ride on (from the second
  it stopped, when he pedals), save it or discard it. Closing the window during a ride
  asks. A ride left paused is saved and ended after 3 hours.
- Engineering, 24.12: the coach's model and effort are settings (defaults: Sonnet, medium).

## Data and services

- Owner, 23.12: the app is the truth and works on its own. **intervals.icu is the
  synchronisation point**, not the source of truth.
- Owner, 24.12: nothing is written to intervals.icu without the rider's word. Connecting
  sends nothing. The rider is asked whether the calendar is mirrored there; after he has
  answered, rides go by themselves (setting: ask, always, never). A session changed on both
  sides is settled by him; a change made only there is proposed here; one deleted here is
  deleted there. Of a ride recorded twice the app's copy is kept here.
- Rule for agents, 24.12: **no agent writes to a real account**; tests use a mock server.
- Engineering, 24.12: rides taken in from a platform are never sent back to it. 25.12: a
  ride found there already is not sent; one that another recorder sent first stays unsent.
- Owner, 24.12: **Strava is for publishing, by hand.** No paid API. The app prepares the
  file and the words to paste; the rider uploads. The post is factual, without the app's
  name or promotion. Nothing from Strava reaches the coach (Strava's terms, as read on
  24.12).
  (Replaced by the entry of 2026-12-29: the app uploads rides to Strava itself, when linked.)
- Owner, 24.12: a ride in a world carries positions of a real place that matches the world,
  in the same file for Strava and intervals.icu. North is up, nothing is turned.
- Owner, 24.12: **Komoot by file**: the rider downloads the GPX; the app imports it or
  offers what appears in a watched folder. No login with a password.
- Owner, 24.12: OpenStreetMap tiles under an imported route. Engineering: only for the
  route opened large, cached, no prefetch, attribution shown, a setting turns it off.
- Engineering, 23.12: the journal is the master record of a ride; FIT files are made from
  it and kept locally.
- Engineering, 24.12: SQLite plus ride directories; a proposal is applied whole or not at
  all and can be undone.
- Engineering, 24.12: the app stores no Claude account. The intervals.icu key is in a file
  of its own (mode 0600) and in no log.

## Devices and power matching

- Owner, 23.12: keep it general: other trainers, sensors and head units; standards first.
- Owner, 23.12: power reference switchable, pedals by default. **The pedals are trusted,
  not the trainer's reported power.**
- Engineering, 23.12: capabilities, not brands; Bluetooth through `btleplug` behind our own
  interface; vendor protocols in small adapters.
- Engineering, 23.12: power matching learns what the pedals read for a given command; it
  never uses the trainer's report. 24.12: it takes the flywheel's inertia into account and
  says "not following" only on good evidence.
- Engineering, 23.12: speed and distance come from our physics and the reference power.
- Engineering, 23.12: a trainer is released by a ladder, level road first; whatever becomes
  of a ride, it is released.
- Engineering, 24.12: a device that connects and sends nothing is shown as that.
- Owner, 24.12: shifter pods (Zwift Click v2): the right pod alone, or both when the left
  one is unlocked. Engineering, 24.12: no restart of a pod while both are connected.

## The load

- Engineering, 23.12: **no full load on resting legs.** After any interruption ERG starts
  light (50 W at most), waits for the cranks, then grows to the target.
- Engineering, 24.12: **one bound on a rising load** for both kinds of gears: 60 W at once,
  then 60 W a second, nothing while the legs slow. Less load is given at once.
- Engineering, 25.12: the road keeps the road's own pace both ways (2 % of gradient a
  second, into a climb and out of a descent); the bound takes whatever meets legs that
  rested, were let go or lost their load. Legs that do not drive the wheel have let go.
- Engineering, 25.12: another app that has the trainer is not fought: the load is light,
  the rider is told, and control is asked for at a slow pace.
- Engineering, 25.12: **whatever changes the load is reviewed independently of its author
  before it is ridden.**

## Gears

- Owner, 24.12: virtual gears like a real bicycle's, shown as teeth (chainring x sprocket),
  with a choice of chainrings and cassette. Synchro shifting (up and down; the app picks
  the chainring) is the default; manual stays. **No automatic shifting** (tried and
  dropped).
- Owner, 24.12: the default is 50/34 with a 12-speed 11-34; the editor is a pop-up.
- Engineering, 24.12: over plain FTMS, by scaling the road told to the trainer, so that it
  serves any FTMS trainer. The trainer's figures that FTMS does not tell are assumed and
  said so (`coach-core/src/trainer.rs`); a trim from the pedals corrects the rest.

## Races

- Owner, 24.12: a third kind of ride with its own page. Up to 20 bots, with drafting; a
  loop over a chosen number of laps, else start to finish. The last race is remembered.
- Owner, 24.12: the app helps to hold a wheel. After the finish the ride goes on until the
  rider ends it. A race is paused by hand only, and the whole field stands still.
- Owner, 24.12: **no tricks**: shelter is a share of the air drag, never told as a slope.
- Owner, 25.12: the person is **never blocked**: he cannot steer on a trainer, so the app
  chooses his line and he goes through where there is none. **Bots keep their rules** and
  do not overlap among themselves.
- Engineering, 24.12: same race, seed and power give the same race; bots get no hidden
  help; one simulated bicycle, the race's.
- Engineering, 25.12: level roads only, a road steeper than 1 % over 100 m refused at
  Start. Owner, 26.12: **races are ridden on any road**; the limit is `None` (below).
- Owner, 25.12, decided and not yet on `develop`: the race's ride screen (a slightly higher
  camera, names only of the wheel followed and of who attacks, a view from above on the
  flat road, a card for a saved race, a count of riders before the start); the app takes
  the nearest free line when somebody is beside the person.
- Engineering, 26.12: the help that holds a wheel acts only **behind that wheel**, in its
  line and with a gap, and the same one condition says that he holds it and tells him the
  wheel and its power (`is_behind` in `race/sight.rs`). Beside it he is free, or passes.

## Worlds and assets

- Owner, 23.12: stylised, green backcountry worlds, chosen before the ride; a game engine
  (Godot) draws them.
- Owner, 24.12: **assets free or made here only**, no paid packs. Non-commercial and
  attribution licences are allowed, recorded, and kept apart from CC0
  (`godot/world/ASSETS.md`).
- Owner, 24.12: in ERG a climb changes the speed, not the resistance. In a free ride the
  slope is felt; how much of it is a setting.
- Owner, 24.12: no memory budget for the worlds. A higher graphics level for a dedicated
  card. Engineering: the frame-time budget is for an integrated GPU.

## The interface

- Owner, 23.12 and 24.12: **compact and clean**: slim controls, modest padding, pop-ups
  over crowded pages, no control on the ride screen that is not needed. Proposals are shown
  as pictures before they are built.
- Engineering, 24.12: Godot 4 for the interface and the worlds, the core in a host process.
  It draws and computes no domain numbers.

## Beta and installation

- Owner, 24.12: **no backward compatibility** and no upgrade paths for now. Nothing deletes
  recorded rides on purpose.
- Owner, 24.12: in the end the app is installed as a Nix package (a late step; `install.md`).
- Owner, 25.12: a Mac package (`packaging/macos`) is built only when he asks for one.
  (Replaced by the entry of 26.12: a rolling build after every push to `develop`.)

## Open points

Known faults (simulation; each with its figure in `load-safety.md`, "Open"):

- Virtual gears: a climb comes late (the load waits while the legs slow).
- A bicycle with a small chainring on a trainer with one sprocket has gears that are far too
  light until it has been ridden on the level for some seconds; on a descent they stay so.
  Stating the chainring and the sprocket on the trainer would end it; that setting was shelved and
  then taken out of the program (the entries of 26.12 and 27.12 below).
- A trainer that tells no speed, or a wrong one, is handled worse.
- A very light flywheel, or a speed told two seconds late, lets single orders of 130 to 280 W
  through; real gears on a light flywheel meet a hill harder than on a road.
- A workout on a trainer that another app has taken without a word may go on without a load
  until the next target.

Not verified:

- The newer work has not been ridden on a real trainer: the bound and its later cures, a
  shelter, races, the 12-speed gears, another app taking the trainer. No rule of hills has
  been felt.
- Any trainer but one (a KICKR Core 2 with a Zwift Cog).
- Anything on a real Mac. A GitHub runner builds it and passes the gate; no window,
  Bluetooth or trainer has been tried.
- Much of the interface has not been seen by a person on a screen.
- Whether intervals.icu keeps one activity when a ride reaches it twice.


## Later decisions

Append here: date, author, decision, why.

- 25.12, owner: a second contributor joins. Work comes in by pull request into `develop`
  with `./check` green; not all of it needs the owner's agent's review; GitHub Actions may
  be used freely.
- 25.12, owner: that contributor builds the app himself from the repository on his Mac; no
  package is made for him. From a fresh clone to `./coach --demo` on macOS is therefore a
  path that is kept written down (`contributing.md`).
- 25.12, owner: the owner's agent merges the pull requests. Engineering, the same day:
  every change to `develop` is a pull request, the owner's agent's too, so that there is
  one record; its own are merged on the local gate, a contributor's on GitHub's run.
- 25.12, owner: the repository stays private for now. Making it public would need a new
  history (the present one holds personal details), a licence and a scan for secrets.
- 26.12, engineering: on GitHub the gate runs without Nix (Rust from rustup, Godot from its
  release, checked against the release's sums): the dev shell's clippy for this Rust is not
  in the public Nix cache and a runner cannot build it. The dev shell is not checked there.
- 26.12, owner: one way to build, on Linux and on a Mac, and the same on GitHub: the
  flake's dev shell. The Rust is no longer pinned to a version newer than nixpkgs' default
  (the pin dated from a front end that has left the tree, and was why the cache lacked
  clippy): it is nixpkgs' own, which the cache has whole for both systems, and moves with
  the lock. The lock stays at nixpkgs of 16.12 (Rust 1.99.1, Godot 4.7.2): for the one of
  24.12 the cache had no Godot for a Mac yet. A lock is moved only to a nixpkgs whose
  shell and Godot the cache has for both systems (`nix build --dry-run` says so). This replaces the entry above. The shell for a Mac is unverified until it has
  been entered on one.
- 26.12, owner: the repository is public, as it is, with its history. So GitHub's runs cost
  nothing: the gate runs there on Linux and on a Mac for every pull request and every push
  to `develop`, the owner's agent's pull requests too, and a pull request is merged on
  that run. This replaces the entries on a private repository, on the Mac job by hand and
  on the owner's agent's local run.
- 26.12, engineering: tests ask `ps` and `getsid`, never `/proc`, so that they run on a Mac;
  a test that can only be for one system says so at its head.
- 26.12, engineering, after a review of the race's screen: every figure and every word of a
  race that a screen shows is made in `coach-app-core` and has its test there (the place
  and its words, the distance left, who is named on the road and for how long, a result's
  time or gap). A name is cut by the interface; a sentence never is. Jersey colours are
  stated once, in the worlds' `core/rider_looks.gd`, and read by the panels.
- 26.12, engineering: the gate has a step `worlds`, the worlds' own checks that need no
  renderer (`godot/world/tools/check.sh`). Those that need one, and two that take
  minutes (camera, ground), are run by hand.
- 26.12, engineering: the load is worked out for every speed that the trainer's wheel may have
  when an order is there, and is made of slope before it is made of wind
  (`gears/shape.rs`). It takes the place of the rule that new wind comes in small steps
  unless the legs are steady: that one left him without a load, so that his legs sped up, so
  that they were not steady. The price: while a load grows it does not change with the speed
  as the road's would, for a second at a time.
- 26.12, engineering: the real gear is learned over a stretch of 8 to 20 s, from the way of the
  wheel by the turns of the cranks, borne out by the rider's power; evenness from moment to
  moment is not asked for, for no person has it. Nothing is learned from legs that may turn
  along behind the wheel. Without a told speed the power alone bounds the gear.
- 26.12, engineering: a road that stays the same is told again every ten seconds, so that a
  trainer which was taken without a word is noticed. A power target is not. Unverified on a
  trainer whether that can be felt.
- 26.12, engineering: the matrix judges at the wheel's true speed as well, and how long a load
  stays away; every allowance is a line with a reason in one table. Whoever cures something
  lowers its line.
- 26.12, engineering, on two issues of a review: **the power told for a wheel** is what it
  takes to go with it now: the wheel's speed, what it gains and loses, his air, tyres and
  gradient, and, where he has become slower than it and the account of the help is empty,
  what brings him up to its speed in 3 s. Up and down are smoothed alike (3 s, in the first
  seconds of a race over half the time so far); before, it rose in 3 s and fell in 10, which
  was half of what a start takes and 12 to 18 W too much after it. Without the last part an
  exact number loses the bunch, as nothing makes up for what was given too late. The price: the
  number moves more. What only brings him up to the wheel's speed does not count as passing.
- 26.12, engineering: **whom the app follows for him** is the one he has been sitting behind for
  a second, in his line with a gap of at most 2.5 m, and else the best wheel within reach. And in
  the first second of a race the bots behind the first row no longer "fall back".
- 26.12, engineering, on the conditions of a review of the power told for a wheel (it replaces
  the smoothing of the entry above; whom he follows and the help stay as they are):
  - **A new wheel.** What he lacked to the speed of the last one is not carried over to the
    next: it begins at nothing. What the wheel gains or loses goes on where the two go together
    (less than 1 m/s apart), as in a bunch. Before, he could read 800 W behind a wheel that took
    none.
  - **Calmer.** The air is counted at his own speed, not at the wheel's: they are one behind a
    wheel he holds, and somebody who rolls past to the front no longer makes the number leap.
    Gains and lacks are smoothed over 4 s (was 3), at the start of the race over half the time
    so far. The price: behind somebody who sprints away the number is late, and lower than what
    it takes for longer than before.
  - **The estimate of a race's time reads this number too.** Its rider gave up a wheel, and went
    back to his own tempo, as soon as the number was a watt above the most that he gives; then he
    lost speed and the number rose further. Now he gives that most while the wheel is within 5 m,
    as a bot does. The estimate has to be within 26 s, on average over a dozen races, of a bot
    with his legs among four stronger ones over 20 km.
- 26.12, owner: races are ridden on hills as on any road (`MOST_STEEP` is `None` in
  `coach-app-core/src/prepare/race.rs`; the rule that refuses a road is kept and tested,
  for a limit should one be wanted again). What was known when it was decided, all in
  simulation: a race adds next to nothing to the hill itself, so a race on hills asks of a
  trainer what a free ride on the same road does, and free rides on hills were open. With
  virtual gears the largest single order in a hilly race was 84 W on a heavy flywheel that
  tells its speed and 134 W at 10 and 20 kg; with real gears about 300 W, the road's own
  2 % a second; on a light trainer that tells no speed the load was gone for up to 19 s.
  The reviewer of the load had advised to wait for a hilly free ride on a real trainer;
  none had been ridden.
- 26.12, owner: in a race the shelter is a slim bar in the power card ("DRAFT"), shown at
  every moment, in the place of the words; the core tells how full it is (`shelter_fill`:
  full with what the best place behind one wheel saves). And where staying on a wheel takes
  more than the best sprinter with the rider's FTP gives for 5 s, no number is told: the card
  says that it rides away. That bound is an estimate from the bots' table, not his own best.
- 26.12, engineering: a trainer's own gears (a vendor's unpublished messages) are tried first
  by a development command, `coach gears-probe`, one step for each key press, everything
  recorded without address or serial number. Limits in the code (3.5 stays the hardest ratio,
  also for a large chainring), the easier gear before any harder one, harder gears in tenths
  and never unwatched, the easiest gear left if neutral was the load, judged by measured
  power at equal cadence, and a way out that ends in the app's release. After an independent
  review and its cures, in simulation only: never run on a trainer, and a second look is due
  before it is. No ride uses it (`load-safety.md`).
- 26.12, engineering: `coach gears-probe` tells the trainer nothing that may change its load while
  the legs turn, on no path. In the place of the entry above where that says otherwise: no tenths,
  no way out that writes to turning legs, no slope. What a firmware makes of a ratio is not known,
  so no order of writes is safe for somebody who pedals; a load that stays is, since he can stop.
  The connection itself refuses the write. In simulation only; an independent look is due before
  it is run on a trainer (`load-safety.md`).
- 26.12, owner: how a ride felt goes to intervals.icu with the ride, and so does a note that
  is written or changed after the upload, as the activity's description. Engineering, the
  same day: the feel, the perceived exertion (`feel`, `icu_rpe`) and the note are told once
  the ride is there, and again when the rider changes them; an operation of its own in the
  queue, and what was told is stored with the ride's sync state (schema 6). The activity is
  read first, and a value is set only where there is none or exactly what the app set itself
  before. Another one stays and the ride says so. What is cleared here is not cleared there.
  The note goes only to a ride that the app uploaded, never to one only found there, and of
  such a one nothing goes while rides are set never to go, or before anything about the
  account is answered. For these requests only a 401 is the key: a 403 or the like is about
  that one activity; one not found is tried once more a minute later, for it may have just
  been uploaded. Unverified on the real service: that a `PUT` with only these fields leaves
  the rest of the activity as it was (only they are sent), how it writes a description back
  (one that it changes would be kept as its own), and that a new activity can be read and
  changed as soon as its upload is answered.
- 26.12, engineering: the picker of routes shows the streets too, and holds the core's one
  map while it is up. A route's map is asked for only once the choice has rested on it for
  0.4 s, so that the tile server is asked for nothing that is only passed over.
- 26.12, owner: a rolling build of the Mac package after every push to `develop`, as a
  prerelease, with the licences of what it ships.
- 26.12, owner: the gear that the chain is in on a trainer with virtual gears can be stated
  (chainring and sprocket, in the bicycle's gears), and by default it is learned while riding.
  It is stored with the bicycle (schema 7) and stays when the chainrings or the cassette change.
- 26.12, engineering, after an independent review of that setting: **what is stated is a first
  guess of the real gear, never evidence of how fast the wheel can be.**
  - It passed for known, and the bound on a rising load then took the wheel for 1.2 times as
    fast as the stated gear makes it, at most. A chainring stated too small was a blow: 562 W in
    one order with 34 teeth stated for 50, and more than 4000 with the worst statement.
  - `GearsConfig::is_development_known` is gone. The fastest that the wheel can be is reckoned with
    the hardest gear a bicycle has (12 m a turn) until the wheel has been ridden, then with 1.2
    times what the rider's power, or a told speed that it bears out, says of the gear. No part
    of that is taken from a statement. "Known" means measured.
  - Three things beside it, which change rides with nothing stated, too: one told speed alone
    is no measure of the wheel, and until the gear is known a told one is taken to be a second
    old; what a brake takes by itself no longer makes a gear seem harder; the gear is learned
    from 30 rpm on, not from 50, for under a load that is far too heavy he turns just less.
  - In the author's simulation, of 4,536 cells (nine statements, six bicycles, seven scenes,
    twelve trainers) none was worse than the same with nothing stated within the tolerance of
    his comparison (before: 1,025). The second review disproved what this seemed to say: see
    the last entry.
    Rides with nothing stated: of 7,466 scenes without a told speed 13 have an order above
    100 W (93 before); with one the longest time against next to nothing is 0.16 s longer on
    average. Six of 34,810 scenes leave their limits (two before), in ways that were known.
    Workouts and real gears are as they were.
  - Left out: refusing statements in the core. What nobody has on a trainer (below 4.2 m or
    above 8.4 m a turn) is worth a question on the screen, for the feel and not for the legs.
- 26.12, engineering, after the second independent review: the changed load of rides with
  virtual gears lands, the setting for the gear on the trainer stays off the screen (issue 26).
  A rider who states nothing, or the right gear: land. A wrong one is no blow where a true
  speed is told and the flywheel has 20 kg or more; stated too small on a light flywheel or
  without a told speed it can be worse than nothing stated (simulated: 796 W in one order
  where nothing stated gives 417). The core keeps the command. Before the setting is shown:
  the review's cures A and B, a decision on clipping in, and a third review
  (`load-safety.md`, "Open").
- 26.12, owner: **the setting for the gear on the trainer is shelved.** The gear is learned
  while riding, as the apps this one replaces do it (there the trainer works it out from
  cadence and the flywheel's speed, and nothing is asked). What can be measured or learned is
  not asked of the rider: the less a load leans on what somebody states, the better. The
  setting stays in the core and the store, off the screen. A trainer's own gears, where the
  real gear is measured in the trainer, are the way on (`load-safety.md`, "A trial of a
  trainer's own gears").
- 27.12, engineering, simulated and reviewed independently under the load rule: **with virtual
  gears, until the real gear is known, a told speed says how the wheel goes on only while it is
  of what the legs do now.** A rider who took a foot out and went on in a ride's first seconds
  got one order of some hundred watts on a light flywheel, for the app reckoned on from a
  wheel that ran out. Until two speeds of this drive are there the wheel is reckoned from the
  legs, as no slower than at 85 rpm; a start from a standstill is exempt for as long as its
  wheel has not been told slower. The price is some seconds against little after clipping in
  again, never a heavier load. Open and written down: a trainer that tells its speed two
  seconds late is worse off than before in this one scene, and the cure for that is to
  measure the lateness (`load-safety.md`, "Open").
- 27.12, owner: the stated gear on the trainer leaves the code. Gone are the bicycle's field,
  the two commands, the hidden control and the tests of a statement; the store's version 8
  takes the field out of a database that has it. The real gear is learned as before.
  Simulated rides with nothing stated are the same order for order (53,437 compared rides).
- 26.12, owner: a race begins with a neutral stretch, as on the road: the field rides together
  at an easy pace behind a lead car, nobody attacks, nobody passes the car, nobody is dropped.
  At kilometre zero the flag drops, and distance, time, places and gaps count from there. Its
  length is a setting of the Race page, 500 m at first; 0 is none, and the race is as it was.
- 26.12, engineering, simulated only; reviewed independently under the load rule on 27.12: the
  roll-out is a phase of the race (`race/roll_out.rs`), not a rule in each bot.
  - The pace of the car is that of the rider's own bicycle at half his FTP in the shelter of a
    bunch, from the standstill and uphill too, from 7 to 35 km/h. The car sets off when he does,
    waits where a gap opens in the field, and stops where he stops.
  - He cannot pass it because his bicycle on the road is held, as it is on a wheel. The trainer
    is told a gradient and a shelter and no speed, so it hears nothing of the car nor of the flag:
    the orders are those of an empty road with the same shelters (a test). What it gives up: held
    there, his speed on the road is lower than his power would make it, as behind any wheel.
  - Before the flag he passes nobody on whose wheel he sits, and nobody crosses the line behind
    the car. One who never sat on a wheel (a sprint from the grid, a roll down a hill) does go
    past riders, as far as that line. Who gives far more than the field takes leaves his wheel
    one to two seconds after the flag, and has the wind of any wheel that is left.
  - To begin racing at the flag is no attack: the first minute, in which nobody's effort counts
    as one, runs from the flag (found by the independent review).
  - The start of a race stays what it was, counted from the flag: an easy first tempo, and no
    attack of anybody's own accord in the first minute. That tempo is about what the front gives
    behind the car, so nobody jumps at the flag.
  - On a loop the metres lie before the line and the race is the same; on any other road they are
    its first ones, at most a quarter, and the race is what remains.
  - Approximations: the car is a line that nobody crosses, gives no shelter and is not drawn.
- 27.12, owner: the lead car is a real one, on the road and drawn by each world. It gives shelter.
  The riders may go up right behind it, as in the neutral starts of the great tours. While it
  leads, a slim bar for the pace stands where the bar for the shelter stands later: whether he
  gives enough or too much. At the flag it drives off ahead. Its shelter may be made smaller than
  a real one if the load at the flag cannot be kept in bounds otherwise.
- 27.12, engineering, simulated only, reviewed independently under the load rule the same day (it
  lands with conditions, all of them in `load-safety.md`); it replaces what the
  entry above says of the car as a line, and of nobody passing before the flag:
  - The rear of the car is the line that nobody crosses. The first row rides as near behind it as a
    row behind another. Who gives clearly more than the pace takes goes past the others up to it,
    between the two lines of the bunch, and takes nobody along: the others keep their places.
  - Its pace stays what it was, that of a bunch without a car. It is easier for all now. A pace that
    is easy only behind the car would have the field slow down at the flag, as the air comes back.
  - Its shelter goes by the gap to its rear, from 0.70 right behind it to nothing at 100 m, and is
    put among the wheels ahead by the rule there was. The numbers are from memory and judgement:
    unverified. They were not made smaller for the load's sake, for that was not needed.
  - At the flag it is always faster than the fastest rider, by nothing at first and then by more and
    more, so the gap opens in the same time whatever anybody gives and nobody is towed. Its shelter
    goes with the gap. So the trainer still hears of a gradient and a shelter only, and nothing of a
    speed or a flag. The largest orders at the flag are smaller than before; over two seconds up to
    33 W more come for who was right behind it. Figures: `load-safety.md`.
  - Its price: with a small chainring the gear on the trainer is learned less well before the flag,
    for the brake has less to do behind a car. Down the end of a lap there is still less load.
  - The bar tells no watts, for there is no wanted power. It is made of what the race does about
    him: how far he has dropped off, how much slower the field goes for him, how much of his power
    the brakes take. Its ends are "The field waits for you" and "Held behind the car"
    (`race/pace.rs`).
- 27.12, owner: the street map of an imported route can be zoomed and dragged (issue 56).
  Engineering: the tile server's rules stay the design. A view is asked for once it has rested
  (0.35 s), has at most the tiles of any picture and only those it shows, goes no closer than
  zoom 17 and no further than a fifth of the route's longer side beyond its bounds. The core
  makes every number of it (`open_route_map` with a `view`); the interface moves and scales
  the picture it has until the new one is there. The drawn worlds' maps are not part of it.
- 27.12, owner: the app can be installed from the repository's flake. No system configuration
  is changed for it: the package is only offered.
- 27.12, engineering: `packages.x86_64-linux.default` (and `coach`), an app of the same
  name, in `packaging/nix/` beside the other packaging; no overlay. The interface is an export
  with Godot's Linux template, as for the Mac (without tests and development scenes), patched
  to nixpkgs' libraries. The programs sit where the background program already looks
  (`bin/`, `share/coach/worlds`), so the app's code learns no new path. `./coach` and the
  installed launcher share `packaging/launch.sh`. Replacing a background program of another
  build is now said by `coach-host`, since a clone and an installed app share data. No path to
  a program is kept outside the store: the coach's tools are served by the background program
  over HTTP, and the file that says so is made anew for each chat. Release builds, this one and the
  Mac package, keep the overflow checks of the builds that the tests run (`Cargo.toml`). No native Mac package from the flake: the zip stays.
- 27.12, engineering (the drawn worlds): every world carries its road, and no moving
  part of a landmark comes within 1.5 m of the road's edge in plan over a full turn, at any
  size the landmark is drawn (`tools/check_movers.gd`, `tools/check_support.gd`, both in the
  worlds' `tools/check.sh`). Flemish Sky's mill stands a little further off, turned from the
  road, and grows larger than life to 2.5 times instead of 3.6.
- 27.12, owner: a race's finish shows. A banner stands over the road at the finish and another at
  one kilometre to go, the flamme rouge: gantries in each world's own style. The flamme rouge is
  a small plain red pennant, about a metre across, hanging under the middle of its gantry, with
  nothing written on it; the finish has a board that says FINISH and a chequered band. That they
  are small from afar is accepted. In the last kilometre the distance to go counts down in
  hundreds of metres, and crossing the line before the last lap says briefly how many are left.
- 27.12, engineering: the core tells and the rest draws.
  - The distance to go is rounded up in the last kilometre, so it never says less than is left:
    hundreds down to 100 m, tens down to 10 m, then metres.
  - One kind of brief notice on the race's card for the flag, the last kilometre and the laps,
    ten seconds each, the later replacing the earlier (`notice`, which takes the place of
    `flag`; no compatibility is kept).
  - A race shorter than 1.2 km has no flamme rouge: it would stand at the start.
  - One builder makes the gantries of all worlds (`core/gantry.gd` of the worlds): a mesh each,
    one draw and about a hundred to three hundred triangles, no shadow. A world gives the
    colours, timber or steel, and its own paint. On a loop both stand where they are for the
    whole race. The rocks and plants of a world are checked against them with a renderer, the
    ground without one (`tools/check_ground.sh`, `tools/check_gantries.gd`).
  - The road graph marks the three places where they truly are on the course, so on a race of
    several laps the finish and the flamme rouge come into it in the last lap only.
- 27.12, engineering (the drawn worlds): what carries a road. Both edges need a drawn surface
  within 1 m below. The middle then needs one within 1.5 m (the ground lies 0.9 m under it
  between the strips that close the sides), or walls on both sides, found by level rays from
  under the road: a road cut into a mountain is solid from wherever it is looked at, hollow or
  not. Judged by the geometry alone, with no tag and no list of known places, which is gone.
  A hollow under the middle that walls close off is not seen. Cured on the way: slits along
  Balcony Road's edges on bends, its bridges' missing deck, and High Pasture's two bridges,
  which stood beside the water they were to cross. One run builds each world once for this
  and for the moving parts (`tools/check_worlds.gd`).
- 27.12, engineering: in the gears' pop-up a row of teeth is given once, as a single text field
  is. A row that the core refused is sent again only when it has been changed, by neither Enter
  nor leaving its fields; a command that no core heard is not a refusal and can be given again.
- 27.12, owner: the lead car is one model per world, with a roof sign that reads RACE and nothing
  else on the roof: no bicycles, flag, brand or name. At the flag it drives off ahead. The pace is
  a slim bar where the bar of the shelter stands.
- 27.12, engineering (the lead car's drawing):
  - One builder makes the nine cars (`core/lead_car.gd` of the worlds). A world names its model
    and paint (`lead_car_style()`); the body is drawn with the material of its built things, the
    sign's letters and the lamps unlit so that they read with the sun ahead. Five draws and 580
    to 830 triangles: body, sign and lamps, a flat shadow, and one for each axle, whose wheels
    turn with the car's speed. No sun shadow. Each design is stretched to the length that the
    core says.
  - The worlds draw a rider's front tyre 0.93 m ahead of the place that the core has for him, so
    the car is drawn as much further on: the gap from his wheel to its bumper on the screen is the
    core's. It is as far from him as the core has them apart, as the other riders are.
  - It shrinks away between 350 and 480 m ahead, before the core drops it at some 500 m, so that
    it does not vanish at once. The renderer in use has no fade for an opaque mesh.
  - Its axles stand on the road, which gives heading and pitch (`tools/check_lead_car.gd`, in the
    worlds' `tools/check.sh`). The view from above draws it as a flat shape.
- 27.12, engineering (the race screens):
  - A race seen from above does not draw riders who have a time in the result: the card lists
    them. The rider himself is always drawn. The worlds draw everybody.
  - Nothing is drawn of a rider until the race has said who he is: no default colour.
  - A name over a rider covers no other name, no rider's mark from above and no roof sign of the
    lead car. It takes the free place nearest to its head, to a side before along the road, with
    a line to the head, and stays there while that is free.
  - A saved race shows the rider's jersey of the world it was ridden in (the ride's
    annotations have it; nothing new is stored).
  - A race's pop-up in the calendar is wide, with the card across it, where the window is at
    least 1100 design pixels. Twenty-one riders need no scrolling at 1280 by 720.
- 27.12, engineering (the worlds' place, issue 9):
  - The virtual worlds live in `godot/world/`, beside the interface that draws them and is
    shipped with them; they are no spike any more. The interface reaches them as before, at
    `res://world/`, and the host by the same `COACH_WORLDS_DIR` or the folder of the package.
    Stored data and the generated worlds' cache are unaffected: rides hold a world's
    identifier, and the paths inside the project are the same.
  - What was four links is now the files themselves. The project that runs a world alone is
    `godot/world/harness/` (`project.godot`, `main.tscn` and links to the files): Godot leaves
    out any folder of a project that holds a `project.godot`, so it cannot stand in
    `godot/world/` itself. The tools open it with `--path harness`.
  - The packages ship what they did: `harness/`, `tools/` and `results/` are left out of
    their sources.
- 27.12, engineering (two Godot projects stay, issue 82):
  - Looked at: running the worlds' tools from the interface's project, to end
    `godot/world/harness/`. Not done. Godot makes a project's autoloads for a script run
    with `-s` too, and the interface's one autoload is its client of the core, which starts
    the host on the rider's own data unless every run is told otherwise; nothing would stop
    a run that forgot. The tools would also share the app's `user://` and its settings (low
    processor mode, the window's size, the renderer), which are not theirs. The harness
    keeps a tool's run apart from the app for the price of a project file and five links.
  - Gone, as nothing used them: `godot/world/CORE-CHANGES.md` (git has the history),
    `godot/world/results/` (three old measurements), `godot/world/tools/bench.py` (it waited
    for a spike's processes; `bench_all` measures every world).
- 27.12, engineering (the spikes go):
  - `spikes/` is removed: the first trial of the chat (`coach-chat`), the comparison of
    interface frameworks that led to Godot (`framework-3d`) and the first Godot interface
    (`front-godot`). Their answers are in this log, nothing used them any more, and git keeps
    them. The worlds, the fourth, had moved to `godot/world/` the same day.
  - The rule from now on: a spike is a stand-alone project in `spikes/` and is removed once
    its answer is recorded.
- 27.12, engineering (the development shell's libraries):
  - On Linux the shell now holds one library, D-Bus, for Bluetooth: `libdbus-sys` finds it
    at build time and the programs carry its path, so the shell sets no `LD_LIBRARY_PATH`
    any more.
  - Gone: Wayland, the Vulkan loader, xkbcommon, libxcb, libX11, fontconfig, FreeType and
    libglvnd (no crate links or opens them; the Godot of the lock carries the paths of its
    own), and OpenSSL (no crate uses it: TLS is rustls). The packages name their own.
  - Seen: the engine draws with no library path under Wayland and X11, with Vulkan and with
    OpenGL. With OpenGL under Wayland, which the app does not use by itself, Mesa then
    prints warnings about the second graphics card and draws all the same.
- 27.12 and 28.12, engineering, simulated only: **with virtual gears the weight of the trainer's
  flywheel is learned, and never asked for; what is learned can only make an order smaller** (issue
  35; issue 34 stays open). Reviewed independently three times under the load rule. The first two found that the form before them brought a new blow on light wheels after a stop. This is the third form; the third found no new kind of blow.
  - What is learned is a bound: a wheel that gained speed got its energy from the legs, so it
    weighs no more than that energy allows (`coach-core/src/flywheel.rs`). It needs the power and
    the told speed, and neither the brake nor the real gear. On simulated trainers of 5 to 20 kg
    it is mostly there within five seconds of a brisk start, and on the lightest wheels often never (until 29.12, see the entry on the times of the readings), at 1.2 to 2.5 times the true weight; one of
    50 kg or more is not told from 62.
  - Before that, and wherever it does not say that the wheel is lighter, the usual 62 kg stand and
    every order is the one of before. To begin with a light wheel instead was measured: no order
    of a start is smaller for it where a true speed is told, and the load comes a little later on
    every trainer.
  - It is used for one thing: how fast the wheel may be until the next order. The faster that is,
    the less an order asks for at the speed of the wheel and above it. So in any state, for any weight, right or wrong, and whatever the legs do next, no order is larger there than it would have been without. (One case was open, an easier gear: cured, see the next entry.) A statement of the rider's was removed because a wrong one was worse than none, and
    this must not be.
  - **What was given up: a light wheel that has stood is not believed any sooner for its weight.** It
    was, in the first two forms, for the load to be back sooner after a stop. Then all depended on how
    fast legs go off that nothing holds, and every guess at that was refuted by legs that did
    otherwise: by the power they had given, by their fastest cadence and a tenth more, and with an
    unknown gear on the bicycle itself. Taking them for 115 rpm would have been the next such guess.
    A narrower form was weighed as well: exactly the orders of before after every stop, until he has
    pushed for some seconds. It leaves what the code of before does after stops of six and eight
    seconds, up to some hundreds of watts on light wheels, which the form that was taken makes smaller.
  - A bound says how heavy the wheel is at most, and nothing says how light it can be. So beside the
    energy his cadence counts: the wheel may be as fast as his fastest cadence of the last five
    minutes, and as 85 rpm, at any moment; a tenth more while he has not pushed for three seconds. It
    had ended there at first, and who rode softly for some seconds after a stop and then stamped met
    a larger blow than before any of this.
  - What was learned is not forgotten within a ride, though a trainer that tells too much speed for
    two seconds makes its wheel seem light to the end. That costs time. Every way of forgetting, and
    of waiting longer before a gain counts, leaves more light wheels taken for heavy ones.
  - The tests hold stops against the code of before, side by side: any slope, gear and length, legs of
    60 to 150 rpm, a speed that is late or missing (`gears/tests/flywheel/stops.rs`,
    `coach-session/tests/rides/stops.rs`). A change after which a stop is worse than it was does not
    pass, whatever it assumes.
  - Left as they are: real gears, where nobody rides a light flywheel; the weight in the comparison
    of brake and power meter; and nothing is remembered from ride to ride, for a start teaches it.
- 28.12, engineering (the drawn worlds):
  - Nothing planted stands in a race's gantry or hangs between it and the eye up to 50 m before
    it. One rule for all worlds, where they plant (`Planting`, `Gantry.Space`), not a patch in each
    kit. The gaps it leaves in a canopy are there in every ride, for a world is built once. The
    check of it (`tools/check_gantries.gd -- --planted`) is not in the gate: it scatters all nine
    worlds and takes some five minutes on a fast laptop. `tools/check_ground.sh` stays out too: it
    needs a renderer and lists several hundred stretches of low leaves and ground that are not
    about gantries.
  - A torrent's `at` in High Pasture's route file is where the road as ridden crosses its line
    (`make_route.py`), and the world lays its bridge there without looking for the water.
  - What a world moves with time goes by the ride's minutes (`World.minutes`), not the machine's
    clock: High Pasture's clouds, Balcony Road's birds, Flemish Sky's sails. Shaders still run on
    the engine's time.
  - A folder of worlds that the rider has typed and that holds none is said under the setting, by
    the core (`SettingItem.problem_text`).
- 28.12, engineering, simulated only, reviewed independently the same day: **an order is held to the
  one that there would be with nothing known of the flywheel's weight** (virtual gears), at the
  speed of the wheel and at the highest that any wheel is taken to have. Before, a wheel that may
  be faster could bring a larger order where the road has less wind than the rider has already, as
  after a shift to an easier gear: up to 69 W more, within the bound on a rising load.
  - Weighed and not taken: only one more speed at which the bound is looked at. It closes the case
    in rides as well, but for 7 of 320,000 random ones (9 W at most: a step of the wind is worth
    some newtons at 29 m/s, where it is looked at). But it holds case by case, and not where an
    order is under way with less wind than the trainer has (seen in random states, in no ride).
    Holding the one order to the other needs no such cases.
  - It can only take slope from an order. It holds order by order, from the speed that the wheel is taken to have up to 25 m/s; a later order of the ride can still be larger. Where nothing is known of the weight, on a wheel of 62 kg
    and with real gears, nothing changes.
- 28.12, owner: the top bar's Rider, Devices and Settings are one entry, "Settings"; its page
  switches between the three by its title, the names side by side, General first (so named, not "Settings" a second time). More may
  stand there later. Engineering, the same day: the three share one column, the window's
  width, so the names keep their place (the devices' card, until then at most 1090 wide, is
  as wide as the others, and its heading is above it); which was open is not remembered, the
  entry always opens Settings.
- 28.12, owner: a few starter workouts come with the app, so that a fresh install has
  something to ride. Engineering, the same day:
  - Six files in the workout format (`examples/workouts/`), targets in per cent of FTP, read
    at run time from the folder the launcher names or the installed one, as the worlds are.
    Both packages carry them.
  - They are put into the library once for each data directory, whether it is empty or
    not, except those whose name a workout there already has (owner, the same day; at first
    only an empty library was to get them). From then on they are ordinary workouts and a
    deleted one does not come back. That it happened is
    a row of the database's `setting` table that is no setting and on no screen: it lives and
    is backed up with the library it speaks of, and needs no migration.
  - With no folder, or one file that cannot be read, none is put in and nothing is marked:
    they come at a later start.
  - They are listed under "Starter workouts": those of no plan that the app itself made.
    The core now says each workout's heading. The demo gets its starters when the app first
    starts on the example data, after the plan: four of the six have the name of one of the
    plan's workouts, so two are added.
- 28.12, owner: pull requests wait less. Engineering, the same day: on GitHub the Linux gate
  runs in parts side by side (`./check PART...`), and a last job, still named `linux`, passes
  only if every part did. The two shares of the tests are made of one package's name, so a
  new package cannot fall out. `./check` alone stays the whole gate, as a person, an agent and
  the Mac's job run it.
- 28.12, owner: **the app remembers for each trainer what it has learned of its flywheel**, so that the
  next ride on it begins with it. Nothing is asked of the rider, and no table of models is kept.
- 28.12, engineering, simulated only, reviewed independently the same day under the load rule, to land with conditions
  that were text (how the trainer's flywheel is remembered):
  - What is remembered is the bound of the last rides, the least of the last five that have shown one. It is
    of one trainer, by its Bluetooth address and not its name (two of one name are two), and by one power
    meter, for what a meter shows wrong makes the wheel lighter or heavier for that meter only. A ride in which
    the trainer told the power itself so leaves nothing to one with pedals, as long as the pedals stay away.
    **If the pedals are back within some 8 s of his setting off, what the trainer's power has shown is noted under
    the pedals** (46.8 kg for 62 in the ride machine, 11 kg at worst in the core, both the reviewer's). It costs a later
    load for five rides. Open; `a_meter_that_stood_in_leaves_nothing_under_the_pedals`, ignored. To forget the
    stretch when the meter changes would cure it: a change to the load, with a look of its own.
  - It is kept apart from what the ride itself shows, and an order that is made with it is held to the one
    that this ride's own knowledge alone would give. So in the same state no order is larger for it, right
    or wrong. A bound that was simply put in place of "nothing known" would have been held only to the order
    with nothing known at all, and could have been above the one of today after a shift to an easier gear.
  - A bound that is too high is put right by the ride, as if nothing were remembered. One that is too low is
    not, and costs a later load for that ride: what a ride shows is only how heavy the wheel is at most, and
    a lower limit would need to know what the brake takes. It is gone after five rides that show the wheel as
    it is, which is why a ride also notes a wheel that is not light. Five and not three: on the lightest wheels
    three rides still had bounds of up to four times the weight, five of up to two and a half.
  - Weighed and not taken: the second least of the last rides, so that one bad ride never counts. It throws
    the best start away, and a light wheel would be known one ride later; a wrong one costs only time. An age
    after which it is forgotten: a wheel does not change with the calendar.
  - It lives in the journals of the rides (a new kind of line, `flywheel`) and nowhere else. A ride begins by
    reading the last ones. So there is no migration and no second copy that could disagree; it is there after
    a crash as far as the ride is; and a ride that is discarded or deleted takes it along.
  - A line that says what no wheel can weigh (under 2.5 kg, or no number) is damaged and left out before the
    least is taken. If the last rides cannot be read at all the ride starts with nothing remembered, and its
    journal says why. There is no time limit on the reading.
- 28.12, engineering, for the owner's decisions: **a training plan is a thing of weeks and days,
  followed or not**.
  - A plan has a length in weeks, phases by week and sessions by week and day. The only date it may
    carry is its goal's. It gets dates when it is followed: from a chosen Monday, or so that its last
    week is the goal's, beginning at a chosen week (after where it was stopped, if it was). Days
    before today get nothing.
  - Several plans can be followed at once. Following one takes nothing of another off the calendar;
    the dialog says on how many days another has a session too. The home shows every followed goal.
  - The store keeps the plan's sessions and the calendar's entries apart. The plan's are the truth of
    the plan; a followed plan's entries name the session they stand for, and every change of the plan
    is carried to them in the same transaction. A session moved, skipped or removed on the calendar
    changes the calendar only. What is ridden is never changed or taken off. This is why the rows are
    the store's: no screen and no coach tool can leave the two apart.
  - Stopping takes off every entry that was not ridden. Deleting a plan does too.
  - By hand a session can be moved, removed or given another workout, and a plan renamed or
    duplicated. Plans are made with the coach only. The coach can do what the page can, and always
    asks before following, stopping or deleting. "Put aside" is gone: a plan that is not followed
    is simply that. ("Plans are made with the coach only" is replaced by the entry of
    2026-12-28: a plan is edited and made by hand in a grid.)
  - Only the calendar is mirrored to intervals.icu, so only followed plans are.
  - Migration 10 turns the plans of before into this: the calendar stays as it was, every entry and
    ride, and each session of a plan gets an identifier of its own. The plan file is version 2 (weeks
    and days); a file of version 1 is refused with that reason.
  - What a proposal would do, and what the rider's dialog of following says it would, is found by
    carrying it out in the store and taking it back: there is no second account of what following
    or stopping does.
  - However free the coach is, he asks before an entry that was not ridden leaves the calendar or
    is moved to a day gone by, whatever the change that does it is called: a proposal is carried
    out and taken back in the store to find out.
  - Which entry of the calendar is of the present following is said once, by the store: the one
    first put on the day on which this following places its session.
  - Whatever takes a plan's sessions, or one session, off a calendar that is mirrored says that
    they leave intervals.icu too.
  - A rewriting, stopping or removal is made for the plan as it then was, with its sessions and
    entries. After any change of those it is refused and has to be proposed anew.
  - A stored plan or plan session with figures that do not hold is told as one that cannot be read.
  - While a session of a plan is being ridden, or an interrupted ride of one waits to be saved, the
    plan is not stopped, rewritten or removed, by the rider or by accepting a proposal, which stays
    pending. The rule is the app core's (`ride/spare.rs`), not the store's: the store does not know
    that a ride is on.
  - A ride is judged by what it was started as, so what the ridden session asks for (workout,
    test, length) is not changed either; a ride that was interrupted and can only be saved holds
    its session until it is saved or discarded.
  - The same holds for every other door to that session, of a plan or not: removing or moving it in
    the calendar or in its plan, giving it to another ride, undoing a change that brought it, and a
    coach's change that would be applied without asking. Each change is tried out and taken back to
    see what it does to the entry, so none is judged by its kind.
  - A ride makes a pending stop or rewrite stale: it is proposed anew.
  - A proposal to remove a plan that was waiting before migration 10 is refused as stale, with a
    plain sentence, and is to be proposed anew (beta: no effort goes into upgrade paths).
  - A removal or rewriting is also stale once one of the plan's workouts, which it would delete,
    was changed, added or deleted. A stop leaves the workouts and does not look at them.
  - Phases are ranges that do not overlap, so a phase wholly inside another loses the outer one its
    tail in the migration.
  - A session of a followed plan that was ridden is refused any move, change or removal by the
    store itself, so no screen, proposal or undo can do it.
  - Replacing a plan's content (the coach's `propose_plan` with `replaces_plan_id`) keeps it the
    same plan, followed or not. What was ridden stays; a new session on the week and day of a
    ridden one is taken to be it; every other session is placed anew, so a session that had been
    moved or skipped on the calendar comes back where the new plan has it.
  - The coach may not propose to follow a plan from a Monday that its goal is not after. The
    rider's own page allows it. (Superseded by the next entry.)
- 2026-12-28, the agent: the Plans pages of the interface, first part.
  - Nobody follows a plan from a Monday that a goal still to come is not after: the store refuses
    it, and the dialog says why before it can be confirmed. A goal that has passed stands in nobody's
    way, so that a plan can be ridden again: the dialog says so, ending on it is not offered, it
    reads "was ..." wherever it is shown, and the calendar page does not list it.
  - A calendar entry that is done keeps its day, refused by the store.
  - The top bar has "Plans": the list (followed first), the menu of each plan, the dialog of
    following, and each plan's own page. The calendar page lists the goal of every followed plan.
    What has no command yet (a new plan by hand, editing, moving or replacing a session from the
    plan's page, dragging) is not shown.
- 2026-12-28, the agent, on the owner's decisions about the settings.
  - A folder is never typed: it is chosen with the computer's own dialog, like a file. A setting
    of this kind (`folder`) holds a whole path or nothing; the screen shows the path, cut in the
    middle, with a button to choose and one to clear. A relative path stored before is not taken.
  - The setting "Folder of the worlds" is gone: the app finds its own worlds. `--worlds` and
    `COACH_WORLDS_DIR` stay, for development. A stored value of it is ignored.
  - The quality of the worlds is one word that says nothing of hardware: "Low" and "Medium", the
    default, with no help line. The tiers are called `low`, `medium` and `high` everywhere;
    `high` is not offered yet. A value stored under an old name falls back to the default.
- 2026-12-28, the agent: the home page is a page of its own.
  - The app opens on it and the mark in the top bar returns to it; the calendar is a page of its
    own. The core chooses between three layouts: a first start, today's session first (a plan is
    followed), the quick starts first (none is).
  - A quick start each for a free ride, a race and a workout, always in that order. Each offers what
    was chosen last, read from the recorded rides and the saved race: nothing new is stored. An FTP
    test counts as none of them, and a race that ended without a result is not taken for a free
    ride. With no history the free ride and the race are on the flat world. The workout is the last
    one ridden, as it was ridden, else the library's first.
  - The welcome ends at the first ride, or when a trainer is remembered and weight and FTP are set,
    whichever comes first.
  - `choose` can name the place, so that a quick start is one command. The ride prepared so is the
    same as by `choose` and `choose_place`, which a test holds to.
  - A day of the home's week with several sessions opens the calendar.
- 28.12, owner: a workout is made and changed by hand, in an editor as drawn: the shape
  across the page, its edges pulled; the steps as rows, dragged; the fields of the chosen
  one. "New workout" beside "Import…", "Edit" and "Duplicate" in a workout's menu. Any
  workout is edited in place. A repeat inside a repeat is shown and its steps edited, but
  not made by hand in this round. Engineering, the same day:
  - The working copy is the core's (area `workout_editor`); the interface draws it and
    sends what the hand did. Steps and repeats are named by numbers that last as long as
    the draft.
  - A length pulled or stepped from the shape snaps to 30 s under 10 min and to a minute
    from there on; a target to whole per cent, or 5 W. Typed values are taken as typed and
    the format's check says what is wrong.
  - The five presets and Intervals (4 times 4 min at 105 % and 3 min at 55 %) are data in
    `coach-core`.
  - A new or duplicated workout is saved as the rider's own; an edited one stays whose it
    was, with its plan and code. Saving over one that changed or was deleted meanwhile is
    refused and a copy offered. There is no undo of a save.
  - A draft with changes is asked about before it is left or replaced. What is only missing
    (a name, a step) is said quietly; a warning is for what was entered wrong.
  - A range or a ramp made of one value opens around it (3 % or 5 W each way, a ramp 10 %
    or 20 W); ends typed equal are kept and listed as one figure.
  - A session in the calendar holds a copy of its workout, so an edit changes none that is
    planned. Whether to ask about the sessions of a plan waits for the plans in weeks.
  - Left out of the menu: "Put in the calendar", which the interface has no way to ask a
    day for, and "Export…", which does not exist.
- 28.12, owner: the app's explanatory texts are short and plain. A new text is written so:
  - Say what it does for the rider, not how it works.
  - One short line: a setting's help about 60 characters at most, a question's body one
    sentence. Nothing under a control whose label or options already say it (an empty help
    draws no line).
  - What must be known before something is lost, deleted, sent or published is said, once
    and shortly.
  - Plain words, the app's vocabulary, British spelling, sentence case. "Coach", not "the
    core". A refusal without a reason is said as "That did not work."
  - A sentence with a figure is built by the core.
  - What tells a rider what to do about the trainer's load during a ride was left as it
    was: a change to those texts is looked at with the load rule in mind.
  - Engineering, the same day: the sentence that refused a race on a steep road could no
    longer show (races are ridden on hills) and is gone, with the limit that only served it.

- 2026-12-28, owner: a plan is edited and made by hand in a grid (weeks by days) with the
  library's workouts beside it to drag onto days; "Edit plan" on its week view opens it,
  "New plan" makes an empty one. No Cancel: every change is kept and can be undone.
  Engineering, the same day:
  - The hand's changes are the coach's `Change`s, applied by the same store code, so that
    both make the same plan and the calendar of a followed plan follows the same rules.
  - A followed plan takes nothing on a day that has passed; a ridden session is not
    changed, and editing deletes no ridden one.
  - Undo is kept in memory: it ends when the app is closed.
  - A session is removed by its menu, not by dragging it away. A goal's date is typed.
  - Of a week's menu there are "Name a phase", "Add a week" and, on the last, "Remove";
    weeks are not copied, cleared or inserted.

- 2026-12-28, the agent: sessions are dragged, in a plan's week and on the calendar.
  - The drag sends the command of "Move to"; the core only says beforehand what can be picked
    up and which days take it. No day that is past takes a drop; "Move to" and the coach are
    not limited by that.
  - A move answers with its sentence and an undo. A rider's own move is no proposal, so the
    core keeps how to take the last one back, in memory, and `undo_move` does so with the
    same checks as taking a proposal back. It is gone after a restart.
  - In a plan's week the pop-up's "Move to" moves the session in the plan (a week and a day),
    as dragging does there; on the calendar and the home page it moves the day only.
  - The Undo of the grid and the one after a drag each take back only the change they name;
    taking one back tells the other the new revisions, so that it still can be.

- 2026-12-28, owner: no passing message may move any other element.
  Engineering, the same day:
  - Such messages (a world being prepared, a command that failed, the connection, the core's
    notices that are not urgent, what a move did) are one line in the bar at the foot, cut
    where it does not fit and whole as its tooltip. The bar is as tall with it as without.
  - Urgent notices have to be read whole: they lie over the page, as does everything where
    there is no bar at the foot (the ride, a low window). What a move did, with its Undo,
    is said there on every page: no page keeps a place of its own for it.
- 2026-12-28, the agent: a day of a plan's week has one rectangle, the same height for every
  day of the row, with "Rest" inside; a drop outlines that very rectangle.

- 2026-12-28, the agent: one system for the width of a page.
  - Every screen names how wide its content gets: `narrow` 720, `regular` 900, `wide` 1280,
    `broad` 1684 (design pixels, so they follow the zoom; the page's margins come on top),
    or `fill`. Below its width a page fills the window as before.
  - Fill: the ride and the workout editor. Regular: Workouts. Narrow: the unfinished ride.
    Broad: the home page in every state (the owner: it is the home, its layout may be wider).
    Wide: every other page, the plan's grid too.
  - The column is centred in the window. The coach's drawer lies over it and moves nothing.
  - The two bars keep their full width; their contents stand in the wide column, or in the
    page's where that is wider (the home page), and are never narrower than the page.
  - The home page and the page before a ride grow no taller than 1000, so that their
    pictures keep their shape in a high window.

- 2026-12-28, owner and agent: the workout editor is a dialog, not a page (the owner).
  - It opens over the page it was asked from and closes to it, with that page as it was.
  - Its size is fixed, 1200 by 640 design pixels; in a smaller window it takes all the room.
    The device bar stays in sight, and a notice above the page stays clear of the box.
  - Cancel, Save, the cross, Escape and a click beside it: the ways that drop changes ask
    first. It names no page width, and the ride alone fills the window now.

- 2026-12-28, owner: the coach is asked from anywhere in the app and answers in a pane that
  slides in from the right over the page, which stays as it is. It can be closed while the
  coach is working. The Calendar has its own way to it. The coach is told where it was asked
  from, briefly.
  Engineering, the same day:
  - One drawer, the shell's, so that conversation, draft and scroll are the same everywhere;
    the Home page has none of its own. "Coach" in the top bar, and C. Not during a ride,
    as before. It closes by its cross, that button, or Escape from inside it.
  - 380 design pixels wide (it follows the zoom) over the page at every window size; no
    layout knows of it. A line and a short, faint shadow at its edge.
  - The "Coach" button is outlined, held down while the drawer is open, and holds its word
    only. At its top right corner, on the outline: three dots that move as a wave while an
    answer is made, else one dot for what is unread. The button never changes size. The app
    has no setting for reduced motion, so none is asked.
  - "Unread" is what has not been on the screen, so the interface keeps it, not the core.
    An error, a lost answer and a coach that stopped count.
  - The keyboard stays with the drawer after its own buttons and after Enter. Tab and the
    arrows pass over what is more than half under it.
  - While something is carried over the page the drawer is out of the way, so that every
    place to put it down can be reached.
  - What a page puts in the field never replaces words the rider typed. While he has not
    touched it, the next page's takes its place and it goes when he moves to another page.
    A ride is named with the message only while what was put there for it is still in it.
  - The page and the id of a ride travel with the message; the interface words nothing. One
    line, at most 150 characters, not kept with the conversation. A ride asked about from
    its pop-up is named with that one message, as the pop-up closes.

- 2026-12-28, owner: the home page on a day with nothing planned, the week's strip, moving a
  session and the last ride.
  - With nothing planned, today is a short line and the three quick starts are large. In a low
    window the goals go into the heading line.
  - A day of the strip opens a pop-up, with one session or several alike. A skipped session says
    so there, as on the calendar.
  - There is one way to move a session: dragging it, also in the strip. "Move" and "Move to" are
    gone everywhere, and with them the way to move one by the keyboard.
  - The last ride has a small chart of power and heart rate, "Open" and "Ride it again".
  Engineering, the same day:
  - The core has a layout of its own for such a day (`rest`).
  - The chart's points are made from the ride's recording, at most 120, and kept in memory for
    the latest ride only, so the recording is read once a run; nothing new is stored.
    It is read on a thread of its own, the card keeping the chart's room, since a long ride
    takes a few tenths of a second to read in a debug build.
  - "Ride it again" is the `choose` of the quick starts. It is not offered for a ride recorded
    elsewhere, an FTP test, a workout that the library no longer holds as it was ridden, or a
    road or world that is gone. A race is the race as it is saved now.
  - Where the last ride has a chart it is higher than the week, and the goals stand beside it,
    so in a low window they stay out of the heading then.
  - With a session today, a low window says the goals in the heading where there is a last
    ride, whose chart needs their room.

- 2026-12-29, the agent: the home page with a session, in a tall window.
  - A workout's picture grows to 240 design pixels at most and the block around today no
    further than that asks; from 900 high the quick starts are large and take the rest.
  - The page still stops growing at 1000, so that its pictures keep their shape.
  - A drop outlines the whole day it landed on: on the home page, the calendar and a plan.

- 2026-12-29, the agent: a colour painted on something that stays through a change of theme
  is named by its token, not copied.
  - `TokenRect` takes its colour again when the theme changes; the rules of `UI.rule` and the
    closing question's scrim are such.
  - The coach's drawer and the bar at the foot are made once and had kept the lines of the
    theme they were made in.

- 2026-12-29, engineering, simulated only, no trainer: **short stops on light flywheels: the cause is
  found, and nothing in the program is changed** (issue 89; the same cause as issue 91).
  - An order of his first turns is made for the speed at which it arrives. On 3 to 10 kg the wheel is far
    beyond that by the next order, and what would reckon with it is the flywheel's weight, which is
    often not known although a start has shown it. Two reasons are of the program: a start counts only
    if what he gave is known within a second, and it is known a moment later; and with a small
    chainring a true speed is refused in the first turns, for it is held against the cadence of the
    reading before. The third is a ride that begins as soon as it is opened. Figures in
    `load-safety.md`, "Open".
  - Weighed, and left for the owner: to cure the two. Above 85 W in 5,726 stops of 907,200 for
    7,110, and in no cell of the comparison more often. But nine tenths of the load come later,
    by 0.3 s at most on average of a cell and by up to 11 s in single stops; small orders grow by up to 14 W in
    19 of 2,268 cells; rides on light wheels without a stop change, too; and a usual wheel is taken for a
    lighter one a little more often where a sensor is off. The rule for this piece of work was: never
    worse, in either direction. So it is a trade, not a cure.
  - Weighed and not taken: the weight from how the wheel runs out while he rests. It is known before he goes
    on, and helps where the ride began at once (614 to 411 of 108,000). But it needs what the brake makes
    at most, which is not known of any trainer but one. And one speed that jumps, counted at once: it takes
    away less than a tenth of the blows.
  - Tests: `gears/tests/flywheel/short_stops.rs` holds every later form against today, for the size of an
    order and for the time until the load is there.

- 2026-12-29, owner: the top bar and the bar at the foot are not held to the page's column.
  What stands left in them is at the window's left edge, what stands right at its right edge.
  Engineering, the same day:
  - One margin at each end of both bars, 24 design pixels, on every page. The pages keep
    their columns; the messages over a page's top keep theirs.
  - Where the top bar wraps, what goes to the next line (the page's controls, "Coach",
    "Ride") stays at the right.
  - This replaces what the entry of 2026-12-28 on the width of a page says of the two bars.

- 2026-12-29, owner: the calendar's controls are not in the top bar but in a row of their own
  on top of the calendar.
  Engineering, the same day:
  - The rule for every page: the top bar holds the app's own things (the mark, the pages,
    "Coach", "Ride"); a page's controls are on the page. The bar takes none from a page.
  - The calendar's first row, in its column: the two arrows with "Today" between them
    (the owner's order), then the month. The buttons come first, so that they stay put
    whatever the month's name.
  - Each entry of the menu is as wide whether it is the current one or not, so the bar is
    the same on every page.
  - The row costs about 43 design pixels: in a window 720 high two weeks show whole, as
    before, and less of the third.

- 2026-12-29, the owner: the coach looks at a ride by itself after it is saved, at the cost
  of one answer of the rider's subscription for each ride. On by default, with a setting.
- 2026-12-29, the agent: how a look runs.
  - A turn of the chat like another, one at a time. The rider's message has the priority:
    a look that runs is cut short and made again a minute after his last turn. One ride waits,
    the latest saved. Stop during a look, in its own conversation, ends it for good.
    (Refined the same day: see "how looks hold to what the rider did" below.)
  - Its conversation is marked with the ride. The request the app writes is not kept as a
    message: a line of the app stands in its place.
  - The answer kept with the ride is the longest text between two tool calls, its first
    paragraph, at most 300 characters.
  - Its proposals do not wait, and no change of it is carried out by itself. While it runs,
    one made by another client of the tools does neither: the app does not tell the two apart.
    An approximation. A look takes a proposal into its conversation only if it called a tool
    that proposes.
- 2026-12-29, the agent: the account of the rider goes with a message whenever it differs from
  the one the conversation last had, and today's date with every message.
- 2026-12-29, the agent: the child of Claude Code is started when the pane opens, and told
  nothing until the rider sends. That starting it spends nothing of the subscription is
  unverified with the real program.
- 2026-12-29, the agent: the coach's drawer, from the drawings the owner chose.
  - A proposal says why first and can be answered in words, which declines it with them; the
    card then is one line. "Apply" is the word on every proposal.
  - "Coach", "Earlier" and "Notes" stand in the head, switched as Settings' pages are.
  - Another conversation can be read while the coach answers: nothing is stopped or asked.
    Sending and a new conversation wait until the answer is over.
  - What is typed in an answer is capped at 200 characters, as much as the coach is told of
    it again later.
  - Numbered lists keep the numbers written, and a list holds one level of lists.
- 2026-12-29, the agent: how the drawer and the pages show it.
  - While he works, one line in the thread; the button's waving dots stand for work in any
    conversation, a look included; its single dot for what waits or has come unread in the
    conversation shown.
  - A ride's card offers "Ask about this ride" once the look is made; until then, and after
    a failure, the page keeps what it had.
  - The buttons that ask about a plan or a ride put nothing in the field any more: the page,
    or the ride, goes with the message and decides what is suggested.
  - "New" stands in the head of the conversation alone.

- 2026-12-29, the agent: how looks hold to what the rider did, after an independent try-out.
  A look spends no answer the rider would not expect and says nothing untrue of its state.
  - A look that failed is tried by itself once more, at the next start; then only when the
    rider asks. At a start, a look that is pending and will not be made becomes a failed one.
  - "Within a day" counts from when the ride ended, wherever a look can begin: a ride saved
    later has none. The request to the coach says when the ride ended.
  - Switching looks off, deleting the ride, or deleting the conversation of a look that waits
    or runs gives the look up. A ride that is gone gets no note.
  - In a look the coach only proposes, whatever his freedom.
  - A message of the rider's goes first in every conversation, the look's own too; the look is
    made again after it.
  - Words answering a proposal that nobody waits for are sent as the rider's message in the
    conversation it was made in. Words the coach has not been given any other way go with
    the next message of any conversation, once.
  - The drawer opens by itself on a look's conversation only once the rider has written in it
    or asked about its ride.
  - What the drawer was opened to ask about goes with the next message, whatever page is open.
- 2026-12-29, owner: the coach's settings have their own page under "Settings", "Coach", last
  of the names. General keeps nothing of the coach. It holds how the coach stands, then what
  it may do, then its model and effort, in one card of the same width as General's.
- 2026-12-29, the agent: the interface after the try-out.
  - "Done" after a ride is held at the foot of the window where the page goes on beneath; a
    control that takes the keyboard there is scrolled clear of it, with its ring.
  - A ride's card keeps the room of a usual look while it is written, so nothing moves as it
    arrives. In a race's low window that may push what stands under it below the fold.
  - The button's dots wave only while the coach works. One still dot: a change that waits,
    an answer the coach waits for, or one not read. A look that changed nothing lights none.
  - A look can be written over and has no Stop. An answer in words takes 500 characters.
  - The coach's card stands under "How was it?" in a ride's pop-up.
- 2026-12-29, the agent: the coach tried with the real service, on the demo data.
  - Two tests that only run when asked for (`real_claude`, ignored): a conversation that
    proposes a change which is declined, and a look at a ride. Both passed once, on the
    owner's word for a few real answers: the look took 11 s and six tools, the conversation
    7 s. The date told to the coach was right. That is one run, not a measure.
  - Seen in that run: each tool takes a tenth of a second and the coach then thinks for
    seconds, during which the working line was empty. It now says "Thinking" between two
    tools and before the first word, and is empty only while the answer is being written.
  - Still not verified: that starting the coach when the pane opens spends nothing.
- 2026-12-29, owner: Escape closes or takes back what is open or held: a field being typed in,
  a pop-up, a dialog, the coach's drawer, a question, something carried. It leaves a page only
  where the page shows its way back to its parent, and does what that control does ("‹ Plans",
  the grid's "Done", "‹ Home" before a ride, "Done" after one). On every other page, with
  nothing open, it does nothing. A ride's own Escape is as it was.
- 2026-12-29, the agent: two small things.
  - Devices has no "Esc ×" beside the names; all the pages under "Settings" have the same head.
  - A field's focus ring lies on its own edge, not around it, so a field that has the keyboard
    is as high as the button beside it.
- 2026-12-29, the agent: what a comparison found is asked again before it counts.
  A comparison reads both sides, waits for the platform, and only then notes what it found. An
  answer of the rider's given in between was undone by that: a kept session was withdrawn and
  called "in sync" until the next run sent it, and the answered difference was shown again, where
  a second answer could withdraw what the first had noted or make a proposal. Now:
  - One place, the queue's `still_asked`, says what of a difference is still to be asked, with
    what is known of the session then.
  - The comparison's end holds back only that, and the page is given only that, inside one write
    of the store. An answer falls before that write, and is known to it, or after the page has
    what the write found, and takes its difference off.
  - An answer to a difference that is not open any more does nothing: the rider is told that it
    is not there any more.
  - With nothing said in between, what is sent is as before.
  - A comparison that ends after mirroring was turned off leaves nothing on the page.
  Found by reading and shown in tests; never seen with the real service, and not verified there.
  Three older faults of the same family are open (issue 136): an answer names the session and not
  what was shown of it; the comparison still forgets what is gone on both sides in a write of its
  own; and a newer question can be taken off the page with the answered one.

- 2026-12-29, engineering, simulated only, no trainer, **reviewed independently twice the same day (the next entry)**: **what a
  ride teaches of the trainer's flywheel is reckoned by the times of the readings** (virtual gears; issues 89 and 91). It takes
  the place of the cure that the entry of the same day on short stops left to the owner, which widened two tolerances: that one
  was reviewed independently and dropped, for it worked only where an order comes within half a second of a reading, and took a
  usual wheel for a lighter one three to five times as often with pedals that count whole turns.
  - Every reading counts with the time at which it was heard. A gain of speed over one to eight seconds is held against the most
    that he can have given in that very stretch, wherever the sensors are apart by up to two seconds. So nothing hangs on the
    moment of the second at which the ride works its orders out, nor on how often a trainer tells its speed: one that does so
    twice a second or more taught nothing at all before.
  - A speed is held against the cadence of the moment that it is of, on both sides of it. What can never be true still
    teaches nothing.
  - What the meter cannot have told teaches nothing: a first turn of pedals that count whole ones until it has ended, a turn that
    was never ended, a reading that is missing (but for what a late sensor lets in just beside the gap, which is open). When such a turn is told its energy is known, and a turn may have been
    given up to twice as hard in a part of it as on average. That a meter counts turns it shows itself, by saying 0 W while the
    wheel gains speed; nobody is asked.
  - Above 85 W in 5,379 short stops of 907,200 for 7,110, and in none of the 2,268 cells more often; a usual wheel of 62 kg is told
    the same in all of them, and is taken for a lighter one less often than before with nearly every kind of sensor that tells
    once a second. Not with pedals that count turns and a speed that is told one or two seconds late (72 and 118 of 4,000 rides for 63 and 77), nor with a speed that
    stands still as he goes off; and not where a speed is told four times a second, which taught nothing before.
  - **Not never worse.** An order that is smaller now leaves more for the next one, so single orders are larger: 182 above 85 W
    in 616,000 whole rides, for 677 that are smaller or gone. With pedals that count turns a light wheel is sometimes taken
    for a heavier one than before. The load comes later after a stop on light wheels, by up to 0.6 s on average of a cell.
    Figures in `load-safety.md`, "Open".
  - Weighed and not taken: to pass over all rides with pedals that count turns once a turn is shorter than a second, for of
    several turns between two readings only the last is told. That would be exact, and such pedals would teach next to nothing of
    a light wheel (reasoned, not tried). To take all of a long turn's energy for given at one moment: a usual wheel is hardly ever taken for a lighter one then,
    and light ones for so much heavier that the blows after short stops are 3 % more.
  - Tests: `gears/tests/flywheel/in_time/held.rs` rides the learning of before and that of now side by side, on a stage of the
    independent review; `flywheel.rs` has the sensors at moments and rates of their own.

- 2026-12-29, engineering, **all of it simulated, no trainer, no pedals, no legs**: what two independent reviews of the entry above found, and what
  was made of it. The first gave conditions, one of them in the program; the second looked at the cure and gave conditions for the documents alone. All are met.
  - **What a rider of a light trainer gains** (3 to 20 kg): of the short stops that bring more than 85 W in one order a quarter to over a third are gone, and nearly
    half where the trainer tells its speed several times a second. A start shows what the wheel weighs, whatever its moment and its gear. The largest single orders stay as they were.
  - **What the price is.**
    - The load comes later on a light trainer, by half a second at most on average and by several seconds in single stops.
    - In single rides an order is larger than before: about one ride in 5,000, for five or more in which it is gone. With a power that is told every 1.6 or 2 s 5 of 48,000,
      for 51 gone; the worst on 10 kg, 472 W for 427.
    - A meter that tells less often while the rider turns than while he rests teaches less than before: above 85 W in 110 of 4,000 rides for 91. None is known. Open, issue 91.
    - With every third reading of the power lost, always, it is 100 of 4,000 for 87.
    - On a heavy trainer a power that is told seldom makes a usual wheel seem lighter in some rides (46 to 235 of 4,000; 350 to 1,514 before). Then the load comes later for that ride and
      up to five more, by about half a second on average and 13 s at most. No order is above the one that there would be in the same state with nothing known.
  - **How often a power meter tells it shows by itself.** One that is heard every 1.6 or 2 s missed a reading each time by the rule of 1.5 s for all, so it taught nearly nothing, and
    light wheels had more large orders than before the change: above 85 W in 721 of 48,000 rides for 612. Now it is 571. A reading is missing when it is nearer to two of
    the meter's own times than to one, never within 1.5 s; its own time is the fourth shortest of the last sixteen, and a
    second until it has told four times. And what such a reading tells of is as long as that time. For a meter that tells once a second and loses nothing it changes no figure.
  - Weighed and not taken for it: the median, which half of the readings lost make wrong and not three quarters; the shortest time, which one early reading makes wrong; and to
    ask nobody and take every gap up to 2.5 s for usual, which is what a lost reading looks like. That it is the fourth of sixteen is a choice, and nothing hangs on it: the second look tried the third and the
    fifth, and eight, twelve and twenty times, and the large orders stay within one in a hundred.
  - **Left open, both cost time and are no blow** (issue 91): what was given in a gap can teach if a sensor is late, and 62 kg are taken for a lighter
    wheel more often where a speed is told four times a second. The cure of the first is to begin a stretch two seconds later after a gap and to end it one sooner before one. It follows
    from how late the sensors may be, and takes from light wheels: with one reading in ten lost 4 kg are known in 228 of 300 rides, for 256 without it and 247 before the entry above.
    To leave out only the first of these seconds cures half of it and costs 11 of the 256. The second has no one cause: a meter that shows a tenth too little makes a wheel a
    tenth lighter, and that is seen now; of several turns between two readings one is told; and pedals that tell the mean since a turn began say less of a rising power
    than was given. To leave out a start in which the wheel gained speed before the told turn can have begun was tried as well: next to nothing changes on 62 kg (107
    of 1,000 rides for 109 where it is most) and 4 kg are known in 286 of 300 for 300.
- 2026-12-29, owner: the app uploads rides to Strava itself, when linked.
  - Upload only: nothing is read from Strava beyond what the sign-in and an upload answer.
  - To link, the rider types the two codes of a Strava API application and signs in once. No
    relay and no secret shipped with the app; the application need not be his own.
  - One setting, "Send rides to Strava": ask after each ride (default), always, never. "Who
    sees them": as set on Strava (default), followers, only you.
  - "Send" sends at once, with the title and description the app writes. Without a link the
    upload by hand stays as it was.
  - Nothing from Strava reaches the coach.
  - A ride shows a row for each service, with its state and at most one thing to do. A linked
    rider is not asked a question about Strava.
- 2026-12-29, the agent: how the upload is built.
  - A real target of the sync queue. An upload still being processed is kept by its number and
    asked about later; it is never sent twice. A duplicate counts as sent.
  - The identifier sent with a file is the ride's, without the app's name.
  - No `trainer` flag, which would take the map away; a ride in a world says `VirtualRide`.
  - Secrets are kept as intervals.icu's key is: a file of the data directory that only the
    user can read. It is not encrypted and not in a keyring.
  - Access tokens go in a header. The refresh and revoke requests carry their secrets in the
    body of a form, as the protocol has it; none is ever in an address.
  - A new refresh token is written before the old one is forgotten. One cut cannot be closed:
    if the app dies after Strava has answered and before the file is written, and Strava has
    voided the old token by then, the rider signs in again.
  - Store version 12: a sync state can keep an upload's number, and the Strava setting takes
    a new value.
  - **Not verified against the real service**: the sign-in and its redirect to `localhost`,
    the shape of the tokens and whether refresh tokens change, the upload's answers and its
    duplicate rule, whether `visibility` and `sport_type` are honoured on an upload, the
    answers for a lapsed subscription and for the rate limit, and the address to use in 2027.
- 2026-12-29, owner: one real sign-in and one real upload are allowed, run by hand.
- 2026-12-29, the agent: that run is `crates/coach-app-core/tests/real_strava.rs`, ignored and
  refusing to start without `COACH_REAL_STRAVA=1`, which `./check` unsets. It is beside the app
  rather than the client, as the ride it uploads is recorded and written by the app's own code.
- 2026-12-29, owner: after a ride, the services stand in rows at the foot of the right column:
  intervals.icu, Strava, and the ride as it is kept here ("Local", "Saved") with "Done".
  A rider with a linked account is not asked and has no "Do not publish": not pressing is not
  sending. The Strava account has a card of its own in General, under intervals.icu's.
- 2026-12-29, the agent: the interface of the automatic upload.
  - The rows are one component (`ServiceRows`), in the summary and in a ride's pop-up in the
    calendar. It draws the core's `services` and `local_row`; a row has its offer or its
    page, never both, and its columns do not change with its state. It takes the place of
    the line about intervals.icu, the Strava question and their buttons.
  - The sign-in page is opened by the shell, once for each sign-in, whatever page is up.
  - The Client secret is sent once, and its field is then thrown away for a new one, so that
    undo cannot bring it back.
  - The card is as high as what it holds, so its height changes with the link; nothing
    stands under it in its column. Without a link it also holds the core's setting of whether
    to be asked, which makes that the tallest state.
- 2026-12-29, the agent: seen on the real service. The sign-in's `localhost` address and an
  upload work, with positions and without. A virtual ride keeps the file's climb; one without
  positions shows no profile and no climbed metres. `visibility` sent with an upload is in
  Strava's reference and is ignored by the service: the ride was seen by followers. A second
  request to change it was refused ("Record Not Found").
- 2026-12-29, owner: the setting "Who sees them" is gone, and the card says that this is set
  on Strava: a promise that does not hold does not ship.
- 2026-12-29, owner: positions stay (worlds laid at a real place with them, imported routes
  without), but the words do not name the real place a world is shaped on.
- 2026-12-29, the agent: an independent try-out of the upload found nine faults, against the
  stand-in; each has its test (`tests/strava_tryout.rs`). Cured:
  - Whether a ride goes by "Always" is decided when it is saved. A FIT file made later, by
    hand or at a start, sends nothing.
  - "Never" or "Ask" withdraws whatever waits by the rule, tried or not. One that did arrive
    is answered as a duplicate if it is sent again.
  - Unlinking, or linking another account, puts "Always" back to "Ask after each ride".
  - A wait after a limit is at least a minute, for every platform.
  - A ride counts as sent for the account it went to, known by the athlete's number. What the
    rider marked by hand holds for every account.
  - An upload that Strava has not finished after a day is given up; "Try again" asks about
    the same upload.
  - A rider whom "Unlink" could not tell Strava of is told to remove the app there.
  - Only the answer with this sign-in's `state` ends a sign-in; anything else gets 404.
  - What the token address says of a refusal is not repeated, only its status.
  - Also: a whole next content of `strava.json` is moved into place, closing waits for a
    renewal under way, and a request to the listener has five seconds in all.
- 2026-12-29, the agent: an answer about a difference counts only for what was shown (issue 136).
  - Every difference carries a mark: the first half of a SHA-256 of what kind of question it is
    and of what the other side has, as far as the question is about it (for a session its day,
    name and text there; not the time of day; and whether day or name are others than ours).
    For the sessions told in one, of every one of them. It holds nothing seeded, so the same
    content has the same mark after a restart, and nothing of it is stored.
  - The command gives the mark back. If what is asked by now has another one, nothing is done,
    the rider is told "This changed meanwhile. Look again.", and the page is made again, so
    that it shows what is asked by now, of a session, a figure or a ride alike.
  - For sessions this is judged in the one write of the store that notes the answer, which is
    also the write in which a comparison gives the page what it found. Several sessions
    answered in one are noted in one write. A question is taken off the page only once that
    write has succeeded, so that one that could not be noted is still there to be answered;
    and only the very question that was answered, so that a newer one stays.
  - The mark of "was deleted there" says which entry was deleted: a second deletion is another
    question.
  - A deletion that waits to be sent is not forgotten because the entry's day is over.
  - A comparison forgets nothing by itself. What it found gone or over is forgotten in that
    same write, if it is so then; one deleted here and there whose deletion here is undone
    meanwhile is asked about as deleted there.
  - The interface shows how many differences there are and offers nothing about them yet.
  Shown in tests against stand-in servers; not verified with the real service.
- 2026-12-29, the agent: the box of following opens with "ends on the goal" chosen wherever
  that can be done from this week, and says in one sentence when what is chosen runs past the
  goal's day; nothing is refused.
- 2026-12-29, the agent: a plan file that says the same as a plan here makes nothing, and the
  app says which plan it is. Both are compared as they would be exported, so a plan changed
  since is another one and no migration is needed.
- 2026-12-30, the agent: a command about a device is answered once it is written down (issue 144).
  - The cause: "Use it", a new name and a new use changed the devices in memory and answered; a
    task of its own wrote them to the store a moment later. If the app closed within that
    moment (some 20 ms where it was measured, longer on a busy computer), the write came
    behind the last work and was never done. A rider could so lose a device he had just
    chosen, or its new name or use. A test that failed by chance showed it: the program was
    wrong, not the test.
  - The cure: these commands write the store first, then change the devices in memory, then
    answer. If the write fails, the command says so and nothing has changed. Forgetting a
    device goes in the same order; one that a ride takes in between stays.
  - What a device tells of itself (what it can do, its battery, when it was last there, the
    role it takes by nature) is still written by that task, as it is at the moment of
    writing, so that it takes nothing back that a command has written. If the app closes
    before, it is learned again.
  - The orders to a trainer are the same: the first minute of a workout, a slope and a free
    ride that start right after their devices are chosen is held to what it was before
    (`crates/coach-app-core/tests/first_orders.rs`). In simulation only.
  - A blank name is no name. A device that advertises one is found, shown and used under its
    address, like one that advertises none; that is settled where each transport takes the
    name in. No kind of device is recognised by its name, so no order depends on it. A name of
    the rider's is trimmed; an emptied one gives the device its own back, and one that is too
    long is refused in a sentence.
- 2026-12-30, the agent: what the rider reads of a failure is a plain sentence (issue 145).
  - The sentences are made in one place, `coach-app-core`'s `plain`, from the kind of failure:
    no path of a check, no name of a field or type, no library's words. The errors keep those
    (their `Debug` text and source, a failure's `details`), and the coach's tools still answer
    Claude with the check's own words.
  - A refused file is told by its name, what kind of fault it has and, where it helps, which
    session, workout, step or line; only the first fault is told.
  - A reason a service gave is shown if it is words; one that looks like the output of a check
    (a status, a field and its fault) is "no reason given".
  - Left as they were: the alerts about the trainer's load, which are reviewed text, and what
    the host program says when it cannot start, which no page shows.
- 2026-12-30, the agent: saving a workout that sessions use asks what becomes of them
  (issue 148; the owner decided the question and its two answers from a drawing).
  - A session holds its own copy of its workout, which says which workout it was taken from.
    Sessions are found by that. A ridden one keeps its copy, its entry and what its ride
    says of the plan: none of them is written.
  - Counted, and changed by "Change them too": of a followed plan, the sessions not ridden
    whose day (the calendar's, else the plan's) is today or later; of any other plan, the
    sessions it does not show as ridden; in the calendar, what is not done and is today or
    later, whether a plan's or not. A session in both counts once. A skipped one counts.
    What is past and was not ridden stays as it was.
  - A workout changed for one session alone is no longer the library's: the session is
    neither counted nor changed. Every way of changing a session's copy already says so (a
    written workout names no origin, a chosen one names itself), and tests hold each to it.
    If only the calendar's entry of a plan's session was changed so, both are left.
  - The heading is "Used by 6 sessions of <plan>"; "of 2 plans" for several; without "of"
    when any of them is of no plan. One session is asked about in the singular.
  - A new or duplicated workout, one that was not changed, and one that only past or ridden
    sessions use are saved at once, as before. A title that was the workout's name follows a
    new name. While a session that would change is being ridden, "Change them too" is
    refused, as every change to such a session is.
  - While the box is up, Cancel, Escape, the cross, a click beside the dialog and any edit
    take it away, and nothing is saved.
  - intervals.icu: nothing in the synchronisation changed. A mirrored calendar sends each
    changed session to come as an edit of its event; a copy sends nothing. Shown against
    the stand-in server only.
- 2026-12-30, the agent: a session moved to a day that is over is moved there as well
  (issue 109).
  - A comparison looked only at the days from today on, by the day here, so such a move was
    never sent and the service kept the session on a day to come.
  - A session that was changed here, is on an earlier day by now, and is still there on a day
    to come, is compared and sent like any other: one request that changes its entry. Changed
    there as well, it is asked about, and nothing is sent before the answer.
  - What is past on both sides is left as before: not sent after a move within the past, and
    not deleted when the session is deleted here. Nor is anything made anew for one that is
    gone there, or is there on a day that is over: the day of the entry itself decides.
  - Before the calendar is mirrored, such a move is counted among what goes, and the question
    says "up to": whether the entry is still on a day to come is only known there.
  - A comparison deletes there only what it has seen on a day to come; a session deleted here
    while it was under way waits for the next one.
  - What is being sent to an entry is kept until the answer comes. If only the answer is lost,
    what is there is not put to the rider as a change of his.
  - Shown in tests against stand-in servers; not verified with the real service.
- 2026-12-30, the agent: the simulated rider sets off at whatever moment he starts (issue 115).
  - The fault was the simulated rider's alone; no trainer was told anything wrong. The
    simulation goes on in steps of 50 ms, whenever a sensor tells something or a test looks.
    If he started on a standing wheel 25 ms or less before that, no step was made, the wheel
    still stood and so did the cranks. That the cranks stood was then read as "he rests", and
    he never pushed again. A test whose ride began so saw a rider who stands.
  - The cure: whether he pushes is what he does, and is kept apart from how fast the cranks
    turn, which is what comes of it. He pushes from when he starts until he rests, whatever
    the wheel does. No moment is treated specially, and the clock is not touched.
  - It follows that a rider whom a brake brings to a stand goes on pushing too, and is off
    again when the load is one that he can turn. Before, he stood for good, by the same
    misreading.
  - It changes what the load's tests can see, so every simulated rider of the tests of the
    devices, the session, the app and the host was watched for a moment at which the code of
    before would have taken him for one who rests. No expected value, hash or limit was
    changed. Of 20,631 on a trainer with one gear 26 had one, and none of them at a start: in
    the matrix (`coach-session/tests/legs`), mostly with real gears from 4 up to 12 %, a brake
    that he could not turn had stopped him. They go on now, and an order adds up to 31 W more
    than any did in the same ride before, within the limits that stood. In ten times as many
    scenes it is up to 62 W more, and the same nine break their limits before and after. The
    rides of the other 20,605 are the same.
  - Of 200 long rides 13 changed (the reader below counted 14). One of them (number 142) had
    met the very fault of the issue, at a start. In another (72) the longest time against next to nothing went from 20
    to 36 s; 42 are allowed. The largest single order in a changed one is 408 W, for 222
    before: a hill at the road's own pace with real gears, and a brake that makes 1.3 times
    what it is told. That is no new height: the rider of before had orders of up to 463 W of
    the same kind.
  - It was read independently the same day, in simulation: to land with conditions, all of
    them text and issues, and all met. The reader confirmed the 26 with a count of his own.
    About five of the matrix's 8,295 scenes are not the same twice with one and the same code
    either; he found why (two things that come in the same instant, in `rig.rs`: issue 152).
  - He found, too: with real gears a climb that was taken off a stopped wheel comes back at
    the road's pace and not under the bound (issue 151, the program's, older, open), and two
    small faults of the simulated rider, older (issue 153, open).
- 2026-12-30, the agent: GitHub's Mac job runs the gate in the same parts as Linux's, side
  by side, with one job `macos` that is green only if each part is (issue 160).
  - In one job the whole gate had come to take 72 to 90 minutes on a Mac runner, at a limit
    of 90: since the evening of 29 December every run was cut in its last step, the worlds'
    check, with all before it passed in the runs that were read. Nothing failed; nothing
    was told either, and changes were merged without a finished run on a Mac.
  - A longer limit would have kept one slow job that is read late or not at all. In parts
    a Mac's result is there about when Linux's is.
  - `macos` stays outside the rule on `develop`. What stands is that a red or cut run on a
    Mac is read before a merge.
- 2026-12-30, the agent, on the owner's decision (issue 113): the quality of the worlds decides
  the graphics card. Settings offers "Low", "Medium" and "High"; Low and Medium start on the
  integrated card, High on the dedicated one. There is no setting for the card, and no machine
  is refused High.
  - The engine takes a card by a number at its start, and the numbering is not to be trusted:
    the system can reorder it, and with no number the engine takes the dedicated card. So a
    card is told by what it is. The interface reports the kind and name of the card it runs on;
    the core, which holds the whole rule, remembers for this computer what each number gave and
    has the app started again on another number until the kind fits or every number was tried.
  - The launcher does the starting again, as it is what waits for the interface (a `--demo`
    run removes its data when the interface ends). It knows nothing of the rule: two files of
    the data directory tell it the number to start on and whether to start again. The engine
    cannot restart itself without leaving the launcher behind.
  - Only an interface that has just started is moved, never during a ride. A chain of starts
    is bounded in the core and again in the launcher, whatever the system answers.
  - A change of level that changes the card waits for the next start, and the worlds are drawn
    as before until then: "Applies the next time you open Coach." Without a dedicated card
    High is drawn on the card there is: "No dedicated graphics card found. High may not run
    smoothly." A computer's first "High" shows the first line, its next start finds out.
  - A card that cannot run must not leave an app that cannot be opened, and a window that is
    closed early must not be taken for one. The two are told apart by how the engine ends,
    as measured on a display off screen: status 0 for a quit, also on a number beyond the
    last card; status 1 where no window can be opened (no card that can present to the
    display, no display); no failure where Vulkan cannot be had, as the engine then draws
    with OpenGL, which the core sees by the card's kind.
  - So the launcher goes back to number 0 only after an interface that failed before it told
    its card (not after a quit, a signal from outside, or a `coach-host launch` that never
    became the interface, which has a status of its own, 69), and the number is held against
    the card only if number 0 then comes up. It is tried again when another quality is
    chosen. A crash by a signal (a driver) counts as failing; that was not provoked.
  - With `ENGINE` set, on macOS (the package is for Apple Silicon, one card) and where the
    interface is started without the launcher, nothing is moved.
  - A card added without the others changing their numbers is not noticed until the file of
    what was seen is deleted.
  - No migration: the setting is stored as a word, and has one more.
  - Shown in tests; not yet tried on a computer with two cards.
- 2026-12-30, the agent: the coach's fields wrap and grow, and the drawer can be widened
  (issue 157).
  - A field that takes a sentence to the coach is one component: the message, and the answer
    in words to a proposal. It is a line high at rest, grows to eight lines and then scrolls.
    Enter sends, the keypad's too; Shift+Enter makes a new line; Tab goes on; a blank one is
    not sent. While an input method composes, the keys are left to it. A note keeps its own
    field, where Enter is a new line and "Save" gives it; a sign-in code is one word.
  - In a window so low that eight lines and the suggestions do not fit, it stops growing
    sooner and scrolls.
  - The drawer is made wider by dragging its left edge, from the width it had, which stays
    the default, to two thirds of the window; a double click gives the default back. It
    still lies over the page, whose layout does not change.
  - The width is kept between starts, as a setting of the core's beside the zoom
    (`interface.coach_width`), sent when a drag ends. It is in the units the interface is laid
    out in, which the zoom scales. 0 means none chosen: the width the drawer has by itself
    stays the interface's own, like every other size of its layout. The core refuses what is
    below 0 or above 8000; the interface holds the width to its window and does not write that
    back. The settings screen has no row for it. No migration: settings are stored by key.
  - Shown in the fixtures suite, against the real host with simulated devices, and in
    captures; not seen on a real screen, and no input method or clipboard paste was tried.
- 2026-12-30, the agent: the differences with intervals.icu have one place where they are
  answered (issue 156).
  - While differences wait, the bottom bar says how many ("7 to settle") on every page and
    is pressed to open their list; "in sync" is not said then. The settings' count opens the
    same list.
  - A row: the name and what happened, how it is here and how it is there, and each answer
    under the side it keeps; none is chosen beforehand. What deletes or replaces something on
    the service asks once more in the row. A refusal is said in the row. An answered row
    stays, saying what was done, until the list is closed. What is taken over is a proposal,
    applied or declined in the row.
  - A figure and a ride that is only there can be left as they are ("Leave it"). That is
    kept in the store (migration 13), with what was there then; it is asked about again once
    that is something else there.
  - Rides that cannot be read from there are told under the list and are not counted.
  - A planned session that differs has a mark on its card in the Calendar, which opens the
    list at its row; its pop-up says it in a line. Nothing is answered in the Calendar.
  - What is sent to the service, and when, is unchanged.
  - After an independent read the same day:
    - A question is of what was asked: it keeps the answer offered then, and is taken back
      once the row is told otherwise or goes. "Cancel" stands where the pressed button was,
      as large, and the yes in the other side's column, so a double click answers nothing.
      After a press the dialog stays where it is and no row gets lower.
    - Every row has the same three columns at every zoom: a button whose words do not fit
      wraps them. The title and the cross stay above the list, which scrolls.
    - The question before ours replaces theirs names all of it: day, name and steps.
    - An answered row says so only while what was answered is still what is asked; one
      that is asked once more, as after a refused deletion, can be answered again. A row
      that goes without an answer says "Not asked any more."
    - "Apply" stands in a row only if it would do what the row shows now.
    - What the service refused is still told while differences wait: under the list and in
      the settings' line. What has a row is told by it and not counted as well.
- 2026-12-30, the agent: a menu of one entry is a button (issue 163).
  - A thing on which only one action is ever offered has that action's own button, not a "…"
    that opens a menu of one: an icon where the action has an obvious one (deleting: a bin),
    its word otherwise. A thing that can offer several in some states keeps its menu.
  - Applied to the coach's earlier conversations: a row's bin, where the "…" was, asks the
    same question at once, so deleting takes two clicks. While the coach is answering in a
    conversation its bin is disabled and says why.
  - The other "…" menus (a note, a workout, a plan, a week of the grid, a step of the workout
    editor) offer two entries or more and are unchanged.
  - The bin is drawn by the interface, in the quiet colour, and in the colour of taking away
    under the pointer and with the keyboard.
  - Shown in the fixtures suite and in captures; not seen on a real screen.
- 2026-12-30, the agent: the differences with intervals.icu are chosen first and settled
  together. This replaces, of the entry for issue 156, the buttons under each side, the
  question asked in a row, the proposal applied in the row and the answered row that stays.
  - A row shows the two values. Pressing one chooses it, pressing it again takes that back.
    Where the choice does not leave both sides the same, or deletes something, a few words
    under the value say so, always.
  - At the foot one line says what the choices come to, beside "Settle N". Nothing is written
    before it is pressed. Settling is the rider's consent: what is taken over changes at
    once, and can be undone like any change. It is refused while the session is ridden.
  - Choices are not kept: closing the list forgets them, and a choice is dropped, and its
    row says so, once the question is another.
  - Settled rows leave the list; a refused one stays with why. The dialog keeps its size
    while rows are left, so the button does not move. A session that was both moved and
    rewritten there comes back as a row for its text, as before.
  - After a change here that has not been compared with the service yet, the state is not
    called "in sync".
  - Shown in the fixtures suite and in captures; not seen on a real screen.
- 2026-12-30, the agent: files are imported from the Calendar too, and by dropping them on
  the window.
  - "Import…" stands in the Calendar's heading row, ending where Sunday's column does.
  - Files dropped on any page are imported as by that button; not during a ride or while the
    core is away. Where the page does not list what came in, the bottom bar says it.
  - No overlay shows while files hover: the engine (Godot 4.7) tells of a drop only, not of
    files being held over the window.
  - The buttons at the head of the Calendar, Workouts and Plans have one height, the slim one.
  - The drop itself was not tried from a file manager.
- 2026-12-30, the agent: of a planned session's entry at intervals.icu the kind and, where
  its text has no steps, the length are read like the day and the name (issue 141). With
  steps the service works the length out from them, so it is nobody's there.
  - A change of either is a difference: nothing replaces it before the rider has said so.
  - Taking theirs takes the length into the session. A session has no kind of its own, so a
    kind that is taken over stays on the entry and is not set again; keeping ours makes the
    entry a workout.
  - A replacement the service refuses for good is a row again, and is counted as refused.
  - Not tried against the real service: how it marks the steps of an entry, and whether it
    takes an empty length.
- 2026-12-30, the agent: "sending" lasts from a change of the calendar until a comparison
  that began after it has ended and noted what goes; a change during a comparison waits for
  the next one. What cannot be compared says so instead.
- 2026-12-30, the agent, on the owner's choice of the drawing: a ride from a file and the
  session it was (issue 165).
  - The app never links by itself. It asks, in a small card at the bottom right of any page
    but a ride's, where the day leaves no doubt: one session still to do, one ride from a file
    that is no session's. Several such days are asked about at once, a tick each.
  - "No", or an unticked row, is kept with the ride (migration 14). The cross only closes the
    question until the app is started again, and is not kept.
  - The question is a state of the core, made from the store; the interface words nothing.
  - By hand a ride from a file is dragged onto any session still to do that is on screen.
    Linking and parting are for such rides only: one the app recorded is what it was ridden
    as, and nothing about it changes.
  - Of several links asked for at once, those that have become impossible are left out and
    named; the rest are made.
  - A session parted from its ride after its plan was stopped or deleted leaves the
    calendar, as it would have gone had there been no link. A session of
    another day moves to the ride's, and goes back where it was if the two are parted, the
    link is undone or the ride is deleted.
  - A linked ride goes by the session's name wherever it is read, and when it is sent by
    hand, unless the rider named it; what the file
    called it is told in the pop-up, where the one button that parts them is. Parting also
    counts as "No", and is taken back by dragging.
  - The coach may propose a link and never makes one, whatever he may change by himself.
  - Nothing is written to intervals.icu by linking, parting or undoing: a done session stays
    there as it was and a ride from a file is not sent. Shown with the stand-in service only.
  - After-ride looks of the coach stay for rides the app recorded.
- 2026-12-30, the agent: a ramp test of a rider with no FTP is ridden by a stand-in that
  judges nothing (issue 164).
  - The stand-in (200 W, of which the workout's percentages are taken) gives the watts and
    with them the orders, unchanged. The session is told that it is not the rider's: no
    zones, no load, no intensity, no efforts, and none in the journal (`ftp_w` 0, of the
    athlete and of the workout) or in the ride's file.
  - The page says the watts it begins with and no load; the ride screen draws the workout's
    shape without zones and without shares of FTP.
  - A ride recorded before keeps what it was recorded with. No migration.
- 2026-12-30, the agent: with no Claude Code on the computer, the app says so once, in the
  coach's pane, and promises nothing elsewhere (issue 164): the home and Plans pages lead
  with what works, and a button that asks the coach is off and says why. A look at a ride
  that could not be made says why, and that it was tried again.
- 2026-12-30, the agent: a ramp test stopped before three whole minutes of the ramp, after
  its warm-up, gives no result and proposes no FTP (issue 164). The 20-minute test already
  gave none unless its twenty minutes were ridden.
- 2026-12-30, the agent: a ride with a world is started only once the world is built
  (issue 164). The waiting is the interface's, before it asks the core to start: the core
  knows nothing of it, so no ride waits for a window, and the trainer is told nothing that
  it was not told before, only later. Going back starts nothing; a world that cannot be
  built does not hold the ride up.
- 2026-12-30, the agent: with the pedals chosen and no power meter, the pages say that the
  trainer's power counts for now; the choice stays the rider's (issue 164).
- 2026-12-31, the agent: the wait for a world is a screen of its own for every ride with one
  (free ride, race, workout, test): the world's picture, centred and not stretched over the
  window (the cards' pictures are too small for that), the ride's name, the world's, a slim
  bar and "Back". One wording, "Loading the world": the screen cannot know whether the world
  is built or only read. An interrupted ride that is carried on does not pass through it.
- 2026-12-31, the agent: a refusal of a figure that has a field is shown at the field and not
  also as a message that follows the rider to other pages.
- 2026-12-31, the agent: what is shown of the devices has one publisher: the queue of
  commands (`work` in `coach-app-core/src/app.rs`), which does one thing after the other. The
  devices, the preparation, the home page, the interrupted rides and what a search finds are
  shown from there only, so an older look at the hub never lands on a newer one, and no lock
  is needed for it. The watcher of the hub, a search and a start that is refused queue a job;
  any number of changes need one job, which looks when it runs.
- 2026-12-31, the agent: nothing that shares its threads with a ride waits on them. The host
  has two such threads for all tasks, and two that waited for a slow page stopped the ride's
  control loop for as long. A task reads or writes no store and no file on its own thread and
  takes no lock that is held over one: it queues a job or uses a thread that may wait. What
  does not keep to this yet is not of this change and is to be cured by itself.
- 2026-12-31, the agent: on the loading screen "Back" is off from the moment the core is
  asked to start. The ride comes then in any case, and is ended like any other; a start that
  is called off half way would have to give the trainer back for a moment nobody notices.
- 2026-12-31, the agent: leaving the Devices page always ends the search, shown or not: a
  search is begun and shown by the queue of commands, which may still be at something else.
  The same order makes the end win.
- 2026-12-31, the agent: while the start of a ride in a world is asked and not answered, the
  loading screen says "Starting…" where it said how to set off.
- 2026-12-31, the agent: a thread of our own (the journal's) is waited for through
  `spawn_blocking`, never by a task alone. Otherwise the runtime sees nothing at work, and the
  paused clock of a test runs on for as long as the disk takes: rides were saved minutes after
  they had ended.
- 2026-12-31, the agent: the long run of the whole app (`godot/soak.sh`, `docs/soak-run.md`)
  is a tool beside the gate, not part of it. It drives the interface with the means of the
  real tests and kills and measures the programs from outside; the program has no hook for
  it. The one thing added: `coach-host` takes the address of a stand-in for intervals.icu
  from `COACH_INTERVALS_SERVER`, with simulated devices and on this machine only.
- 2026-12-31, the agent: what the first long run showed (`docs/soak-run.md`).
  - Skipping the last step of a workout completes it, and the ride is saved at once, as when
    the last step runs out. The line of keys said "N next step" there too; it now says what
    the core offers: "N skip to the end".
  - The file made ready for an upload to Strava by hand is the rider's from then on. It goes
    to his folder for downloads, or to `for-strava` in the data directory with simulated
    devices and where the system names none. The app never clears either: it cannot know when
    he has uploaded it.
  - Worlds are made ahead at the quality that is chosen. They were always made at "Medium",
    and the cache keeps one file for a world: each opening of the app replaced the file that a
    ride at "Low" had made, and the next ride at "Low" built its world again.
  - A leak in the interface is looked for over data that does not change (the action `rounds`).
    What grows at rest over hours is judged without the open conversation with the coach.
- 2026-12-31, owner: a skip past the last step asks first, as "End ride" does. The agent:
  - It is the same question in the same place, for the key and for the button, on both ride
    screens. "Save ride" sends the skip as before, so the workout counts as completed.
  - The core says that this skip ends the ride (`ride_setup.ride.skip_ends_ride`); the
    interface does not work it out. Nothing of what a trainer is told has changed.
  - The ride goes on while it is asked. If the last step runs out meanwhile, the question goes
    and the ride ends as it would have.
  - A skip in the first second of a step is refused by the core as before; on the last step
    the question may open in it, and what is refused is then the answer.
- 2026-12-31, the agent: a ride hears its rider from its first moment (issue 172). What it was
  started as is written beside the journal when that is made, before the ride's loop runs,
  and no longer by the queue of commands afterwards. So no ride is on without it, and nothing
  waits for it. A command goes from whoever gives it straight to the ride; the task that
  shows the ride only answers for it. What is asked between "Start" and the ride's being
  there is kept and told to it at once, in order: a pause is refused, for there is nothing to
  pause; an end or a discard makes it a ride that never began, of which nothing is kept and
  of which the trainer hears nothing.
- 2026-12-31, the agent: a ride has a thread of its own (issue 172), with the devices and
  nothing else on it: the ride's loop, the orders and their answers, the readings, the
  Bluetooth connection, the release. Before, two calls that blocked anywhere in the app held all
  of that up, and with it the rider's pause. More threads for all were no cure, for as many
  calls stop them; a loop outside the async runtime would have been safe from the app and still
  waited for Bluetooth, which lives in it. The place is given with the app's options, so tests
  keep one runtime and one clock. The host's clients and signals have a thread of their own too: a pause
  pressed on the screen, and a stop of the host, reach the ride while the app's threads stand
  still. What the screen shows is not protected: it waits then. At the app's end the ride is told
  first, before anything is waited for, and no other begins.
  - What waits is never done on that thread. After its independent review the connection to the
    system's Bluetooth service is made off it, and only once that service answers. Letting go
    of the thread at the end of the program waits some seconds at most.
- 2026-12-31, the agent: the coach's tools read the store on threads that may wait, as
  everything else does (issue 172), and a debug build fails where a task calls the store
  on a thread that others share. The store asks the runtime itself where it is: there is no
  mark to set, and none to forget. A shipped build does not look. A tool that dies of a defect
  is answered as failed; before, the coach waited for it for good.
- 2026-12-31, the agent: what nothing used is removed, as much in the program as around it:
  crates a package named and did not use, traits, functions, commands, state and offers that
  no screen and no tool of the coach reached, leftovers of the earlier front end, and dead
  files of the worlds and of the interface. The command line lost `coach rides`,
  `coach export` and `coach recover`: the app lists rides, makes their files by itself and
  offers to save an interrupted one. Nothing a rider meets and no order to a trainer changes.
- 2026-12-31, the agent: a send to a platform that the app's own data stops (the store, a
  ride's file or recording that is there and cannot be read) does not count as an attempt: it
  is tried again a minute later and is never given up, and it does not stop what else waits
  for longer than the fault does. A ride whose file does not exist is given up, and the
  reason says so.
- 2026-12-31, the agent: what an attempt to send met is kept by its kind (migration 15), not
  as a sentence; the words are chosen where it is shown. What was kept as free text before is
  "earlier".
- 2026-12-31, the agent: a ride that was a session, recorded by the app or taken in from a
  file, goes by one name everywhere, what is sent to a platform included: the rider's own
  name for it, or else the session's. Rides already sent are not sent again.
- Owner, 31.12: the rider's figures on intervals.icu are taken once, at a press ("Take from
  intervals.icu" on Settings > Rider); from then on the app is the source of truth.
- 2026-12-31, the agent: so a comparison with the service no longer reads the figures: they
  are no longer a difference to settle, and a later change there is not proposed by itself.
  The press makes the same proposal as before; that nothing differs is said in a notice.
- 2026-12-31, the agent: the routes that turned up in the watched folder are offered in the
  route picker without a world, as a line in the dialog's title row and a list over it.
- 2026-12-31, the agent: the ride's zone bar starts from the setting; a click switches it for
  that ride alone.
- Owner, 31.12: a saved ride can be renamed and deleted in the app.
- 2026-12-31, the agent: both are under "…" in the ride's pop-up; where the core offers only
  one, it is a button. Delete asks first, and the question says which copies stay (on
  intervals.icu, on Strava): deleting here deletes nothing there. An empty name gives the
  ride its session's name again.
- 2026-12-31, the agent: the past ride's pop-up shows the figures it shows by the core's
  names, in the core's order; what was not measured is left out, no longer a dash.
- 2026-12-31, the agent: the list of trainers that are owed a release is put aside at the start
  only if it was read and makes no sense. One that cannot be read stays for the next start, and
  gives way only to a new list that is written already.
- 2026-12-31, the agent: a line for the log that cannot be written is given up, wherever a ride
  may depend on it: the log is on the disk that the ride is recorded on. That the ride is not
  recorded is told before the log is tried.
- 2026-12-31, the agent: a ride that was deleted here counts neither as waiting for a service
  nor as refused by it. What is known of it stays, so that no comparison offers it back.
- 2026-12-31, the agent: the fitness is shown in three places, all told by the core: a card
  on the home page in the place of the last ride's (which is gone; its "Ride it again" is now
  offered in the pop-up of any ride that can be ridden again),
  a line at the left of the calendar's heading, and a chart over either of them. The zones of
  form are one table (`FORM_ZONES` in `coach-core`), and whatever words form reads it: the
  card, the line, the chart and the coach's tools. A form on a limit is in the zone nearer to
  zero, and the figure as it is shown decides.
- 2026-12-31, the agent: a week's load is one function, for the home page's week, the
  calendar's week column and the coach: what was ridden and what is still planned, apart, of
  all followed plans together.
- 2026-12-31, the agent: what lies ahead is the same averages run over the load that each
  planned session's card estimates, with no second rule. It is drawn only with a followed
  plan and says what it takes for granted: the plan ridden as written, today's FTP, no ride
  outside it, several plans added up, and sessions without an estimate counted as none and
  told. It ends the evening before the furthest goal, whose load nobody knows, or with the
  last session.
- 2026-12-31, the agent: a period of the chart shows at most its own length ahead of today,
  so that what was ridden is not squeezed by what is planned. The length is the period's by
  its name, not that of the history there is: who began a few days ago still sees where a
  plan takes him. A goal is marked only where it lies inside what is shown.
- 2026-12-31, the agent: the interface reads the host's address file once, and takes whatever
  is not a whole address as no host yet, with no engine error: a host removes it at any moment.
- 2026-12-31, the agent: the question before deleting a ride is one short sentence, and under
  it one line about a copy only where a copy is there.
- 2026-12-31, the agent: a ride whose file is missing or cannot be used was never handed to a
  service. It is told as "Not sent" with the reason, and is not counted as refused.
- 2026-12-31, the agent: the line over the routes found in the folder counts what the list
  under it shows, and says "new" only when all of them are.
- Owner, 31.12: the rider can see his heart-rate zones.
- 2026-12-31, the agent: Settings > Rider shows the power zones and the heart-rate zones one
  under the other. They are shown only; where the heart rate they rest on is not set, one line
  says which to set.
- 2026-12-31, the agent: the question before deleting a ride that was a planned session says
  that the session is to do again, unless the session goes with the ride.
- 2026-12-31, the agent: what is made ahead of a world is what a ride would read at the
  quality in force; a build for a quality that is no longer chosen is given up.
- 2027-01-01, the agent: why nothing goes to intervals.icu or Strava for now (the key or link
  refused, no connection, the limit, a server with a fault, the subscription ended) is a fact
  of the service. Its queue keeps it once, in memory, until the service answers again, and
  Settings and every ride that waits say it from there. It is not stored with the rides: a run
  ends at the first ride it holds for, and the others, never tried, said "Sending…". A ride
  refused for a reason of its own keeps its own words. Nothing of what is sent or stored
  changes. New: Strava's card in Settings also says why rides wait without a connection, at the
  limit and with a fault of the server, in the words that intervals.icu's card has.
- 2026-12-31, the agent: a client of the Agent Client Protocol in `coach-chat` (`acp/`), so that
  the coach can be an agent of any vendor. Nothing in the app uses it yet and nothing a rider
  meets changes.
  - The protocol is the official crate, `agent-client-protocol` 5.10.0 (Apache-2.0), without
    its features: started by `process`, an agent would run on a second executor (`async-io`).
    The app starts the program itself with tokio and gives the crate its lines. None of the
    crate's types leaves the module, for its major versions come often.
  - JSON maps keep the order they were made in, everywhere: `preserve_order` of `serde_json`
    is on in the workspace's own dependency. The crate asks for it, and cargo gives a feature
    to all that is built together; left to that, a package would sort the names of a map when
    built alone and not in the app, and a test could pass alone and fail in the gate. Nothing
    may depend on names being sorted. What is hashed, or stored to be compared later, is made
    of a text whose names are sorted on purpose (`coach-sync/src/hash.rs`): the marks of the
    differences with intervals.icu, and what was agreed on for each session sent there. Tests
    hold both to the values that were stored before. The examples and recordings that tests
    write are sorted by the tests.
  - One task owns the agent; nothing takes a lock. What hears the agent only puts it into a
    queue; the end of a turn comes through that queue too, behind what was said before it; the
    queue is kept short by not reading on; the task waits for all that can happen at once. A
    turn that is cancelled is waited for, else the agent is killed, with every process it
    started.
  - Leave is given for the app's own tools, once for each call and never for always; for
    anything else it is refused and the turn goes on. No files and no terminal are offered.
    The server's secret goes over the pipe, never into an argument, a variable or a file.
  - Whose tool a call is of is decided by one rule, for leave and for what is shown (2027-01-01,
    after an independent read): it is the app's only while every name it has ever carried, in
    every field that is read, is that of the same one tool of ours; else it is another's for
    good. A title is no name. Leave is given in the session of the turn only. The rule is
    written out at the top of `acp/mod.rs`.
  - A conversation is given up only where the agent says that it is not there or cannot take it
    up, or dies of it twice; what may pass is told and the conversation stays. An agent that is
    told its instructions in a message is told them until such a message was answered, and its
    session is kept only from then on. Its death is seen though a process of its own holds its
    output open, and one that asks without reading the answers is ended.
  - The tests' agent is a script in the tree that speaks the protocol. Its shapes are the
    schema's; no real agent has been run with this client (unverified).
- 2027-01-01, the agent: an installer for the coach's agents in `coach-chat` (`install/`),
  used by nothing yet.
  - The app installs only a release it knows the SHA-256 of; the list is part of the app
    (`providers/agents.json`, the agent registry's own form), and no registry is asked at run
    time. Without a hash there is only the link. Claude's can be installed on Linux and a Mac,
    both on x86-64 and arm64. What an archive unpacks to was measured on Linux x86-64 only;
    for the others the room is worked out from an estimate, 2.1 times the archive's size.
  - What stands in an agent's version folder was unpacked whole and has said its version: it
    is tried beside its place and renamed into it afterwards. What a stopped host left is
    removed, never resumed. A second installation of the same agent is refused.
  - Only https, redirects followed one at a time and each looked at; no header but the app's
    name and version, no proxy from the environment. Plain http from this computer exists
    for the tests, behind a cargo feature that only they turn on.
  - A download that brings under 10 kB a second, taken over a minute, is given up as stopped.
    Only a program that may be run is found on the search path.
  - New crates: `tar` and `flate2` (MIT or Apache-2.0), `zip` (MIT). `flate2` is held at 1.1.
- 2027-01-01, the agent: Claude over the Agent Client Protocol at parity with the direct
  adapter, used by nothing until a real trial has passed.
  - What is Claude's own is data in `providers/agents.json` and a few functions the profile
    names; the start check and Claude's sentences are shared by both adapters, so that the
    rider reads the same words whichever way it works.
  - Nothing of a turn is taken before the start check has passed, and the session's name is
    told only then. The check is made once for a child, as today.
  - A model the rider chose that is not offered is an error that says to choose another; the
    usual model or effort that is not offered is left as the agent has it. An effort that is
    not offered is left out.
  - A tool that is not the app's, asked for after a good start, is refused and shown, as for
    every agent; the direct adapter stops there.
  - A sign-in that is given up takes with it what the agent's program started for it.
  - The real shapes are partly guesses (marked in `tests/golden/acp/`).
- 2027-01-01, the agent: what several worlds did alike exists once. In `godot/world/core/`: the
  base world makes a material of a shader, the built things' solid material, the sun's direction
  and the skies' cloud marks; `scatter.gd` holds what scatter rules share, `tiled_terrain.gd`
  the tiled ground of a world with its own land. The two painted-sky worlds share a base world in
  their kit. The checks share one grid of triangles (`tools/built.gd`) and take the road's half
  width from core. Verges, shrubs and other code that only looks alike stays in its world.
- 2027-01-01, the agent: the core tells and takes what a settings page needs of the coach's
  providers, as a card for each (`docs/protocol.md`). The coach still runs on the direct
  adapter.
  - Every word of a card is made in the core; it holds no path and no text of an error.
  - The chosen provider is the setting `coach.provider`, without a migration. It is not a row
    of the settings screen.
  - A provider that is not ready does not replace the one that answers.
  - One installation at a time. It belongs to the host, not to the chat.
  - A program of the rider's that does not say its version is passed over for the app's copy,
    and the card says nothing of it. A program being asked its version is ended when the host
    ends.
  - Where an agent keeps its settings and sign-in is not decided by the owner; until it is,
    it is where the rider's own Claude Code keeps them.
- 2027-01-01, the owner, the coach's model: "Default" (nothing chosen) is whatever the agent
  itself picks. The app asks for no model, over the direct link too, which until now asked for
  Sonnet. What that takes from the rider's allowance is then the agent's choice. A stored
  choice stays a choice.
  - The settings page says "Default", and "Default (…)" with the agent's own name for its model
    once the agent has told it.
  - A chosen model is matched by the agent's own identifier or name, never by likeness, so no
    variant that was not named is picked. One that the agent does not offer leaves the agent's
    own default, and he is told once, in the quiet line over the answer, with the model the
    agent says it uses. Never a refusal.
  - A coach's profile may still name a default of its own; none does. A conversation keeps the
    model chosen for it when it is taken up. So where the rider goes back to "Default" while
    the app runs, the agent is asked for the model it picked for a new session, or, where none
    was seen, for its own entry for the default (which can be another model). After the app is
    started again nothing is asked, and such a conversation keeps the chosen model.
- 2027-01-01, the owner: an agent that the app drives keeps its settings and sign-in in the
  app's data folder (`coach/agents/<id>/settings`), not with the rider's own Claude Code.
  - The agent, its sign-in, its status look and its version question are all told so by the
    variable its vendor documents (`CLAUDE_CONFIG_DIR`, a field of the profile), and run in an
    empty folder beside it. The rider's own value of that variable does not go on to them.
    `HOME` is left as it is: the system's keychain, certificates and proxies are found there.
  - The folder is for the rider alone (0700), outside the installed versions: a new version
    keeps the sign-in, and no installation or tidying touches it.
  - So he signs the app's agent in once, and the conversations of one are not the other's.
  - The direct link is unchanged, until it is removed.
  - Unverified: on a Mac the vendor's program keeps its sign-in in the system's keychain, so
    the app's copy may share the rider's own sign-in there. Whether anything is still written
    to the home folder is not checked either.
- 2027-01-01, the agent: nothing waits inside the chat's loop. A program is looked for and
  asked how it stands beside it, so that a cancel and the host's end are heard at once; they
  end those programs with what they started. A message sent before the first look has ended
  waits for it. A program that is only looked at is let end by itself, as it may be writing the
  rider's files.
- 2027-01-01, the agent: a tool that is not the app's is named as another's wherever it is
  shown ("Using another tool: …"). The turn goes on, as decided for every agent.
- 2027-01-01, the agent: the two ride screens share their parts, and the plain one has the
  function of the one over a world, in its own look (the owner decided both stay).
  - Shared: the power display, the zone bar, the workout's profile with the ridden power,
    the buttons that come with the mouse (Pause, End, intensity, Back, +1 min, Skip), the
    step's progress, the three steps to come, the next step's card and the keys.
  - On the plain screen the buttons are one row that fades in and out in a band reserved
    between the profile and the figures: they cover nothing and nothing moves. A slope the
    trainer holds is told once there, in the bottom row, and not at all without a road.
  - The plain screen's head is taller (136 design units, before 112) to hold the three steps.
  - Its profile is drawn by the same part as over a world, in the theme's colours: on a
    workout with short steps it now shows a window with the whole above it, and the
    position mark moves with each report of the core instead of gliding between two.
  - A ride button pressed with the mouse does not keep the keyboard: Enter and Space never
    repeat a click. No ride button is there while anything is asked of the rider (the end, a
    skip that ends the ride, a discard, the window's close) or while the ride waits under a
    prompt. In a narrow window the buttons' key boxes go first, then "Skip to ..." reads
    "Skip".
  - Over a world, decided by the owner: the planned length follows the time ridden ("17:20
    of 1 h 05"), and a measured temperature is the last line of the heart-rate card, which is
    taller by that line only while there is one. The workout's title is not shown there.
  - A gradient is drawn from the core's words of the road on both screens, and no figure that
    rounds to nothing is written with a minus.
- 2027-01-01, the agent: the list of trainers that are owed a release is replaced in one atomic
  step (written beside, synced, renamed over it), so that a death at any moment leaves the old
  list or the new one (issue 190). The rule is asymmetric. A write that adds a debt syncs the
  file and the folder, and the taking waits for it: a lost debt is a trainer not released. A
  write that only strikes one out does not sync the folder and holds no lock over a sync, so that
  no taking waits for one: a debt that comes back is one release too many, which only makes a
  load smaller. No failure to sync a folder or to keep an unread list aside stops the new list
  (second name, else copy, else rename, else written over): a debt that is certain is worth more
  than a list nobody could read. What a death has left beside the list is removed when a hub is
  made, not by whoever only reads the list, who could be reading while another writes.
- 2027-01-01, the agent: the library's release 0.9.2 of `bluez-async` cures the wait of the
  ride's thread while a connection to the Bluetooth service is made (issue 181), so the app's
  stand-in, asking the bus first, is removed and with it `coach-devices`' own use of D-Bus. The
  connection is still made on a thread that may wait. A dropped session now closes its
  connection to the bus; nothing in the app counted on it staying open (by reading, and
  `ble_sessions.rs`). Tried with the tests' stand-in bus only, never with a real adapter or a
  real bus that falls silent.
- 2027-01-01, the agent, after the trial of Claude's agent:
  - The agent has no tools but the app's; it is also put in the mode that asks, whatever the
    account starts a session in. A session that cannot be put in it is not talked in.
  - A path with `@` in anything sent stays text, over both ways: no file is put into a
    conversation by what a title, a note or the rider says.
  - The models a card offers are those the agent says it has, after "Default"; its own entry
    for the default is left out. The setting takes a model's identifier.
  - The agent's sign-in opens the browser itself, and the rider is never asked to paste a code.
  - Unverified: the direct link with `@`, a browser that does not open, and another account's
    modes and models.
- 2027-01-01, the agent: Settings > Coach is the chosen provider's card beside what the coach
  may do, as the owner chose it from drawings.
  - The card's words, status and one action are the core's; the page composes none. For it the
    core also tells whose sign-in is used, the page's headings, and offers a ready coach
    "Look again"; a ready one says "Ready".
  - The model and the effort are chosen on the card, and no longer have rows of their own. The
    coach's drawer reads the same card where something keeps the coach away.
  - The page has no button that opens the coach: the top bar's does.
  - The button of "more" draws its three dots, and a cross that closes or dismisses is drawn
    too, everywhere, so that they stand on the row's middle line.
  - While there is one coach its name stands where the list of coaches would be.
  - A card's sentence is one short sentence that names no button. The same sentences are read
    in the conversation, where the button is beside them.
  - No room is kept on the card for what is not there: a status with a button has its line,
    one without has none. A download keeps one line from its start to its end. (The owner's
    rule: what comes and goes repeatedly keeps its room; what appears once may move.)
  - The page is made once and drawn in place as the card is told again: a control is replaced
    only when it becomes another kind of thing, so a press in flight is never lost.
  - A list or a radio shows as chosen only what the core says is chosen, everywhere in the app.
  - A place that a click left on a button is not given to the deed the button becomes; one the
    keyboard took is.
- 2027-01-01, the agent, after an independent read of Claude's agent over the protocol:
  - A session that has none of a conversation is told what was said in it, from the store: the
    last messages, at most 8,000 characters and 3,000 of one, the oldest left out first, each
    marked with who said it, proposals and their answers as one line each. It is a record in the
    context block, not a request.
  - What the rider stops before it reaches the coach is not taken for told: the next message
    carries it. It is kept while the app runs.
  - A session is not given up at the first "not found", which the adapter also says of a Claude
    Code that ended as it started: a second child is asked.
  - The app's copy of an agent is asked both its programs' versions whenever it is looked for.
    One that fails is offered to be installed anew, and an installation is synced to the disk
    before it takes its place.
  - The mode the app chose is part of the start check, and leaving it stops the turn.
  - The agent and its sign-in get no `CLAUDE*` or `ANTHROPIC*` variable of the rider's.
  - A card offers "Sign out" for an account the app keeps, and only then.
  - Deleting a conversation asks the agent to delete its session, as best it can.
  - The agent compacts nothing by its own accord. What it started has three seconds to end by
    itself when it is ended, then the group is killed.
  - Unverified against the real agent: that it honours the setting of the compaction, that
    `session/delete` and `auth logout` do what they say, and that Claude Code writes its last
    within that time.
- 2027-01-01, the agent, on the commands of Claude's agent:
  - The rider's words are only words there too. The app neither shows nor uses the agent's
    list of commands.
  - What is sent begins with the app's context, or says first that the rider said it: the
    adapter reads a command only at the beginning. Claude Code is also told to take nothing
    sent to it for typed (`verbatimPrompts`): no command, no `@` file, no keyword.
  - The adapter runs `/remote-control` and `/plugin` itself, whatever that setting: the first
    line is what holds them off. A new version of the adapter is read for this again.
- 2027-01-01, the agent, after a second look at those cures:
  - Only a message that the rider stopped is carried to the next one: one that failed he sees
    fail and sends himself. The same words said again with no answer between are told once.
  - The chat ends in four seconds at the most, of the host's five, whatever an agent does.
  - An example card of an installable agent says what that agent's entry says.
- 2027-01-01, the agent: how a coach stands is asked of the one that is named, not of whichever
  is chosen by the time it is asked. A gate test that hung by chance (`providers_read.rs`, a
  coach chosen in the middle of an answer) was the program's fault. The rider chose another
  coach, went back before that one's program was found, and chose it again: the find, taken
  while the first was the chosen one, had the first asked and the other noted as being asked.
  No answer ever ended that, so the other was never asked, its card stayed at "Looking for
  ..." and it never took over until the app was started again. No released app offers a second
  coach yet. `cards.rs` holds the look back to meet it each time. The test that failed now
  says at which step nothing more came, and what came before.
  The same day, the next case: which coach answers changed only as a step of the chat's loop
  ended, so what ended and began again within one step stayed with the coach the rider had
  left. That was a message that cuts a look at a ride, one that waits for the chat's start,
  and, by way of a question asked of the former coach, a look that falls due. The hand-over is
  now one function, and whatever begins with a coach passes through it. A turn that runs is
  let end by the coach who began it; a sign-in of the coach left is over with the choice, not
  when its program has ended. A look that is cut is made again later, as before, now by the
  chosen coach. `choices.rs` forces each order.

## 2027-01-01, the agent: a regeneration without a change of code changes nothing (issue 204)

- What makes identifiers differ is a source the app is built with (`Options::ids`, beside the
  clock). A rider's is random; the recordings count (`counted_ids`). The host names its run from
  it; its secret stays the system's randomness.
- A recording holds, for each tenth of a second of simulated time, what the host had said when it was over
  (the last state of each area, revisions counted in the file), not its messages as they came:
  their order and grouping are up to the threads. The build's name and all but three figures of
  the data's size are written as fixed. `coach-host`'s tests record twice and compare the bytes.
  Every line of a recording is a state the host sent, whole: states may be left out, and only a
  message of nothing but the moving figures and the readings is thinned.
- Found on the way: after a ride had ended the release of the trainer was offered only when a
  device next said something. The devices are now shown at the ride's end. No order to a
  trainer changes.
- 2027-01-01, the agent: rules of the load that were written in more than one place have one
  each, and **every order to a trainer is the same to the bit**.
  - United: the force that a trainer makes of a road, and g (`trainer.rs`, `physics.rs`); the
    gradient as it is ridden (`Course::ridden_gradient`); the light load of 50 W, the low cadence
    of 50 rpm and the two seconds that count after a stall (`rise.rs`); the road's force on the
    simulated bicycle; what speeds a flywheel up; the alert that the load is held back; the five
    seconds after which a sensor is silent.
  - Gone: a rise of their own in the configuration of virtual gears, which nothing set, and rides
    without a road or without a resistance, which only tests could build. The journal's format
    keeps its word for the latter.
  - Shown by a temporary dump, before and after each step: 20,503 simulated rides (virtual and real
    gears, ERG, free steps, both kinds of race) and the tests of the ride machine and the
    session, with every order before it is coded, every load that the simulated trainer had, and a
    digest of all that the resistance knew at each decision; and once 40,770 more, before the
    first step and after the last. With g larger by a thousandth for
    real gears all 1,575 rides with real gears differed and no other.
  - Left apart, for uniting them would change orders: when a trainer is told, the easing at a low
    cadence, and the steps in which a road is told. Nothing was checked on a real trainer.
- 2027-01-02, the agent that read the change above independently: no order differs, in any scene that
  it could build.
  - **For the longest step, the two seconds that count after a stall, the dump above proved
    nothing**: none of its scenes had a decision more than two seconds after the one before, and
    2.1 seconds gave the same dump. The read's own 12,000 rides at random have such stalls: there
    2.1 seconds changed orders in 777 rides, and the code before and after the change gave the same
    orders, to the bit.
  - Each figure that now has one place has a test that says its number.

## 2027-01-02, the agent: a test that lets the app die waits for the whole journal

- A gate test failed by chance (`an_interrupted_ride_is_carried_on_and_ends_as_one`: 27 minutes
  ridden, not 28). It was the test's fault. The journal is written in real time, which the
  simulated time runs ahead of; the copy that stands for a crash was taken as soon as the
  journal was within two seconds of the present, and the test asks for the minute that had just
  ended. It failed 2 times in 120 on `develop`, and every time with the writer held up in those
  two seconds.
- `Bench::crashed` now waits until the ride's journal has everything it was handed
  (`App::is_ride_written`), however long ago or short that is. The copies that the recordings are
  made with waited for a file that had not grown for 0.3 s, which a slow disk can also look like:
  the same cure. Tests that allowed for some seconds or metres lost there allow none now.
- What a rider loses when the app itself dies is what its journal's thread has not written yet:
  as a rule nothing, and while the disk is being waited for what came meanwhile. A power cut
  takes up to five seconds of riding more. The time ridden is then reckoned to the last entry
  written, so it is never more than what is there.
- Open: a disk that takes long for one entry (3 s) is told to the rider, and so is a queue that
  is full (100,000 messages, nearly two hours). One that is a little too slow for every entry is
  not told before that, though the journal falls further and further behind.
- 2027-01-02, the agent: no test writes a program itself; another process writes it
  (`coach-chat/tests/common/programs.rs`). A test of the agent's mode failed once by chance:
  the stand-in had not been started at all ("Text file busy"). The tests of a file share one
  process, and a child that one of them has just begun holds open what another is writing,
  until it is a program of its own. The check of the mode was not at fault, and the app needs
  no retry where it starts a coach: an installation already tries again when it first runs
  what it has unpacked, before the program has its place, and nothing writes that file
  afterwards. What must stop a turn is heard in the order in which the agent says it, before
  the turn's answer, and a turn whose start message has not come counts as not checked: tests
  now force both.
- 2027-01-01, the agent, on the switch of the coach to the app's own agent:
  - The direct link to the rider's Claude Code is removed, and with it the sign-in code that
    only it asked for. Nothing of it is taken over: the coach starts not installed, and what it
    kept in the coach's folder is left there. Earlier conversations are handed to the new coach
    from the store.
  - With no coach installed, a button that asks the coach leads to Settings > Coach instead of
    being off. The drawer, and a look that was not made, link there.
  - A look that found no coach installed or signed in counts as not tried: it is made when
    there is one, within the day it is fresh. A coach that says it is ready and then is not is
    sent a look twice at most.
  - The demo's folder is thrown away, so the demo has no coach unless the agent's program is on
    the `PATH`. Open to the owner.
- 2027-01-02, the agent, on what an independent read of the switch asked:
  - The app's own copy of the agent, installed and running, goes before any program on the
    computer. A `claude-agent-acp` found on the `PATH` is only for where the app's own is not
    installed, as on a system that cannot run the downloaded one. One function says which
    program it is and of which kind (`Installer::find`); the client looks for none by itself.
  - The card of a found program says so, and unless it is ready offers "Install" beside its
    other cure, so that a foreign program of no use never bars the app's own.
  - A look has one conversation: one that is not made after all and is kept, because somebody
    has spoken in it, is where the next try is made.
  - After a second read: "the app's own first" holds for a damaged copy too. One that is
    there and does not run is said to be broken, with "Install", and no found program stands
    in for it. Where the system can no longer run any, that installation fails, removing the
    copies that do not run, and the found one is the coach's after "Look again".
  - What a program says of itself is told of it alone: a status of one the chat has left is
    dropped and the one in its place asked, and all that was said of it goes at the hand-over.
    Within an answer that outlasts an installation the card still shows what is said of the
    program that is answering.
  - A failed installation leaves "Look again" on the card of a found program. A look that
    gives way to a newer ride keeps its conversation, if somebody has spoken in it, and is
    then shown on its ride as not looked at.
- 2027-01-02, the agent, on a test of the coach that failed once by chance:
  - The cause was the test: it read the notes of the stand-in agent while a line was still being
    written, and took the part that was there for a whole one.
  - A test that reads a file which another process is writing takes whole lines only, those that
    have their end (`crates/coach-chat/tests/common/notes.rs`).

- 2027-01-01, the agent: the core of the coach's second way, on a model's API with a key.
  Nothing a rider sees changes; no key is stored yet.
  - One way to a tool, `coach_mcp::Toolbox`, for the MCP server and for the app's own loop.
  - The workspace's HTTP client and TLS (`ureq` with rustls), on a thread for each request;
    no new dependency in what is built. The vendor's Rust library is not used: it would
    bring a second HTTP client.
  - A conversation's history is held in memory only, as the API's own messages, and only
    added to. After a restart the coach is told of it in short, as after a lost session.
  - A request is tried again three times for a busy or failing service or a rate limit,
    after the wait the service names; one over 30 seconds is not sat out. Never for a key, a
    bill or a spend limit, and not once words of the answer were shown.
  - A turn is held to 25 requests, 50 tools, 6 calls that mean nothing, 16,000 tokens an
    answer and 64,000 a turn, 3 minutes of silence and 30 minutes of the model's time. A
    tool's time is not counted and may be an hour, so a proposal can wait for the rider.
  - A change whose outcome is not known is told to the model as unknown, and the same
    change is not run again in that turn.
  - Two kinds of failure are new: a key that is not accepted, and an account without
    credit.
  - No thinking setting and no sampling is sent; effort only where the model takes one.
    Neither the service's fallback to another model nor the early streaming of a tool's
    arguments is asked for.
- 2027-01-01, the agent: the coach with a key after an independent read. Still nothing a
  rider sees changes. This replaces what is said above of a history that is only added to
  and of what a restart tells.
  - Stop closes the request. Each request has an HTTP client of its own, which is shut down
    when the caller lets go: at a stop, another coach, a chat that starts again or a host
    that stops, whether the service is silent, talking or not reading.
  - A conversation is bounded: no request with more than 100,000 tokens of input, by the
    service's count of the last answer and an estimate of what was added since (the
    service's counting call was not taken: one more request each time). The rider reads
    that the conversation has grown long. The figure is a placeholder for the owner.
  - What each request took is told, cache reads and writes apart, also of one that was
    tried again, broke off or was stopped. Every request counts against the turn's caps,
    and once a part of an answer has come there is one further try.
  - A conversation without a history (a restart, another coach) is rebuilt in short: the
    last 20 messages, at most 12,000 characters, as quotes in the app's context block, said
    to be no instructions, with a line that the tools' results are gone.
  - A tool's result is cut at 60,000 characters, with a last line that says so. Words that
    the model declined are taken out of the history; what its tools had done stays. A call
    in an answer that ends for another reason than to have it run is dropped.
  - The HTTP client writes every byte it sends to the log at the level of traces, the key
    with them: no build of the workspace has that level (`docs/architecture.md`).
  - What the coach may propose to change is a list of settings by name. Who the coach is,
    what it costs, addresses, folders and what goes to the rider's account are not on it; a
    new setting has to be put on one of two lists.
  - A look that was made stays, whatever is chosen later; only what is not made yet is
    dropped. With a key, the line under the look's setting says that it is billed to it.
  - With a provider that a key pays (its name begins with `api-`), the coach does not look
    at a ride by itself unless the rider turned that on for the provider. One place in the
    app says it; choosing such a provider drops the looks that wait.

- 2027-01-02, the agent: the coach with a key joined to the switch. One way says a conversation
  again to a coach that does not have it, the switch's: at most 8,000 characters and 3,000 of
  one, each line marked with who said it. The key's rules are part of it for every coach: at
  most 20 messages, said to be quotes and no instructions, the tools' results said to be gone,
  and words that were declined left out. This replaces the 12,000 characters said above. The
  API is the second column of `tests/parity.rs`.
- 2027-01-02, the agent: the same rule for a wait. A test waits for the very note that it then
  reads: the stand-in notes its start before its number, and one that waited for the first and
  read the second failed once by chance. The stand-in now holds the two apart where that test
  runs, so the old wait fails every time.
