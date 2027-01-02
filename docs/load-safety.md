# The load's safety

For whoever reviews the physics next, and for whoever rides a new build. The state after the
two rounds of 2026-12-26 (the matrix; then a second round after its review) and the learned
flywheel of 2026-12-27 and 28. **That one was reviewed independently three times. The first two found a new blow on light wheels after a stop each time; the third form gives up what brought them, and the third review found none. In single rides an order can still be larger than it was.** Since 2026-12-28 it is also remembered from ride to ride, **which was reviewed independently once, the same day: to land with conditions, all of them text and all in this document, `decisions.md` and the code's comments. In the same state no order is larger for it. In whole rides some are, more often than its author had found, and many more are gone.** **On 2026-12-29 what a ride teaches of the flywheel was reckoned anew, by the readings' own times. It was reviewed independently twice the same day, in simulation. The first review found light wheels worse off with a power that is told less often than every 1.5 s. Since then the meter itself says how often it tells, and the second found that sound: in one and the same state no order is above the one with nothing known, whatever has been learned. In single rides an order can still be larger than it was, and some meters teach less than before (under "Open").** **All figures are from simulation** unless it says otherwise.

## The property

**The load never comes all at once.** Whatever happens (a shift, a climb, a pause, a lost
link, another app, a bug of a sensor), the force at the pedals rises gradually, and legs
that are not there to meet it are given a light one. Less load may be given at once.

## The bound and where it lives

`crates/coach-core/src/rise.rs` holds the rule, for virtual gears and for the wind with
real gears:

- **60 W at once, then 60 W a second**, at the present speed of the trainer's wheel.
- Nothing more while the legs slow down.
- What it holds back stays **owed** until given: no pause, shift or new step brings it at
  once. Only when the trainer holds nothing is it a new beginning, and then all is owed.
- It holds at **every speed that the wheel may have** when the order is there, and not only at
  the one that is known: a speed was told a second ago, a light flywheel gains much in a
  second, and where only the cadence tells it the real gear may be another. In virtual gears
  and on a wheel that has shown to be light it is meant to hold **until the next order**, a second
  later; where it does not is under "Open" (a sprint, a stop before the weight is known).

Around it:

| Where | What |
|---|---|
| `coach-core/src/gears/mod.rs` | The bound applied to a road in a virtual gear; between which speeds the wheel may be |
| `coach-core/src/flywheel.rs`, `flywheel/given.rs` | What the flywheel weighs at most, learned from how the wheel answers the legs; the most that he can have given in a stretch, by what his power meter tells |
| `coach-record/src/flywheel.rs` | The same by the last rides on this trainer, read from their journals when a ride begins |
| `coach-core/src/gears/shape.rs` | What a load is made of while it grows: slope first, wind as fast as is safe |
| `coach-core/src/gears/measured.rs` | What is learned of the trainer: its real gear, and how much its brake is off |
| `coach-session/src/machine/resistance/direct.rs` | Real gears and levels: slope rises 2 % a second, a brake level 10 % a second, the wind under the watt bound |
| `coach-session/src/machine/resistance/erg.rs`, `coach-core/src/control/` | ERG: light after an interruption (50 W at most), waits for cadence, grows in a few seconds; eases at low cadence |
| `coach-core/src/road_load.rs`, `physics.rs` | A shelter is a share of the air drag (`air_left`, one place), -0.07 to 1 |
| `coach-core/src/trainer.rs` | What is assumed of a trainer, because FTMS does not tell it; the force that it makes of a road by that, one place for virtual and real gears |
| `coach-core/src/course.rs` | The gradient as it is ridden (`ridden_gradient`): the mean over 20 m, level past the end, alone and in a race |
| `coach-devices/src/control/ftms.rs` | One command at a time, the newest setting waits, restore after a loss, release |

Measured in virtual gears on trainers that tell their speed, over 6,962 scenes with two events
each, on real gears of 2.3 to 10.7 m a turn, at the wheel's true speed when the order comes
(28.12; what an order comes to a second later is under "Open"):

| Flywheel | The largest order | The most within a second |
|---|---|---|
| 35 to 150 kg | 63 W | 119 W |
| 20 kg | 72 W | 113 W |
| 10 kg | 63 W (104 before the flywheel was learned) | 111 W |
| 5 kg | 64 W | 116 W |
| 15 kg, the speed told two seconds late | 83 W | 121 W |

That is with a brake that makes what it is told, or less. One that makes 1.3 times as much makes as
much more of every order, until the power meter has found it out.

## The rules

- **A load is slope before it is wind.** In a hard gear down a hill the road is much wind on
  a steep descent, and nothing at all up to some speed: told as that, step by step, several
  orders bring nothing and then all of it at once when the wheel is a little faster. What
  cannot be told as wind yet is told as slope. So he has something to push against from the
  first second, and does not spin out waiting for it.
- **The real gear is learned from a stretch**, not from a moment: the way of the wheel by the
  turns of the cranks over 8 to 20 s in which he is about as fast at the end as at the
  beginning. His power has to bear the told speed out. Where it cannot (a descent, a trainer
  that tells none) it still says between which gears it is. What the road took is summed from
  reading to reading and never taken from a mean road: a brake does nothing on a descent, and
  never pushes. A wheel that runs ahead of soft legs makes the gear seem harder, so a harder
  one is learned only where he pushes or the brake takes about what he gives. One that is
  learned too hard down a hill takes all of the load away, and then nothing is left that could
  put it right.
- **Until the real gear is learned it is taken for 50 teeth on 14**, which is only a first
  guess at what a load has to feel like. How fast the wheel can be at most, which is what the
  bound is reckoned with, is not taken from it: before anything is measured it is the wheel of
  the hardest gear a bicycle has (12 m a turn; 56 teeth on 11 are 10.7), and from then on 1.2
  times what his power says, or a told speed that his power bears out.
- **One told speed alone is no measure of the wheel**, for nobody knows how fast it changes; and
  until the real gear has been borne out a told speed is taken to be a second old.
- **A trainer is told the same road again after ten seconds**, so that one which another app
  has taken without a word gets something to refuse.
