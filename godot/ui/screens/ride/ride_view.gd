extends Control
## What the ride screen needs of an arrangement: the plain one, or the one over a
## world. It is given the core's states as they are and computes nothing.

## The place behind, if there is one.
var world: WorldSlot
## Whether the zones are shown as time spent in each.
var by_time := false


func show_setup(_set_up: Dictionary) -> void:
	pass


func show_live(_live: Dictionary) -> void:
	pass


## The content of `ride_road.road`, or {} while there is none.
func show_road(_road: Dictionary) -> void:
	pass


## The content of `ride_curve.ride`, or {} while there is none.
func show_curve(_curve: Dictionary) -> void:
	pass


## The content of `ride_race.race`, or {} in a ride that is no race.
func show_race(_race: Dictionary) -> void:
	pass


## The content of `race_field`: where the riders of a race are.
func show_field(_field: Dictionary) -> void:
	pass


## Numbers the core no longer confirms are shown faded.
func set_stale(_stale: bool) -> void:
	pass


func toggle_zones() -> void:
	pass
