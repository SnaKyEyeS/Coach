class_name Slots
## The children of a box made and kept by name, for what is drawn in place: a
## child is made once and stays while its slot is asked for, so that a press in
## flight on it and the keyboard on it are never lost; it is freed when its slot
## goes. Each child is then told what it says, which has to cost nothing where
## nothing has changed.

const SLOT := "slot"


## `wanted` are [slot, make: Callable() -> Control, tell: Callable(Control)] in
## order; a null entry is nothing.
static func fill(box: Node, wanted: Array) -> void:
	var slots := {}
	for one: Variant in wanted:
		if one != null:
			slots[one[0]] = true
	var there := {}
	for child in box.get_children():
		var slot := str(child.get_meta(SLOT, ""))
		if slots.has(slot):
			there[slot] = child
		else:
			box.remove_child(child)
			child.queue_free()
	var place := 0
	for one: Variant in wanted:
		if one == null:
			continue
		var child: Control = there.get(one[0])
		if child == null:
			child = (one[1] as Callable).call()
			child.set_meta(SLOT, one[0])
			box.add_child(child)
		if child.get_index() != place:
			box.move_child(child, place)
		(one[2] as Callable).call(child)
		place += 1