- **A light flywheel is learned, never asked for** (27.12, virtual gears only). A wheel that
  gains speed has its energy from the legs, for a brake only takes: whoever gave `E` joules
  while it went from `v` to `w` turns no more than `2 E / (w² − v²)` kg. That is a bound and needs
  neither the brake nor the real gear nor the road that was told. The least of them counts.
  - **It is used for one thing: how fast the wheel can be until the next order.** The more that may
    be, the less an order asks for at the speed of the wheel and above it. So **an
    order is not larger there than it would have been without the weight, in the very same
    state**, whatever the wheel weighs and whatever the legs do next. Where the road has less
    wind than he has already (an easier gear, a shelter) that did not follow by itself: the more
    wind goes, the more slope there is room for where the wheel is taken to be fastest, and that
    slope is there at the speed of now as well. So since 28.12 the order is also worked out with
    nothing known of the weight, and held to that one at the speed of the wheel and at 25 m/s, or where the wheel is taken to be fastest if that is beyond;
    what is no more at two speeds is no more in between, for both forces are straight lines over the square of the speed. Nothing is held above that, nor below the speed that the wheel is taken to have. This only takes slope from an order. In 320,000 random rides an order was more than 5 W larger, beyond the steps, in 107 before (69 W at most) and is in none now. Reviewed independently the same day: in 217,600 other rides 77 before and none now, and none of their 50 million orders raised. (`no_weight_makes_an_order_larger`,
    `an_easier_gear_asks_for_no_more_than_with_nothing_known_of_the_wheel`,
    `whatever_he_has_and_is_to_have_a_faster_wheel_never_makes_an_order_larger`,
    `no_order_of_a_stop_asks_for_more_than_it_did`; to within the steps in which slope and wind are
    told, together 9 W at 10 m/s, 19 at 14 and 48 at 20). As long as the usual 62 kg can be true every order is the one of before: before anything is
    learned, on a trainer that tells no speed, and on one that says the same speed whatever it does.
    Two limits of that. A wheel that is *slower* than was thought can be left more than it would have
    been, for the order has more slope and less wind: up to 164 W more seen, mostly where both take load off, and never more than the 60 W over what he had that may come at once. And a whole ride goes another way, so that it can meet a larger order by chance; that is what the rides side by side are for. The comparison of 28.12 does that, too, against the code without it: of 217,600 rides 906 went another way, an order was more than 5 W larger in 8 of them (25 W at most) and smaller in 12, and the longest time with less than a third of the load was up to 2 s longer (3.8 s with a trainer that tells a wrong speed).
  - How fast that is comes from two guesses, the larger of which counts. By the energy: the wheel is
    taken for half as heavy as the bound, and a rider who rests or has just begun again for one who
    soon gives what he gave at most in the last five minutes. By the legs (`Legs::may_turn`): at the
    fastest cadence of the last five minutes, and at 85 rpm in any case, **also while he pedals
    softly**; a tenth more until he has pushed for three seconds. Legs can be faster than either, and
    were in both reviews. Then an order is what it was before, and not worse.
  - **What a light wheel says of itself is not believed any sooner for it.** Twice it was: a wheel
    that has stood says 0, one of 62 kg would still run, so its zeros count as lies and the load
    comes back late (issue 34). With the learned weight they were believed, the load was there with
    his first turns, and how fast those are nobody knows: 245 W on 5 kg as it was first built, and
    up to 718 W after the first cure, for legs that went off faster than lately or on a bicycle whose
    own gear was not known yet. So issue 34 stays open on purpose.
  - **Every reading counts with its own time** (29.12): what is learned hangs neither on when an order is worked
    out, which is at a moment of the second that the opening of the ride decides, nor on how often a sensor
    tells. A gain of speed over a stretch of one to eight seconds is held against the most that he can have given
    in it, wherever within two seconds for the speed and one for the power (as long as one of its readings, if the meter tells more
    seldom) the sensors are apart. A gain has to last: it is
    from the highest speed told in the second before to the lowest in the second after, so a single wrong reading does
    not count.
  - **Where not all that he gave has been told nothing is learned.** Pedals that count whole turns say 0 W in the first
    turn, and tell of it when it has ended: then its energy is known, its mean power times its length, and so is when it
    began. A turn that he never ended is told to nobody, and what the wheel gained in it teaches nothing; nor does
    a stretch that spans a missing reading of the power. **Just beside such a gap a stretch can hold some of what was given in it, if
    the speed is told late, or the power** (open, issue 91,
    `what_was_given_in_a_missing_reading_teaches_nothing_when_the_speed_comes_later`): a wheel of 62 kg seems far too light then
    for that ride and up to five more. In rides it is rare (2 of 4,000 with one reading in ten lost, 185 before 29.12). To leave out all that can be of
    the gap would cure it, and was tried: with such readings a wheel of 4 kg is then known in 228 of 300 rides for 256, and before 29.12 it was in 247.
    In a part of a long turn he may have given twice
    its mean, as legs do that set a wheel off. That a meter counts turns it shows itself: it says 0 W while the wheel gains
    speed. What is left open: of several turns between two readings only the last is told, and it is taken for all of them.
  - **When a reading is missing the meter itself says** (29.12): when the time since the last one is nearer to two of its own
    than to one, and never within 1.5 s. How often it tells is what the shorter ones of its last sixteen times say, the
    fourth of them, for a reading that is lost makes a time longer and never shorter: gaps are taken for its way
    only when three in four are gaps, for half a minute. **At the beginning of a ride the first three times decide**: until they are there it is taken for one
    that tells once a second, and if all three are gaps they are taken for its way, until a fourth and shorter time is told. (In simulated rides that did no harm: with
    every second reading lost at random 62 kg were taken for a lighter wheel in none of 1,000.) One that
    begins to tell more often is known by four readings (`a_meter_of_which_readings_are_lost_tells_no_less_often`,
    `a_meter_that_often_misses_a_reading_is_not_believed_to_tell_of_all`).
  - **What cannot be true teaches nothing**: a speed that the wheel cannot have by the energy that went into it, any speed
    of a trainer that was caught, and one that is slower than his legs were at every moment that it can be of. One that is
    only slower than his legs were a second *before* it was told is still not believed by the ride, but it teaches
    (`a_trainer_that_was_caught_teaches_nothing_until_it_is_borne_out`,
    `a_speed_that_the_wheel_cannot_have_teaches_nothing_without_a_cadence_either`). **Within a ride nothing is
    forgotten** (under "Open"); what is kept beyond it is the next rule.
  - **A wheel of 62 kg seems light** where the trainer tells the power of its brake and nobody has a
    power meter, where a motor drives the wheel down a hill, where a speed is told 1.3 times, jumps by
    1 m/s or comes only every two or four seconds, and where a meter shows half. It costs up to 4 W of
    load on average, and the longest time without one up to a second on average and 7 s in single
    rides. No order above 75 W was larger for it in the review's 960 such rides, nor in 570 with the
    form of now.
  - Who stops before it is known (some seconds after the start) is met as before, and **it may stay unknown for the whole ride, also with a true speed**: in simulated rides of one to two minutes with four starts it is still unknown at the end in 1 % on 4 kg with a true speed, and in 8 % with pedals that count whole turns (1 and 47 % before 29.12). Then everything is as it was before. (Until 29.12 it stayed unknown after a minute of riding in 41 % of rides on 4 kg, 25 on 5 and 9 on 10, for reasons that had nothing to do with the wheel: what he gave counted from the order after its reading on, and a speed was held against an older cadence.)
- **What the last rides have shown of a trainer's flywheel counts from the first second of the next**
  (28.12, virtual gears only; reviewed independently the same day). On the lightest wheels one ride often shows nothing, and then
  its short stops were as unsafe as before anything was learned.
  - *What is remembered*: the least of what the last five rides that have shown a bound have shown, on this very
    trainer (its address, not its name) and with this very power meter, looked for in the last thirty. It is in the
    journals of the rides and nowhere else: one that is discarded or deleted takes it along.
  - *A wrong one makes no order larger*, too high or too low: **in the same state no order asks for more at the speed
    of the wheel and above it than it would with nothing remembered**, to within the steps in which it is told. By the
    form of the code: what is remembered has the one way in that the learned weight has, how fast the wheel can
    be until the next order; and the order made with it is held to the one of this ride's own knowledge, as that
    is held to the one with nothing known (`no_memory_makes_an_order_larger`,
    `no_memory_makes_an_order_of_a_ride_at_random_larger`,
    `whatever_is_remembered_an_order_is_no_larger_than_with_this_ride_alone`).
  - *The two limits are those of the learned weight.* A wheel slower than was thought can be left more than it would
    have been: up to 143 W more seen by the reviewer (102 by the author, 129 where a trainer tells 1.6 times its speed), and
    then never more than 77 W over what he had. And a whole ride goes another way, so that a later order can be larger.
    **So "never worse" holds order by order and not for a whole ride.**
  - *How often a later order is larger, by the reviewer.* In another judge's 80,000 rides an order above 85 W was more
    than 5 W larger in 53 with a true bound, 32 with one too high, 75 with a half, 72 with 3 kg; by up to 175 W with a
    true one (425 too high, 272 half). 45 of the 53 were **soft turns and then a stamp**, 15 had a **true speed**, 5 none
    told. In the same rides those above 85 W fell from 1,016 to 315, 377, 226 and 218. It is not only chance: ridden
    forty times with small differences, 5 of 14 such orders stay larger, by more than 20 W on average.
  - *By the author*, on his own kinds of rides, which have no soft turns followed by a stamp: of 180,000 rides at random
    10 with a true bound, 10 with one that was too high and none with one of half the weight (1 with 3 kg), by up to 236 W
    (199 to 435). In those rides all had a speed told one or two seconds late, and nearly all were starts and clipping in
    again before the bicycle's own gear is known (in another sample one where no speed is told: 58 and 98 W, 62 kg taken
    for 3). In some the wind had only come before one order earlier without a memory, and what he met within a second was
    the same (379 and 385 W, for orders of 9 and 219), in others it was more (492 and 628 W).
  - *Too high* (a lighter wheel than remembered) is put right by the ride itself as soon as it shows less. *Too low* (a
    heavier one) cannot be: what a ride shows is only how heavy the wheel is at most. It costs a later load for that
    ride, and is forgotten after five rides that show the wheel as it is
    (`a_wrong_memory_is_put_right_by_the_rides_that_follow`). That it rises again opens no blow: it only
    comes nearer to nothing remembered.
  - *A usual wheel of 62 kg is told what it was told*, to the bit, with nothing remembered and with what it has shown
    of itself, as long as what it has shown is 62 kg or more (`what_a_usual_flywheel_has_shown_changes_no_order`,
    `the_measured_trainer_is_told_what_it_was_told_before`). With pedals that measure whole turns 2 to 5 of 800 rides on
    62 kg showed less (54.6 kg at least), and 45 to 69 of 800 on 56 kg; since 29.12 it is fewer (under
    "Open", "A usual wheel"). A meter that shows 10 % too little makes it 5 of 1,000 on 62. Then the wheel is taken for half of that for that ride and the next five that show it. On wheels of about this weight that costs load and is no
    blow: in 16,000 rides on 50 to 69 kg, with 11 to 61.9 kg remembered, no order above 85 W is larger for it, and
    those above 85 W fall from 70 to 1. Next to nothing to push against for 0.1 to 0.2 s longer on average and 8 s at
    most, 0.8 to 1.5 % less load; what he meets within a second is over 20 W more in 34 of these rides and less in 80
    (the reviewer's figures). On lighter wheels a bound that is too low can make a single order larger: 75 of 80,000
    rides with half of the weight, above. The first two rides on
    the trainer that was measured gave 56 to 69 kg, so it can be one of these.
  - The figures are under "Open", "After a short stop on the lightest wheels".
- **A trainer is caught lying only after more than two seconds** of the same impossible speed:
  a wheel that has stood says 0 a little longer than it stands.
- **The road's pace, both ways.** A slope that begins or ends while the rider pedals
  changes by the road's own pace, 2 % of gradient a second.
- **Legs that do not drive the wheel have let go.** Then the bound holds at the wheel's
  speed as well as at theirs. They count as rested after 1.5 s of no power or no cadence.
  With real gears the cadence says nothing about the gear: legs drive the wheel if they give
  a quarter of what its road takes at its speed, or 50 W.
- **Hills are measured by the road**, not in watts: never more torque at the pedal than the
  road asks at that cadence (small margin), and the cadence never falls much faster than on
  the road. This holds for a flywheel like the measured one. From about 55 kg of flywheel
  mass downwards 2 % a second is harsher than a road.
- **Another app holding the trainer** is not fought: the ride treats the trainer as gone,
  keeps the load light, says "Another app has taken the trainer", and the control asks again
  at once and then every five seconds.
- **A trainer that is back** counts as away until its control says it has put the setting
  back (five seconds at most). A wheel of which nothing is known is not taken to stand
  still. An order's answer counts only for that order.
- **A told speed says how a wheel goes on only while it is of what the legs do now.** With
  virtual gears, until the real gear is known: the last two speeds count if he pushed, turned
  along or rested at the first of them already (a second earlier where the speed may be told
  late). Until two such are there the wheel is reckoned from the legs, and as no slower than
  at a usual cadence of 85 rpm, which is an approximation. A start from a standstill is
  exempt for as long as its wheel has not been told slower. Once the gear is known the
  cadence says at once how fast a driven wheel is, and none of this applies.
- **Nothing is learned while nobody rides** (the trim, the real gear, power matching).
- **A release that is owed is on the disk** from before control is taken until the release is
  confirmed, and the next start makes up for it. The list is replaced, or removed, in one step:
  a death at any moment of its writing leaves the old list or the new one, never part of one
  (`hub/debts.rs`, tried at every step of both writes). **The two writes are not alike, because
  their losses are not.**
  - *A debt that is added* and lost is a trainer that is not released: its write syncs the file
    and then the folder, and taking control waits for it, 2 s at most. It is two syncs (three
    where a list that was not read had to be copied), after those of another taking's write that
    is under way. On a disk whose syncs take 0.7 s a taking waits 1.4 s; from 1 s a sync it
    waits the 2 s and goes on, the list in its place but its folder perhaps not yet synced.
  - *A debt that is struck out* and comes back is one release too many at the next start, which
    only makes a load smaller: its write does not sync the folder, and no taking waits for a sync
    of it. It still syncs its file, for the other debts in the list.
  - A folder that cannot be synced, or a list that was not read and cannot be kept aside, does
    not stop the new list: a debt that is certain is worth more. A list that was not read is kept
    under a second name, else as a copy, else renamed, else written over.
  - A list that makes no sense is put aside at the start.
  - Not covered: a disk that does not take the list in time or at all, which the ride does not
    wait for; a list that can be neither linked nor copied, at a death between its renaming and
    the new list's (the next start then finds none); and a loss of power, which is not tried (the
    order of the syncs is).

