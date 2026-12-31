class_name TakeProfileButton
extends Button
## The press that reads the rider's figures at the other side, once, in the
## core's words; while they are read it says so and cannot be pressed. What
## differs comes back as a proposal, and that nothing does as a notice. Only
## with an account. Reads `sync`, and changes itself alone: the page is not made
## anew for it.

var core: CoreProxy


func _init(from: CoreProxy) -> void:
	core = from
	name = "TakeProfile"
	theme_type_variation = "Quiet"
	custom_minimum_size.y = 32
	size_flags_vertical = Control.SIZE_SHRINK_CENTER
	mouse_default_cursor_shape = Control.CURSOR_POINTING_HAND
	set_meta("focus_key", "take profile")
	pressed.connect(_take)


func _ready() -> void:
	core.changed.connect(_on_changed)
	_say()


func _on_changed(area: String) -> void:
	if area == "sync":
		_say()


func _offer() -> Variant:
	return core.object("sync").get("take_profile")


func _say() -> void:
	var offer: Variant = _offer()
	visible = offer != null
	if offer == null:
		return
	text = str(offer.label)
	disabled = offer.refused_text != null
	tooltip_text = Format.text(offer, "refused_text")


func _take() -> void:
	var offer: Variant = _offer()
	if offer == null or offer.command == null:
		return
	var proxy := core
	var result: Dictionary = await proxy.send(offer.command)
	if not result.get("ok", false):
		var failure: Dictionary = result.get("failure", {})
		proxy.failed.emit(str(failure.get("message", CoreProxy.REFUSED)))
