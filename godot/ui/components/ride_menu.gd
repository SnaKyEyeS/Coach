class_name RideMenu
extends VBoxContainer
## The ways into a ride from any screen, as the core offers them
## (`preparation.ride_offers`): the session that is next, a free ride, a workout
## of the rider's choosing. It says what was picked; the shell carries it out.

## A ride to prepare, as the core's `choose` takes it.
signal picked(choice: Variant)
signal workouts_wanted

## What it was made of, so that it is made anew only when that changes.
var offered: Array

var _take_focus := false


## With `take_focus` (opened by a key) the first entry has the keyboard at once.
func _init(offers: Array, take_focus := false) -> void:
	offered = offers
	_take_focus = take_focus
	add_theme_constant_override("separation", 6)
	for one: Dictionary in offers:
		_entry(CoreTypes.Offer.new(one))


## An offer without a command is the choice of a workout.
func _entry(offer: CoreTypes.Offer) -> void:
	if offer.about_text != null:
		add_child(UI.label(str(offer.about_text), "SmallMuted"))
	var ride: Variant = null if offer.command == null else offer.command.choose.ride
	# A session is a dictionary; a free ride and a race are their words.
	var key := "workouts" if ride == null else "next" if ride is Dictionary else str(ride)
	var button := UI.button(offer.label + ("…" if ride == null else ""), "Primary" if key == "next" else "Quiet",
		func() -> void:
			if ride == null:
				workouts_wanted.emit()
			else:
				picked.emit(ride), Tokens.BAR_BUTTON)
	button.alignment = HORIZONTAL_ALIGNMENT_LEFT
	button.text_overrun_behavior = TextServer.OVERRUN_TRIM_ELLIPSIS
	button.disabled = offer.refused_text != null
	button.tooltip_text = "" if offer.refused_text == null else str(offer.refused_text)
	button.set_meta("focus_key", "ride " + key)
	add_child(button)
	if _take_focus:
		_take_focus = false
		button.ready.connect(func() -> void: button.grab_focus())
