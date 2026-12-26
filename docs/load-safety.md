# The load's safety

For whoever reviews the physics next, and for whoever rides a new build. The state of
`develop` on 2026-12-25. **All figures are from simulation** unless it says otherwise.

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

Around it:

| Where | What |
|---|---|
| `coach-core/src/gears/` | The bound applied to a road in a virtual gear; the calculated wheel used where the trainer's speed is missing or cannot be true |
| `coach-session/src/machine/resistance/direct.rs` | Real gears and levels: slope rises 2 % a second, a brake level 10 % a second, the wind under the watt bound |
| `coach-session/src/machine/resistance/erg.rs`, `coach-core/src/control/` | ERG: light after an interruption (50 W at most), waits for cadence, grows in a few seconds; eases at low cadence |
| `coach-core/src/road_load.rs`, `physics.rs` | A shelter is a share of the air drag (`air_left`, one place), -0.07 to 1 |
| `coach-core/src/trainer.rs` | What is assumed of a trainer, because FTMS does not tell it |
| `coach-devices/src/control/ftms.rs` | One command at a time, the newest setting waits, restore after a loss, release |

Measured over many events in the simulator, one order adds up to about 75 W and a second up
to about 121 W, not exactly 60: the speed is told once a second and wind goes in steps.

## The rules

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
- **Nothing is learned while nobody rides** (the trim, the real gear, power matching).

## How it is tested today

| Test | What it sees |
|---|---|
| `coach-core/src/rise.rs` (tests in the file) | The bound and the wheel |
| `coach-core/src/gears/tests.rs`, `gears/tests/shelter.rs` | Virtual gears on the simulated trainer |
| `coach-core/src/control/session_tests.rs`, `power_match/tests*` | ERG and power matching |
| `coach-session/src/machine/tests.rs`, `tests/gears.rs` | The ride machine |
| `coach-session/src/machine/tests/shelter.rs`, `shelter/arriving.rs`, `shelter/hills.rs`, `shelter/trainers.rs` | Loads that arrive, hills by the road's measure, odd trainers |
| `coach-session/src/machine/tests/race/load.rs` | What a race tells the trainer |
| `coach-session/tests/session.rs` | The whole chain: session, device layer, simulated trainer |

The simulators: `coach-core/src/gears/sim.rs` (`RoadPlant`, a road trainer with a flywheel
**and a freewheel**; legs that give nothing stand still and the wheel runs on),
`coach-core/src/control/sim.rs` (ERG), and the simulated devices in
`coach-devices/src/transport/sim/`, which ride on the same `RoadPlant`.

A simulator can be wrong and hide a fault: it has happened here. Change it with the same
care as the rule.

### The permanent matrix (being written)

A matrix of events, kinds of gears and the device layer, asserting that the load never
jumps, so that the machine finds the next case. **In progress on another branch**; not in
`develop`.

## Found and cured, in brief

All in simulation: the load came in one order of some hundreds of watts, up to more than a
kilowatt, after a pause (worst after a sprint), after a trainer reconnected, at a descent's
end (at rest or pedalling softly), after another app let the trainer go, on a shift while
coasting, and when the trainer's wheel speed was missing or wrong. A setting could also
wait for good for an answer. There are tests for these.

## Open

- **Virtual gears: power, cadence and speed all silent for about 3.5 s just after a
  descent ends** (a dropped link at the wrong moment): 577 to 701 W in one order.
- **Single orders of 212 to 401 W in whole hilly races**, not traced.
- **Climbs come late with virtual gears**: the load waits while the legs slow, which on a
  climb they always do. A proposal (wait only below a low cadence, about 75 rpm) is not
  built.
- **Real gears**: somebody who gives little right after giving much meets a hill some 10 s
  later than before. Too little load, not a danger.
- **The trainer taken for some 15 s while the rider pushes on** against nothing: up to
  about 200 W in one order for a very strong rider.
- **A trainer that tells no speed**: the first cadence after a stop at 50 rpm or more, with
  the wheel running ahead, can bring some 400 W in one order.
- **A trainer that tells a wrong speed** (say two thirds) while braking for the true one:
  the wind of a lost wheel can come within a second.
- **Lighter flywheels** than the measured one: the road's pace is harsher than a road
  (about 1.8 times at 35 kg, 2.75 at 20 kg).
- From the last review, not done: a test for a first cadence of 20 and 45 rpm; no "Trainer
  does not respond" in the first two seconds while the trainer is known to be taken; a full
  second between the control's putting back and the ride's next step (two orders add up to
  105 to 121 W); releases and requests after a new link at the slow pace; about 104 W in the
  first order with real gears after a refusal.
- Races with climbs were refused at Start because of these until 26.12; the owner opened
  them then (`decisions.md`).

## Never checked on real hardware

- Any trainer but a KICKR Core 2 with a Zwift Cog. On that one, only the first version of
  the gears, ERG and power matching were ridden. **The bound's later cures have not been
  ridden at all.**
- Whether a KICKR follows a changing wind resistance smoothly (a race, a shelter).
- Whether it says that another app took control, or takes a second request for control
  well while it holds a load.
- How soon it tells its speed after a reconnection; whether another trainer tells one.
- Negative slopes, slopes above about 7 %, the trainer's limit, the easiest gears on the
  flat.
- The resistance-level order of FTMS (its width is not settled).
- A computer that sleeps while an answer is awaited.

## Before you ride a new build

1. `./check` is green, and whatever changed the load has had its independent review.
2. Close every other app that uses the trainer.
3. Start with an ERG workout or a flat free ride at low power. No hills yet.
4. **With virtual gears, ease on at the foot of a descent**, the more so if a reading has
   just dropped out. Shift one gear at a time while you learn the feel.
5. After a pause, or when the trainer comes back, start pedalling softly.
6. On a trainer that nobody has tried: find out whether it tells a speed (in the ride's
   journal, `speed` samples of the trainer; the development command `coach monitor` should
   show it too: unverified).
7. If the load jumps or does not let go: stop pedalling, pause or end the ride (that
   releases the trainer), and unplug the trainer if it still holds. Between rides there is
   "Release the trainer" in the app.
8. Report it with the ride's journal, **kept private**: it is personal data.