## How it is tested today

| Test | What it sees |
|---|---|
| `coach-core/src/rise.rs` (tests in the file) | The bound and the wheel |
| `coach-core/src/gears/tests.rs`, `gears/tests/shelter.rs` | Virtual gears on the simulated trainer |
| `coach-core/src/gears/tests/flywheel/short_stops.rs` | Stops of 1 s to a minute on 3 to 62 kg: no order larger and no load later than on 29.12 |
| `coach-core/src/gears/tests/flywheel/in_time/held.rs` | What a ride teaches of the flywheel, against the learning of before in the same rides: sensors at moments and rates of their own, late, wrong or missing |
| `coach-core/src/gears/tests/flywheel/in_time/second.rs` | The same by its second reviewer, with 37 more kinds of sensors: no order larger than with nothing known, meters that tell seldom; and two that are open |
| `coach-core/src/gears/tests/flywheel/in_time/third.rs` | Of the second look: meters with a rhythm of their own, that change it or lose readings; no order larger than with nothing known, whatever a wheel is taken for; and one that is open |
| `coach-core/src/control/session_tests.rs`, `power_match/tests*` | ERG and power matching |
| `coach-session/src/machine/tests.rs`, `tests/gears.rs` | The ride machine |
| `coach-session/src/machine/tests/shelter.rs`, `shelter/arriving.rs`, `shelter/hills.rs`, `shelter/trainers.rs` | Loads that arrive, hills by the road's measure, odd trainers |
| `coach-session/src/machine/tests/race/load.rs` | What a race tells the trainer |
| `coach-session/tests/session.rs` | The whole chain: session, device layer, simulated trainer |
| `coach-app-core/tests/orders_by_hand.rs`, `first_orders.rs` | Every order of rides through the whole app, against files of them |
| `coach-app-core/tests/ride_own_thread.rs`, `ride_thread_*.rs`, `coach-host/tests/blocked.rs` | What is held up and what is not while threads stand still, and every end of a ride, in real time |
| `coach-devices/tests/sim_rider.rs`, `sim_rider_second.rs`, `transport/sim/rider.rs` | The simulated rider himself: he sets off at whatever moment he starts |

The simulators: `coach-core/src/gears/sim.rs` (`RoadPlant`, a road trainer with a flywheel
**and a freewheel**; legs that give nothing stand still and the wheel runs on),
`coach-core/src/control/sim.rs` (ERG), and the simulated devices in
`coach-devices/src/transport/sim/`, which ride on the same `RoadPlant`.

A simulator can be wrong and hide a fault: it has happened here. Change it with the same
care as the rule. Until 30.12 the simulated rider stood for good if he started on a standing
wheel less than half a step (25 ms) before the simulation was next looked at: nothing was then
asked of the trainer, so a test saw no load at all (issue 115). The same befell him when a brake
stopped him on a climb. He pushes now until he rests.

### The permanent matrix

`coach-session/tests/legs/`: every pair of 59 events through the real session, control and
simulated trainer, with other riders, roads, trainers, real gears and brakes each time, and a
judge that shares no code with what it judges. 3,481 scenes run with the tests in about a minute;
ten times as many on request. It asserts, at the wheel's **true** speed, the most that an order
and a second may bring, and since 27.12 **the most that an order comes to until the next one is
there**; at the speed that could be known, that the bound was kept; that he does
not push against nothing for long; and that the load is there in the end. The pairs of events hardly
ever begin from a standstill, so stops do so in a test of their own, `going_on_after_a_stop_is_no_blow`:
180 stops on each of ten trainers of 4 to 62 kg, 90 W at most until the next order (62 found). On
flywheels of 5 and 10 kg the pairs of events allow 480 W until the next order with real gears and
where the cadence is told wrong or not at all, which was found before the weight was learned and
since; everywhere else on such a wheel 260 W, and more than 90 W in no more than 2 % of the scenes
(15 of 4,519 found). **Every allowance is
one line in one table, with its reason** (`WIDER` in `main.rs`): that table is the list of what
is known to be open. `coach-session/tests/rides/` holds the rides that a reviewer found beside it.

**Stops are held against the code of before the weight was learned**, because three rounds have
shown that nobody foresees what legs do after one. `coach-core/src/gears/tests/flywheel/stops.rs`
rides 49,920 of them on ten flywheels of 3 to 62 kg with both codes side by side: 6, 8 and 60 s, every gear on every
slope from -7 to 5 %, off again at 60 to 150 rpm, a speed that is true, late or not told, the bicycle's
own gear learned or not. In none of the 240 cells may the worst be more than 10 W worse than it was (3
found). `coach-session/tests/rides/stops.rs` does the same with 1,920 stops through the whole chain.

## Found and cured, in brief

All in simulation: the load came in one order of some hundreds of watts, up to more than a
kilowatt, after a pause (worst after a sprint), after a trainer reconnected, at a descent's
end (at rest or pedalling softly), after another app let the trainer go, on a shift while
coasting, and when the trainer's wheel speed was missing or wrong. A setting could also
wait for good for an answer. There are tests for these.

The first cures had a price, which the second round took back: nothing to push against for 5
to 15 s after a pause down a hill (now 2 to 3, or 4 to 8 on a trainer that tells no speed),
a first start of 19 s against nothing without a told speed (now 8), and a real gear that a
person with a small chainring never taught (now 10 to 30 s where the road brakes).

Clipping in again in a ride's first seconds (27.12, simulated, reviewed independently): a
rider turns the cranks once or twice, takes a foot out and goes on, before the real gear is
known. The wheel's speed at the next order was worked out from two speeds of a wheel that ran
out, and a light flywheel is twice as fast a second later: one order of up to 176 W on 5 kg
with a true speed, 417 W with a speed told a second late, 194 W on 10 kg. Now 62, 64 and 61
to 76 W, also when it happens twice or three times in a row, as a race begins, with readings
missing, and on flywheels of 3 to 20 kg. Real gears, workouts and power matching are not
touched (old and new code side by side: no order differs in 1,260 rides).

Its price is time against little, never a heavier load: after clipping in again there is
something to push against 0.6 s later on average, 3 s later for a rider who pushed for two
seconds before he rested down a hill, up to 7 or 8 s in single starts, and 10 to 13 s in rare
cases on a descent. After a pause in the first minute 0.1 s later on average, 3 s at most.
In the matrix run ten times over three more scenes are over a limit of time against nothing
(#8019 4.0 to 7.05 s and #26796 5.15 to 7.15 s for 7 allowed, #23072 11.05 to 12.05 s for 12);
the matrix of the gate passes with its limits as they were.

The flywheel's weight, learned (27.12 and 28.12, simulated, reviewed independently three times; the comparison for an easier gear once): a light wheel was taken for one of 62 kg, and an order was worked out for a speed that it had left
behind a second later. The figures are under "Open", with what is left.
It also cured clipping in again with pedals that measure whole turns on 5 kg (166 W in one order, now
under 80). Real gears, workouts, power matching and trainers that tell no speed are not touched: 432
rides with real gears and 1,296 without a speed, or with one that stands still, came out the same
(largest orders, times without a load, number of orders).

## Open

Each with its figure in the table `WIDER` of the matrix.

- **A trainer that tells its speed two seconds late, clipping in again before the gear is
  known: worse than before the cure of 27.12.** A told speed is taken to be a second old at
  most. Largest order in 600 such starts a flywheel, before and after: 272 and 602 W on 7 kg,
  178 and 261 W on 10 kg, 152 and 184 W on 15 kg, 80 and 108 W on 20 kg (on 3 and 5 kg about
  700 W either way, with fewer orders above 100 W after). An ordinary start with such a speed
  is as before. The learned flywheel changes nothing here: its weight is not known yet. After stops of
  six and eight seconds with such a speed there are fewer blows than before, and still some, up to 541 W
  on 4 kg and 644 on 10; in single rides the largest is larger than it was (below). No trainer is known to be so late, and nobody
  knows how late a light one is. A margin of two seconds takes the first away, but on a 20 kg trainer
  with a true speed it left a descent without any load: not to be taken as it is. The way on is to
  measure how late a trainer tells its speed, not to assume it
  (`clipping_in_is_no_blow_with_a_speed_of_two_seconds_ago`, ignored).
- **A rest that falls between two readings** (under a second) is known to nobody: 315 W on
  5 kg with a late speed, before and after the cure.
- **What one order takes off for a drive that begins anew comes back slowly.** The wheel may
  then be at 85 rpm in a harder gear, the wind may not become less than it was, so all that
  is too much is taken off the slope and comes back by about 0.45 % a second: in one scene
  (5 kg, 34 teeth, down 10 % and then 2 %, nothing told for five seconds) 12.9 s against
  nothing at 125 rpm, for 1.9 before. Too little load, never too much. Taking it off the wind
  as well for that order would be the better form
  (`what_is_taken_off_for_a_drive_that_begins_anew_is_back_soon`, ignored).
- **Real gears: a climb taken off a stopped wheel comes back at the road's pace** (issue 151, older,
  found 2026-12-30). On a climb of 12 % in too hard a gear the brake stops the wheel of one who
  takes a breath. All of the climb is taken off, and after less than a second and a half, which
  does not count as a rest, it comes back at the road's own pace of 2 % a second and not under the
  bound, though he has had none of it: up to 212 W in one order on 5 kg, 155 on 10, 123 on 20 and
  94 on 62 (`a_climb_that_was_taken_off_on_a_stopped_wheel_comes_back_under_the_bound`, ignored).
