extends RefCounted
## The keys of a ride, the same on both screens: one table for what a key does,
## for what the buttons say of theirs and for what is told in a pause.

const Action := CoreTypes.Action

## Space pauses and goes on, Z switches the zone bar; these send what the core
## offers for their action.
const ACTIONS := {
	KEY_UP: Action.HARDER, KEY_RIGHT: Action.HARDER,
	KEY_DOWN: Action.EASIER, KEY_LEFT: Action.EASIER,
	KEY_N: Action.SKIP, KEY_B: Action.BACK, KEY_E: Action.EXTEND, KEY_P: Action.SWITCH_POWER,
}
## In a ride with gears the arrows and G are the gears' instead.
const GEARS := {
	KEY_UP: Action.SHIFT_UP, KEY_DOWN: Action.SHIFT_DOWN, KEY_RIGHT: Action.LARGER_CHAINRING,
	KEY_LEFT: Action.SMALLER_CHAINRING, KEY_G: Action.CHOOSE_SHIFTING,
}

const PAUSE_HINT := "Space"
const END_HINT := "Esc"
const SKIP_HINT := "N"
const EASIER_HINT := "− ↓"
const HARDER_HINT := "+ ↑"


## The keys that do something with these gears: what the core offers, now or at
## another moment of the sequence. None for null.
static func gear_keys(gears: CoreTypes.LiveGears, gap: String, ring: String, mode: String) -> PackedStringArray:
	var keys := PackedStringArray()
	if gears != null:
		var actions: Array = gears.offers.map(func(one: CoreTypes.Offer) -> String: return one.action)
		keys.append("↑ ↓" + gap + "shift")
		if Action.LARGER_CHAINRING in actions:
			keys.append("← →" + gap + ring)
		if Action.CHOOSE_SHIFTING in actions:
			keys.append("G" + gap + mode)
	return keys