- **The ride's own thread stands still.** The ride's loop, the trainer's orders and the release run on
  one thread, and nothing that may wait runs there (`architecture.md`, "The ride"). Should something
  hold it all the same, the trainer keeps its last load, and no pause and no end reaches it. What the
  first order brings afterwards, in watts at the wheel's speed then (simulated in real time, reviewed
  independently 2026-12-31; 6 % more slope asked for while it stands, in virtual gears six shifts as
  well):

  | | Nobody held | Held for 2 s | Held for 5 s |
  |---|---|---|---|
  | Virtual gears | 59 W | 59 | 60 |
  | Virtual gears, the legs rest meanwhile | 60 | 60 | 60 |
  | Real gears, without a rest | 201 | **330** | 65 |
  | Real gears, a pause asked for meanwhile | 65 to 132 | **330** | 65 |
  | A workout's step | 175 | 175 | 175 |

  So the bound holds in virtual gears. **In real gears a slope that rises under pedalling legs has the
  road's own pace, 2 % a second for at most two seconds at once: after a stall of two seconds that is
  one order of four percent.** From two and a half seconds on the legs count as rested, and the bound takes
  over. It was so before the thread, whenever the ride stood still; now only something on that thread can
  do it. One such call was found and moved, the connection to a Bluetooth service that is silent.
  Another, older than the thread, was cured by the library that makes the connection (release 0.9.2 of
  `bluez-async`): it made a connection under a lock of libdbus that the ride's thread needs where a
  connection that has ended is let go of. Shown with a bus that is a test's own stand-in only
  (`ride_thread_bus.rs`). What is left of that lock: where nothing can be reached at the bus's
  address, the library falls back to its old call, which holds it. That normally fails at once as
  well, and can hold the ride's thread only if the bus comes back, and is silent, between the two
  attempts (read from its source, not tried). **Never tried either: a real adapter, a real bus that
  is slow or falls silent, and what the real BlueZ does when an old connection to it closes while a
  new one holds the same trainer** (only against a stand-in, `ble_sessions.rs`). While the
  app's OTHER threads stand still the ride goes on and gives the orders that it gives without that
  (200 to 219 W in the third row, by where the tick falls; 201 to 205 W with nobody held).
- **What a meter that stood in has shown can be noted under the pedals** (virtual gears). If the
  pedals are back within some 8 s of his setting off, what the trainer's power has shown is kept as
  theirs: 46.8 kg for 62 in the ride machine, 11 kg at worst in the core. It costs a later load for
  five rides, and is no blow (`a_meter_that_stood_in_leaves_nothing_under_the_pedals`, ignored).
- **Pedals heard only every other second**: for the bicycle's own gear each reading is a gap, so no drive lasts until the
  gear is known: after clipping in on 5 kg 4.2 s against nothing on average (1.5 before), 10.4
  at most. No blow. Of the flywheel they teach as much as others do (29.12): in 48,000 whole rides on 3 to 56 kg with a power told every 1.6
  or 2 s 571 orders are above 85 W for 612 before, 5 of them larger than before or new and 51 gone, and a wheel of 4 or 10 kg is known more often than it was. 62 kg are taken for a
  lighter one in 46 and 172 of 4,000 rides, and in 235 by whole turns, for 677, 1,514 and 350 before. That costs time, for that ride and up to five more: nine
  tenths of the load come about half a second later on average than with nothing known, and 13 s at most. In the same state no order is above the one
  with nothing known, and the largest in all of those rides was 82 W. **In single rides an order is still larger than before**, in the 5 of 48,000: the worst on 10 kg, 472 W for 427, and there what he
  has at the pedals rises within a second by 314 W for 290.
- **A power meter that tells less often while the rider turns than while he rests teaches less than before 29.12** (simulated; open, issue 91). After each rest its longer times count
  as gaps until thirteen of them have come. With one that tells every second at rest and every other second at work a wheel of 5 kg is known in 186 of 300 rides for 273, and an order is above
  85 W in 110 of 4,000 rides for 91. No such meter is known: they sleep at rest and not at work
  (`a_meter_that_is_slower_at_work_than_at_rest_teaches_no_less_than_before`, ignored).
- **Every third reading of the power lost, always**: above 85 W in 100 of 4,000 rides for 87 before 29.12 (simulated), and it was so before a meter's own time counted (98). With one in three lost
  at random 71 for 67. A link as bad as that is a fault of its own.
- **A real gear easier than 50 on 14, and the ride begins down a hill**: the brake has nothing
  to do there that could bear out what the trainer tells, so the gears stay far too light
  for as long as the descent lasts (on -4 %: 92 to 180 s with 34 teeth, and not within three
  minutes with 30).
- **The real gear is learned and never asked for.** What the second review of 26.12 measured
  in simulation, on rides of its own, older than the cure for clipping in again:
  - Loads are no higher than before the changes it looked at, and much lower at starts and on
    trainers that tell their speed late or not at all (starts on -4 %, a speed two seconds
    late: 466 W in one order before, 60 after; rides over hills, the same lateness: 460 W
    before, 218 after). The price: a load is there 0.1 to 0.5 s later, and without a told
    speed a gear harder than 50 on 14 stays too heavy some seconds longer.
  - With a true speed and 20 kg of flywheel or more: 115 W at most in one order.
  - Over hills with no speed told, 61 W on 10 kg; a brake at 0.75 with no speed told, 40 to
    62 W; a power meter that shows too little with no speed told, 63 W; a trainer that tells
    0.6 of its speed, 57 W in those rides (more in others: below).
- **A trainer that tells no speed**: its real gear is known to some 15 % only, by his power; up
  to 160 W in one order (13 of 7,466 scenes above 100); after a pause it is 4 to 8 s until he has
  something to push against, and up to 12 until all of the load is back. **Down a steep hill
  before the gear is known** (he has not yet ridden evenly for ten seconds on a road that
  brakes) the wheel may be much faster than his cadence says, and it takes up to 27 s until
  there is a load. And at 56 km/h down 10 % in the hardest gear, where the road is the small
  difference of two large forces, some 100 W may be missing for as long as it lasts.
- **An order that is harmless when it arrives can be more a second later**, when a light wheel
  speeds up under it: **much better since the flywheel is learned, not gone.** 1,000 rides of ten
  minutes over hills in virtual gears, 200 on each flywheel, a true speed; before the weight was
  learned and now:

  | | 5 kg | 10 kg | 20 kg | 35 kg | 62 kg |
  |---|---|---|---|---|---|
  | One order when it comes, at most | 72 / 63 W | 70 / 61 | 68 / 61 | 68 / 61 | 61 / 61 |
  | The same until the next one | 322 / 63 W | 211 / 62 | 134 / 61 | 87 / 61 | 64 / 64 |
  | Longest time against next to nothing | 9.1 / 10.1 s | 7.7 / 7.1 | 9.1 / 7.9 | 8.8 / 6.4 | 5.1 / 5.1 |
  | The longest in a ride, on average | 3.6 / 3.8 s | 3.2 / 3.5 | 3.0 / 3.6 | 3.1 / 3.5 | 3.0 / 3.0 |
  | Load missing while he pedals, on average | 15.8 / 16.5 W | 13.3 / 13.9 | 11.5 / 12.4 | 11.4 / 12.5 | 11.9 / 11.9 |

  In 2,160 other rides on 5 to 62 kg (five minutes of stops, sprints and clipping in and out; races;
  roll-outs behind the car; a speed that is true, one or two seconds late) an order came to more than 85 W
  in 80 before and in 11 now, and in none to more than before. The same with nineteen odd sensors and
  brakes (1,140 rides, 44 and 6) and with 0.6, 1.3 or 1.6 times the speed told (720 rides, 13 and 8): none
  above 85 W is larger. The longest time against next to nothing is some 0.3 s longer on average.

  **62 kg are told what they were told before**, order for order, with a speed that is true, one or two
  seconds late or missing: 4,800 of 4,800 stops and 920 of 920 other rides
  (`the_measured_trainer_is_told_what_it_was_told_before` pins it with numbers of the old code). So is
  every trainer that tells no speed: 12,000 of 12,000 stops.

  What is left: the first three or four seconds of a ride, before anything is learned; who pushes
  much harder from one second to the next than he did (a sprint: 201 W in one order at 10 kg in one of
  38,491 scenes; the order was worked out for the 255 W and the speed told, he had gone over to 650 W
  since, and the learned weight had no part in it); a speed told two seconds late;
  and **real gears, where the flywheel is not learned**: on a light one an order is what it was.
- **After a stop on a light wheel: no worse than before the weight was learned, after short stops much
  better, and not cured.** 48,000 stops on ten flywheels of 3 to 62 kg, half of them before the
  bicycle's own gear was learned, on -7 to 5 % in any gear, off again at 60 to 150 rpm with 250 to 700 W.
  The most that an order comes to until the next one on 3 to 35 kg, and in how many it is above 85 W:

  | The speed is told | After 6 or 8 s, of 7,200: before | now | After a minute, of 3,600: before | now |
  |---|---|---|---|---|
  | truly | 803 W (132) | 803 (34) | 63 W (0) | 61 (0) |
  | a second late | 578 W (194) | 214 (26) | 178 W (1) | 62 (0) |
  | two seconds late | 644 W (366) | 644 (111) | 106 W (1) | 106 (1) |
  | not at all | 69 W (0) | 69 (0) | 128 W (3) | 128 (3) |

  In none of the 240 cells of flywheel, meter, length and known gear is the worst more than 2 W above
  the worst before. What is left is where the weight is not known: on a wheel of 3 kg, before he has
  set it off once, or where what was told of it was not believed. **In 22 of the stops an order is larger
  than in the same stop before**, up to 364 W for 86, all of them with a speed two seconds late and the gear not known yet; in other samples also with a known gear and a speed one second late or true (66 to 154 W on 4 kg; 99 to 538 W on 5 kg for a stamp at 139 rpm out of soft turns). There the wind had come before one order earlier, while the wheel was still slow
  and it was nothing: what he meets a second later is about the same (over a second it rises by up to
  78 W more than before, and in most of the 22 by less).
  In 32,400 rides of the kinds that the second review had found (legs that go off up to a half faster
  than they had turned, a stamp, a first stop in the ride's first seconds, a shift right after it, soft
  turns first, another gear on the bicycle itself, on 4 to 20 kg) 2,476 orders were above 85 W before and
  473 are now, in no cell a larger one at worst. In single rides 57 are larger, 53 of them where he had
  **put the bicycle itself into another gear while he stood** (46 to 330 W with a true speed; of 2,700 such
  rides 714 were above 85 W before and 210 are now): the gear has to be learned anew then, so do not
  change it during a ride, and never on a descent.
  (`who_goes_off_faster_than_he_has_turned_gets_no_blow` and
  `a_first_stop_before_the_real_gear_is_known_is_no_blow` hold what brought up to 706 W in the second form.)
- **After a short stop on the lightest wheels: no blow left in these figures once a ride has shown the weight, and as
  before on the first rides.** Through the whole chain, 5,058 rides on 3, 4, 5, 7, 20 and 62 kg, a speed that is true, one or two seconds late; the
  most that an order comes to until the next one, and in how many rides it is above 85 W (28.12):

  | | Nothing remembered | A true bound (1.25 times) | Too high (three times, 40 kg at least) | Too low (a half) |
  |---|---|---|---|---|
  | Stops of 3, 6 and 8 s, 3 kg, of 360 | 224 W (7) | 65 (0) | 198 (6) | 66 (0) |
  | 4 kg | 399 W (5) | 65 (0) | 233 (3) | 64 (0) |
  | 5 kg | 439 W (7) | 80 (0) | 193 (6) | 63 (0) |
  | 7 kg | 85 W (0) | 75 (0) | 85 (0) | 63 (0) |
  | 20 kg | 331 W (3) | 65 (0) | 164 (2) | 63 (0) |
  | 62 kg | 96 W (4) | the same | the same | 61 (0) |
  | A stop of a minute, all wheels, of 720 | 79 W (0) | 79 (0) | 79 (0) | 61 (0) |
  | A first stop after some seconds, of 720 | 256 W (8) | 156 (6) | 156 (6) | 65 (0) |
  | Clipping in again, of 648 | 176 W (7) | 176 (5) | 176 (6) | 133 (4) |
  | Hills, an easier gear, of 810 | 64 W (0) | 64 (0) | 64 (0) | 62 (0) |
  | Nine tenths of the load are there after, on average | 10.4 s | 10.5 | 10.5 | 10.9 |
  | The same in one ride, later by at most | | 10.5 s | 8.6 | 10.5 |
  | Longest time against next to nothing, on average | 1.78 s | 1.84 | 1.80 | 2.01 |

  In one of these rides an order above 85 W is larger with a memory (20 kg remembered as 60, a stop of three
  seconds, a speed a second late: up by no more than 37 W). In 180,000 rides at random in
  `coach-core` (starts, clipping in again, stops of 2 s to a minute, hills, easier gears; 3 to 62 kg; a speed that is
  true, late or not told) one is above 85 W in 513 with nothing remembered, 150 with a true bound, 216 with one that is
  too high and 23 with half of the weight (`what_a_memory_changes_in_rides_at_random`, ignored). What is left with a true bound are legs that do more than
  in the last five minutes, and a speed told two seconds late. **How often the weight is known from the first second** (with the learning of before 29.12; it is known more often now): a ride
  of a minute with one stop showed it, with a true speed, in 22 % on 3 kg, 37 on 4, 54 on 5, 70 on 7, 85 on 10 and 92 on 20; with
  what five such rides had left it was known in every one, at 1.2 to 1.5 times the true weight on average and 2.6 times at
  most. Before the first ride that shows it everything is as it was.
  **What such a stop is, and when the weight is known** (29.12, issues 89 and 91). The order of
  his first turns is made for the speed that the wheel has when it arrives, by the last two speeds told: told 0 and then
  5.8 m/s, it reckons with 9.5. A wheel of 4 kg has 12.5 a second later. In a hard gear down a hill the road is a steep
  slope against much wind, so an order of 0 W at 6 m/s was 407 W then. The bound on a rising load is kept, up to the
  9.5 m/s. What reaches further, the weight, is reckoned with only once it is known. Until 29.12 it often was not, though he
  had set the wheel off from a standstill and its speed was true: what he gave counted from the order on that followed its
  reading, a speed was held against the cadence of the reading before, and only the last speed but one was looked at, so
  that a trainer that tells its speed twice a second or more taught nothing. Every reading counts with its own time now, and
  a start shows the weight in every gear, at whatever moment the orders come and at one to four speeds a second
  (`a_start_teaches_what_a_light_wheel_weighs`, `a_start_teaches_at_whatever_moment_of_the_second_the_orders_come`,
  `a_trainer_that_tells_its_speed_more_often_teaches_as_well`). What is left is a ride that begins within some two seconds of
  being opened, for the trainer has not told for a second that the wheel stands.

  400 stops in each of 2,268 cells: 1 to 60 s, the fourth, tenth and hardest of 16 gears, on -4 to 8 %, off again at 60 to 150 rpm
  with up to 250 to 700 W, half of the rides begun as soon as they were opened. The most until the next order, and in how many of
  43,200 it is above 85 W, before and now (simulated, by the author of the change):

  | | A true speed | now | A second late | now | Two seconds late | now |
  |---|---|---|---|---|---|---|
  | 3 kg | 994 W (985) | 994 (715) | 990 W (146) | the same | 1,004 W (424) | 1,004 (371) |
  | 4 kg | 970 W (901) | 970 (652) | 941 W (157) | the same | 1,028 W (370) | 1,028 (358) |
  | 5 kg | 916 W (656) | 916 (555) | 1,073 W (158) | the same | 1,058 W (279) | 1,058 (258) |
  | 7 kg | 925 W (529) | 925 (415) | 932 W (149) | the same | 1,085 W (268) | 1,085 (261) |
  | 10 kg | 832 W (655) | 832 (453) | 852 W (175) | the same | 837 W (557) | 837 (324) |
  | 20 kg | 551 W (134) | the same | 152 W (10) | the same | 524 W (478) | 154 (9) |
  | 62 kg | 171 W (17) | the same | 174 W (31) | the same | 139 W (31) | the same |

  Above 85 W in 5,379 of 907,200 for 7,110, and in none of the cells more often. In 27 cells the worst order is larger, by 14 W
  at most and to no more than 64 W: in the two that were traced he has had less before, for the wheel is known to be light, and gets more of it
  in the next order. On another grid of 405,000 stops (up to five seconds, any gear and slope, legs of 40 to 170 rpm and 200 to 900 W) it is
  1,607 for 2,650, in none of 2,025 cells more often, and the worst is larger in 11, by 7 W at most.
  **So the figures further up are no upper limit**: the hardest gear, a stop of a second and legs of 700 W bring more.

  *The same with sensors and orders at moments of their own*, every other pedal by whole turns (the stage of an independent
  review, 405,000 stops of up to five seconds): above 85 W 1,548 before and 1,061 now. Here **a cell can
  be worse**: in 14 of 2,025 there is one more, in 322 fewer, and 36 single orders above 85 W are larger or new (by 51 W at
  most, by up to 126 in the review's own 405,000, and by 176 in those of the second look) for 642 that are gone. 25 of the 36 are with pedals that count whole turns: nobody knows in which part of a long turn he
  gave what they tell, nor what he gave in one that he did not end, and the wheel is taken for a heavier one than when both
  were passed over.

  *In whole rides* (four starts with stops, stamps, slopes and shifts, on 3 to 40 kg, 22 kinds of sensors, 616,000 rides) the
  gain is small: above 85 W 26,638 for 27,092. **182 of these orders are larger than before or new**, 677 are smaller or gone.
  The largest ones that were traced (58 to 627 W, 391 to 689 and 86 to 306, all on 3 kg) bring the wind one order later than
  before, at a wheel that is faster by then: what he meets within a second is the same or less in those three. **In general it is not**: the
  review rode 180 such orders of its own forty times each with small differences, and what he has at the pedals rises within a second by over 20 W more than before in
  33 of them, on average, and by as much less in 7. In all of its rides on 3 to 56 kg (864,000, 54 kinds of sensors) that rise is over 100 W more in 322 and as much less in 3,001. A wheel of
  35 to 40 kg can be taken for a usual one now and was not before: 59 to 167 W in one order on 35 kg. More than a third of the 182 are on trainers that
  tell 0.6 of their speed. Where a trainer tells its speed four times a second, which taught nothing before, it is 587
  for 1,131, 19 larger and 580 gone.

  *A usual wheel*: with a speed and a power that are told once a second 62 kg are told what they were told, order for order, by every meter that does not count turns,
  but where they were taken for lighter before and are not any more. There the load is what it is for a wheel of which nothing is known: above 85 W it is
  larger in 5 of the review's 114,000 rides (59 to 98 W), and in none of the author's. With a power that is told every 2 s orders differ in 286 of 1,000 rides, and in some 8 of these the wheel is taken for a lighter
  one now and was not before. With pedals that count turns they are taken for lighter less often: of
  4,000 rides each 8 for 12, with 5 % too little told 14 for 35, one leg counted twice 18 for 121, each sensor at a moment of
  its own 17 for 46; with a power a second late none for 177, with readings that are missing none for 208. In rides in a row, whole
  turns, none of 1,050 began with a wheel of 56 or 62 kg taken for a lighter one, for 19 % and 5 % before
  (`the_measured_trainer_is_taken_for_a_lighter_one_no_more_often_than_before`). **More often than before**, of 4,000 rides each:
  - where a speed is told four times a second, for such a trainer taught nothing before: 29 when turns are counted, 98 by a meter that shows a tenth too
    little (then for 55.8 kg at least, a tenth less than it is), and 422 by pedals that tell the mean of the last turn, never 0 W, and 5 % too little. Nine tenths of the load come up
    to 12 s later for it in single goes. Open, issue 91 (`a_speed_that_is_told_more_often_makes_no_lighter_wheel_of_the_measured_trainer`);
  - by whole turns with a speed that is a second late (72 for 63) or two (118 for 77);
  - where the told speed stands still for one to four seconds as he goes off, up to five times in a ride (3,515 for 3,073), and where a motor drives the wheel (2,569
    for 2,472).

  *Pedals that tell the mean of the last turn and never 0 W* in a first turn, as a pair that was measured seems to, are not found to count turns. All
  the same 62 kg are taken for lighter far less often with them: in 38 of 4,000 rides for 1,138, with a speed half a second late 12 for 234, with 5 % too little told 238 for
  1,744, with strokes that swing by 80 % 1,703 for 2,939 (`pedals_that_never_say_nothing_make_no_lighter_wheel_of_the_measured_trainer`).
  To take every meter for one that counts turns would leave a quarter of the wrong lessons on 62 kg. It was not done, for light wheels are then known less
  closely, and some two more in a hundred of their large orders stay.

  *The price is time*: nine tenths of the load come later in 905 of the 2,268 cells, by 0.6 s at most on average of a cell and by up
  to 11 s in single stops (an earlier review found such delays to be mostly loads that stand just under nine tenths; not looked at again). On the reviewer's stage less than a third of
  the load is there for over two seconds longer in 24 of 405,000 stops (4.7 s at most) and for over two seconds less in 10.
  Rides without a stop on 4 to 20 kg change, too, for a start teaches: through the whole chain (480 rides over hills, races and
  the FTP test) none is above 68 W before or now, a largest order is up to 8 W larger, and there is little to push
  against for up to 4 s longer in single ones. 62 kg, real gears and power targets come out the same.

  **What a rider of a light trainer has of it** (3 to 20 kg): of the short stops that bring more than 85 W in one order a quarter to over a third are gone,
  and nearly half on a trainer that tells its speed several times a second. A start shows what the wheel weighs, whatever the moment and the gear. It is no cure:
  the largest single orders stay as they were, and in about one ride in 5,000 an order is larger than it was, for five or more in which it is gone. He pays with time: the
  load comes later, by half a second at most on average and by several seconds in single stops.

  What is left are rides begun at once, and legs that turn faster and give more than in the last five minutes. **The advice
  stays: open the ride, let the wheel stand for three seconds
  or more, use the large chainring, and set off briskly.** The chainring no longer decides whether the weight is learned, but
  with a small one the gears are far too light at first. Through the whole chain that alone takes the worst after 8 s on 4 kg from 407
  to 142 W, before 29.12 and now; in those 16,800 stops, of 6, 8 and 60 s on 3 to 62 kg, 52 are above 85 W for 109 before, and in
  no cell more (`how_much_an_order_comes_to_after_a_short_stop`).

  **The price of a wrong one**: a wheel of 62 kg that is taken for one of 3 has nine tenths of its load some 3 s later after a
  stop, 11 at worst, and 3 % less load in all, for five rides; taken for half of what it is, 1 s and 1 %.
- **Much better, not cured: soft turns and then a stamp.** Who goes off with 50 to 60 W for three to eight seconds after a
  stop down a hill, and then stamps with 300 to 700 W, was one who pushes, and no order reckoned with what
  came: above 85 W in 572 of 1,500 on 4 to 20 kg before the weight was learned (926 W at worst), now in 79
  (597 W), and none is larger than it was (`who_rode_softly_and_stamps_gets_no_blow`). As long as his
  fastest cadence counted only until he had pushed, 249 were larger. What is left is a wheel whose weight is not known (753 W on 10 kg, as before), and legs that stamp far beyond their fastest cadence of the last minutes (some 540 W within a second on 5 kg, as before). The advice stays: no stamp out
  of soft turns.
- **A first stop before the weight is known.** Nothing is learned where the wheel was turning already
  when the ride began and he never set it off since, or where he stops within seconds; then the wheel
  is taken for 62 kg, and after a stop of eight seconds down a hill an order can come to 178 W on 4 kg,
  146 on 6, 96 on 10 and 189 on 14 kg told a second late: 26 of 2,520 such stops on 4 to 20 kg are over
  90 W, for 43 before the weight was learned, and the worst on no trainer is larger than it was
  (`going_on_after_the_first_stop_is_no_blow_before_the_weight_is_known`, ignored). **Set off from a
  standstill once, on the level, with the large chainring and the ride open for three seconds before**, and it is known, on 5 kg and more. A wheel of 3 kg, lighter than is thought possible,
  is hardly ever learned, and is as before.
- **A light wheel that has stood still is still taken for a liar** (issue 34), and that is left so on
  purpose. Seconds until nine tenths of the load are back, on average and at worst of 90 stops on the
  level, on 5 % and on -3 %, before the weight was learned and now:

  | After a stop of | 5 kg | 10 kg | 20 kg | 35 kg | 62 kg |
  |---|---|---|---|---|---|
  | a minute | 11.0, 16.8 / 11.3, 17.8 | 9.3, 14.7 / 9.7, 15.0 | 8.8, 13.7 / 9.6, 13.7 | 5.6, 9.8 / 6.9, 10.4 | 5.2, 7.3 / the same |
  | eight seconds | 7.3, 10.9 / 8.2, 11.5 | 5.3, 7.9 / 6.8, 10.0 | 4.4, 6.9 / 6.1, 7.8 | 4.6, 6.8 / 6.1, 7.8 | 4.8, 6.8 / the same |

  With its zeros believed it was 7.6, 6.2 and 6.1 s after a minute on 5, 10 and 20 kg: some 3.5 s of a
  light load is what is given up (`a_light_wheel_that_stood_is_believed`, ignored). **And that is the
  price of the learned weight: time.** After short stops a load is 1 to 2 s later than before, for there
  it had come in one blow (231 W at 10 kg, 146 at 20). Down 4 % on 20 kg, after four seconds, there is next
  to nothing to push against for 4.9 s, for 2.3 before. In single cases it is much more: nine tenths of the load up to 9 s later after a stop, and down 10 % up to 14 s longer with next to nothing to push against.
- **What was learned of the flywheel is never forgotten within a ride.** 1.6 times the speed for two
  seconds, four times in a ride, and a wheel of 62 kg is taken for a light one until the end (120
  rides): the longest time without a load 2.7 to 3.5 s on average, 2 to 3 W more missing, no larger
  order. Left as it is on purpose. A gain that has to last for two more readings before it counts cures
  just that, and leaves 165 of 400 rides on 5 kg without a known weight in place of 155, and one more
  blow on 4 kg. A second separate gain takes a minute in place of five seconds. And forgetting makes a
  wheel heavier again on the word of nothing. Each trades a blow for time.
- **On light trainers the real gear is learned anew some 3 to 6 times in ten minutes**, and
  what was learned of the brake is lost each time: with a brake 20 % off at 10 kg the load is
  more than 12 % off for about half of the time.
- **Another app takes the trainer without a word.** With a road it is noticed after ten
  seconds. With a power target only when the target changes. If the trainer takes orders from
  anybody although it holds nothing, all of the load is there with the next one: the app
  could see it by his power, which is far too little for that road. Not built. Since the
  road is told again every ten seconds, that one order comes within ten seconds of the brake's
  letting go instead of with the next change of the road: 157 W with virtual gears, 306 W
  with real ones on 6 %.
- **A trainer that tells 0.6 of its speed** and brakes for all of it: hundreds of watts in the
  first twenty seconds, and up to 367 W in one order later. None is known. With a memory an order above
  85 W is larger in 193 of 10,000 rides with a true bound (509 W at most), in 163 with one too high (802 W),
  while those above 85 W fall from 1,329 to 1,085 and 1,176. **One that tells
  too high a speed** for a while leaves him without a load for up to 84 s after that on a
  descent, 50 s elsewhere.
- **Climbs come late with virtual gears**: the load waits while the legs slow, which on a
  climb they always do: half of a climb of 6 % after a descent of 6 % after some 27 s.
- **Real gears**: a hill brings up to 356 W in one order at speed, its own 2 % a second, with a
  brake that makes what it is told, and 463 W with one that makes 1.3 times as much (simulated:
  the most in ten times the scenes of the matrix). On
  flywheels under about 55 kg that is harsher than a road (1.8 times at 35 kg, 2.75 at 20).
- **How much a brake is off** is still learned as if the flywheel had 62 kg, and only from stretches
  with an even load, which a person on a light wheel seldom gives.
- **Races with climbs** are open since 26.12 by the owner's decision. In simulation they ask
  of a trainer what the same hills ask in a free ride (at 62 kg 61 W in one order either
  way). The reviewer's advice stands beside it: ride hills alone first; and on a trainer
  nobody has tried, no race on hills until it is known that it tells its speed.

- **The neutral roll-out before a race and its lead car** (the roll-out 26.12, reviewed
  independently 27.12; the car as a body with a shelter 27.12, reviewed independently the same day
  and landing with the conditions written into this section; **all of it simulated, none of it
  ridden**).
  - *What the car is* (`race/roll_out.rs`, `race/lead_car.rs`): a body on the road. Its rear is the
    line that nobody crosses. The first row rides 0.7 m behind it, and who gives clearly more than
    the pace (half of his FTP and 40 W more, or a fifth) goes past the others up to it, and is held
    there by his simulated bicycle alone, as on a wheel. It goes at the pace of his own bicycle at
    half his FTP in the shelter of a bunch, waits where a gap opens and stops where he stops, braking
    with 1.5 m/s² at most. That pace leaves its own shelter out: 63 W are enough right behind it for
    an FTP of 250 W, and some 90 W in the bunch.
  - *Its shelter* (`race/shelter.rs`), by the gap to its rear: 0.70 of the air at half a metre, 0.52
    at 3 m, 0.40 at 6, 0.28 at 10, 0.17 at 20, 0.12 at 30, 0.07 at 50, none from 100 m on; whole
    behind its width, half at 1.25 m aside. **All of it unverified**: from 20 m on it is what is
    remembered of a measurement behind a motorcycle, nearer it is judgement, and the 0.70 could be
    wrong by 0.15. It is put among the wheels ahead by the rule for several wheels (the best whole,
    the next a half, ...), and the most is 0.50 or what the car saves by itself. The bunch behind him
    adds its 0.14 to that, so who rides at the bumper before a bunch has 0.83, and in the first rows up
    to 0.86 (without a car a rider in the bunch came to 0.67 on the level). It was not set lower to
    spare the trainer: the review tried it at three quarters and at a half, which cures none of what
    is open below and makes the largest orders at the bumper larger for who sprints.
  - *At the flag* it drives off smoothly and always faster than the fastest rider: the gap is about
    1 m after 2 s, 7 m after 4 and 15 to 19 m after 6, whatever anybody gives. The shelter goes with
    it, over some 5 s and never in a step (0.05 in a tenth of a second at most). 500 m ahead the car
    is out of the race.
  - *What the trainer hears*: the gradient and the shelter, the car's in it. Not the car's speed, not
    that he is held, not the flag: the same shelters on an empty road give the very same orders, on
    flywheels of 5 to 62 kg, with a speed told or not, at -3, 0 and 4 %, for one who was right behind
    the car (`race/load/neutral.rs`). Without a roll-out every order is that of before, in value and
    in time (pinned with the numbers of the old code, both kinds of gears, three trainers).
  - *At the flag*, the largest order and the most in two seconds, in watts, without the car's shelter
    (the reviewed roll-out) and with it, in the very same scenes: 108 for each flywheel, he goes at 12
    moments from 4 s before the flag to 3 s after it, among 3, 8 and 14 others, a speed told, told a
    second late or not at all (`tests/rides/lead_car.rs`):

    | Gears, where he is | kg | 150 W | 300 W | 1200 W |
    |---|---|---|---|---|
    | Virtual, in the bunch | 5 | 20 / 20, now 21 / 25 | 64 / 156, now 69 / 154 | 80 / 195, now 63 / 170 |
    | | 10 | 20 / 21, now 21 / 28 | 69 / 179, now 62 / 161 | 68 / 200, now 76 / 165 |
    | | 20 | 18 / 20, now 19 / 28 | 61 / 172, now 62 / 168 | 61 / 179, now 72 / 203 |
    | Virtual, right behind the car | 5 | 60 / 119, now 61 / 149 | 62 / 145, now 61 / 155 | 149 / 307, now 80 / 246 |
    | | 10 | 61 / 127, now 60 / 155 | 62 / 145, now 61 / 169 | 119 / 255, now 76 / 236 |
    | | 20 | 61 / 130, now 60 / 150 | 59 / 147, now 60 / 164 | 92 / 252, now 64 / 224 |
    | Real, in the bunch | 5 | 17 / 17, now 17 / 20 | 131 / 175, now 90 / 161 | 212 / 410, now 163 / 326 |
    | | 10 | 17 / 17, now 17 / 20 | 102 / 152, now 75 / 181 | 154 / 377, now 118 / 257 |
    | | 20 | 17 / 17, now 17 / 20 | 89 / 152, now 62 / 185 | 118 / 292, now 112 / 307 |
    | Real, right behind the car | 5 | 62 / 111, now 69 / 134 | 66 / 153, now 73 / 171 | 212 / 512, now 72 / 322 |
    | | 10 | 63 / 123, now 68 / 151 | 67 / 160, now 69 / 171 | 204 / 476, now 70 / 305 |
    | | 20 | 61 / 137, now 70 / 160 | 66 / 174, now 74 / 169 | 151 / 406, now 69 / 308 |

    (Before there was no car to ride behind: there it is one who gives 250 W, held on his wheel or at
    the line.) So **on the level no single order is larger by more than 11 W, and the worst ones are
    smaller**: he leaves a wheel into what is left of the car's shelter. Over two seconds up to 33 W more come than
    before for who gives 150 or 300 W, above all from right behind the car, for there is more air to
    come back. That is the bound at work (60 W at once, 60 W a second), not beyond it. A car that opens
    the gap half as fast changes these figures by a few watts only, so it was not made slower.
  - *What he feels there*: from right behind the car the load goes on rising for 5 to 15 s, and he has
    to shift down: with 300 W his cadence falls to 48 rpm on 5 kg, 55 on 10 kg and 60 on 20 kg in
    virtual gears (55, 61 and 61 before). Five seconds into the race the load is still 20 to 38 % too
    light for him. Do not sprint at the flag on a first ride.
  - *On the way*: who stops has the field and the car standing before him, and the shelter of a car
    that stands goes with him into the first strokes, as less load. Who falls behind loses the car's
    air little by little. Who sprints from the grid with 1200 W: 61 W in one order in virtual gears, and
    403 W in real ones (466 before). From the grid with 300 W in real gears, 195 W (195).
  - *What it is for, on the level*: with 50 teeth on 14 the load is 2 to 5 % off the road's five
    seconds into the race for who rides with the field (1 to 65 % after a standing start). With 34 teeth
    **it teaches the gear less well than without the car's shelter**, for the brake has less to do: 18 to
    40 % off on light trainers that tell their speed (3 to 16 before), 28 to 30 % where none is told (25
    to 29), 30 to 56 % at 62 kg (18 to 37). It is who only turns his legs at some 50 W that teaches
    nothing; the gear is then learned within 5 to 15 s of the flag, when the air is back. The load is too
    light until then, never too heavy. A faster car does not help: the field waits for him as before.
  - *On a loop the roll-out is the end of the lap, and that can be a steep hill.* Of the nine
    worlds three end steeply: The Old Forest and Poster Country down about 10 %, The Balcony
    Road up 7 to 12 %. Down a hill the brake teaches no gear, and the car's shelter takes away some of
    the little load there is: in virtual gears he pushes against next to nothing for up to 26 s at a
    time in an even ride (25 before) and up to 28 s with 300 W (21), 49 s after a sprint from the
    grid (61). No order is larger than 71 W there (77 before), and
    `a_roll_out_down_a_hill_is_not_against_nothing` is still ignored as open. Up 12 % at 7 km/h air is
    nothing, and the car changes nothing in virtual gears (some 190 W to keep up; whoever gives less,
    the field goes with him). With REAL gears a lap that ends down a hill brings the known 2 % a second:
    302 to 308 W in one order, as before; and 300 W from the standstill up into 12 % bring **187 W for
    122**, in the first five seconds and on 5 kg (179 for 100 on 10 kg): he may ride past others now, so
    the steep part comes to him sooner. The car's shelter has no part in it: without any it is the same.
    So the first ride of a roll-out is on a level road, and a race in those three worlds is better begun
    with none until this is cured.
  - *Worse than before, open: where no speed is told*, with 34 teeth and a lap that ends down 3 %, one
    order of 84 to 93 W comes in virtual gears 1.5 s after the flag, on 10 and 20 kg (61 W before). The
    air that comes back as the car leaves is what teaches the gear, and the road is then told anew for
    the true one at a wheel that is faster than was thought: the open point "a trainer that tells no
    speed" (up to 160 W), which the car now brings to the flag
    (`a_gear_that_is_learned_as_the_car_leaves_is_no_blow`, ignored).
  - *Worse than before, open: real gears and a climb right after the flag.* With 350 W at the bumper
    and 6 % beginning at the flag, one order brings 284 W on average where it was 219: the known 2 % a
    second of real gears, on a wheel that the car's shelter has made faster. None of the nine worlds
    begins a race that way; an imported road can
    (`a_hill_after_the_flag_is_no_harder_for_who_was_behind_the_car`, ignored).
  - *Worse than before, open: clipping in again at the bumper as the car leaves, on a light wheel whose
    speed is told a second late.* The largest orders are what they were (445 W on 5 kg, 194 W on 10 kg),
    but they come more often: over 100 W in 44 of 350 scenes on 5 kg (25 before) and in 22 of 350 on
    10 kg (5). With a true speed, 73 W at most. It is the open point of a speed told late, which the
    car brings to the flag (`clipping_in_again_as_the_car_leaves_is_no_blow_on_a_light_wheel_told_late`, ignored).
  - *The first ride of it*: a level road for the roll-out AND for the first kilometre, virtual gears,
    in the bunch and not at the bumper, no sprint at the flag, and who takes a foot out near the flag
    pedals softly when he clips in again.
  - *The pace bar* (`race/pace.rs`) is for the eyes: no order is made of it. Its low word can linger:
    "The field waits for you" was seen to stay 75 s after the field was back at its own pace, and up a
    hill it comes to one who rides exactly what the wheel ahead asks.
  - *Open*: whether a real car shelters like this; whether losing it feels like the road or like a
    fault, above all on a light flywheel; whether 60 W are too little to ride behind it with pleasure.

## Never checked on real hardware

- Any trainer but a KICKR Core 2 with a Zwift Cog. On that one, only the first version of
  the gears, ERG and power matching were ridden. **The bound's later cures have not been
  ridden at all.**
- Whether a KICKR follows a changing wind resistance smoothly (a race, a shelter).
- Whether it says that another app took control, or takes a second request for control
  well while it holds a load.
- How soon it tells its speed after a reconnection; whether another trainer tells one.
- Whether being told the same road again every ten seconds can be felt.
- Negative slopes, slopes above about 7 %, the trainer's limit, the easiest gears on the
  flat.
- The resistance-level order of FTMS (its width is not settled).
- A computer that sleeps while an answer is awaited.
- Real Bluetooth on the ride's own thread (since 31.12, `architecture.md`, "The ride"): in
  simulation the orders of a ride are what they were; it was tried nowhere else.

## A trial of a trainer's own gears

Some trainers are said to take a gear ratio over a vendor's service and then do the gears
themselves. The protocol is the vendor's and unpublished, **and nothing of this is verified on
hardware**. Nothing in a ride uses it. One development command does, `coach gears-probe`
(`crates/coach-cli/src/commands/gears_probe/`). The bound above does **not** hold here: what the
firmware makes of a ratio is not known, and it is assumed to apply at once.

**The rule: nothing that may change the load is written while the legs are not known to be at
rest.** A load that stays does no harm: whoever stops pedalling is out of it. A write that changes
it under turning legs does, and for an unknown firmware no order of writes is safe. So there is
none: not in a step, not in a retry, not on the way out, not after `q` or Ctrl-C.

- **At rest** is known when the power meter has said 0 W, and cadence 0 if it counts the cranks,
  for 2 s, and was heard in the last 2.5 s; the trial itself waits for a word of just now. A
  trainer that says that the cranks turn forbids it. After "Pedal now" no word of rest is believed
  until turning was heard: a stuck meter is found out. What is not known counts as turning. The
  connection to the trainer refuses the write (`rest.rs`), whoever makes it, the release by FTMS
  too; requests to the vendor's service and reads are free.
- **What it does**, one step for each key: the hello and requests; the masses, a level road,
  another gear and then the neutral one (the bicycle's own: a trainer may follow only from the
  second ratio on, and is to follow before it is measured); neutral pedalled; 0.7 of it; then 1.1
  and 1.25 of it. For each gear: stop pedalling, the gear is told and read back (at most three
  times), pedal up to 60 rpm, half a minute is measured, stop. Neutral again after each.
- **Limits in the code**: no ratio outside 0.75 to 3.5, no harder gear before the measured power
  followed the easier one, none after one that was too heavy, and never a power. A bicycle's own
  gear above 3.5 (50 or 52 on 14) is told as 3.5, and no harder one is then tried.
- **Stop rules while he pedals**, by the power meter if there is one: more than 200 W; at speed,
  more than half above what the step should take (by the app's model, an approximation) for 3 s;
  neutral at more than half above the model; a cadence under 40 after over 50; no power heard for
  5 s; a message that does not decode; a lost link; `q`; Ctrl-C. Each has one consequence: "Stop
  pedalling", and nothing is written before he rests. Not to reach 50 rpm in 15 s is a finding
  about the gear, not a fault.
- **The way out** waits up to 20 s for rest. Then it tells neutral if that was pedalled and
  right, else the easiest gear that was, else none, and releases the trainer as the app does. If
  rest is not known it writes **nothing** and says to stop pedalling and pull the plug. It takes
  150 s at most.
- **What the person does**: feet still until it says "Pedal now"; start gently, for he starts in a
  gear that nobody knows; stop at any surprise. Pull the plug if it brakes on, or if it says so.
  **Switch the trainer off and on before the next ride**: a gear may stay stored. Use the power
  meter: without one the trainer judges itself, and is asked whether he rests.
- **What the rule does not cover**: a brake that follows a gear many seconds late, or changes when
  the link drops, changes under turning legs without a write: there are only the stop rules and
  his legs. And legs that start again on their own are seen only when the sensor tells.
- **In simulation only, never run on a trainer.** Three independent looks at an earlier form, which
  changed gears while he pedalled, each found a firmware that its order of writes hurt; hence the
  rule. This form needs its own independent look before a bike.
- **Left for later, separate trials**: gears changed while he pedals and how abrupt a shift is; a
  slope, its sign and its scale; a road told every second; an FTMS road or ERG while a ratio is
  set; a link lost while one is set; a change of chainring.

## Before you ride a new build

1. `./check` is green, and whatever changed the load has had its independent review.
2. Close every other app that uses the trainer.
3. Start with an ERG workout or a flat free ride at low power. No hills yet.
4. **With virtual gears, ease on at the foot of a descent**, the more so if a reading has
   just dropped out. Shift one gear at a time while you learn the feel.
5. After a pause, or when the trainer comes back, start pedalling softly.
6. On a trainer that nobody has tried read the next section first.
7. If the load jumps or does not let go: stop pedalling, pause or end the ride (that
   releases the trainer), and unplug the trainer if it still holds. Between rides there is
   "Release the trainer" in the app.
8. Report it with the ride's journal, **kept private**: it is personal data.

## The first ride on a trainer nobody has tried

For a trainer other than the one that was measured, above all a lighter one with a single
sprocket, where every ride is in virtual gears. From simulation, with flywheels of 5 to 20 kg.

**Before**

1. **Close every other app that can hold the trainer**, on every phone, tablet and computer in
   the room, its maker's app too. One that takes the trainer leaves you without a load, and
   not every trainer says so.
2. **Any chainring will do**, if the trainer tells its speed. With 50 or 52 teeth on a sprocket
   of 14 the gears are right from the start; with 34 or 36 they are far too light for the
   first 15 to 30 s of steady riding on the level, and right after that. If you can choose,
   take the large one for the first ride. **Never begin on a descent with a small chainring**:
   there may be hardly any load for as long as it lasts.
3. **Does it tell its speed?** The page of the devices does not say: it lists "Speed" for every
   trainer of this kind. A ride's journal does (`speed` samples of the trainer), and the
   development command `coach monitor`. If you do not know, ride as if it told none: the large
   chainring, no hard gear downhill.
4. Choose a level free ride. No hills, no race.

**What the learned flywheel asks of a first ride on a light trainer** (from its reviews of 27.12 and
28.12). All of it is unverified on any trainer:

- Open the ride and let the wheel stand for three seconds or more before the first turn: the weight is learned from a
  wheel that is told to stand and then to move. The large chainring, for with a small one the gears are far too light until the bicycle's own is learned.
- A level free ride, begun from a standstill, and no stop in its first half minute, so that the
  bicycle's gear and the wheel are learned. An easy gear on the bicycle itself.
- Afterwards see in the journal that a true speed was told, one that rises and falls with yours; and whether it
  has a line `flywheel`: then the next ride begins with what this one has shown. Until there is one every ride is as
  the first.
- Soft first turns after every stop, for ten seconds, and then harder little by little: **no stamp out of
  soft turns, also when the wheel is remembered from earlier rides**. That is where most of the larger orders with a
  memory were found.
- No stop on a descent, no sprint and no race until it has been ridden on the level and felt right.

**The first minute**

- The first load is light, about 50 W. All of it is there after 2 to 5 s, or after 6 to 10 if
  the trainer tells no speed, in steps of about 60 W and never in one blow.
- Pedal evenly for half a minute on the level before you judge the gears.
- In a ride's first half minute, before the gear on the trainer has been found, taking a foot
  out and going on can leave you with little to push against for some seconds (up to 7 or 8,
  rarely more down a hill). Pedal gently until it is back.
- After a pause, a coast or a lost link there is something to push against after 2 to 5 s, on the
  lightest wheels after up to 10. All of the load takes 6 to 10 s after a short stop, and 10 to 18 after
  one in which the wheel stood still. Pedal gently meanwhile; you may spin faster.
- Do not coast to the foot of a descent in a hard gear and then push hard.
- A light flywheel follows the road faster than a bicycle does: your cadence falls quickly
  where it gets steeper. Shift down.

**Then** a pause and a resume, some shifts, a gentle climb of 3 % and a gentle descent, in this
order, and only then hills. A race on hills only after hills ridden alone, and once the ride's
journal shows `speed` samples from the trainer.

**Stop pedalling, and end the ride**

- if a load comes in one blow;
- if there is nothing to push against for half a minute on the level, without a word on the
  screen;
- if a gear is still absurdly light or hard after a minute of even pedalling on the level.

Then unplug the trainer if it still holds, and report it with the ride's journal, kept
private.

**What nobody knows**: how such a trainer behaves with a slope of more than 12 or 15 %, which
it may not be able to make (the app asks for up to 16); whether it follows a changing wind;
whether it makes the wind and the rolling resistance that it is told at all.
