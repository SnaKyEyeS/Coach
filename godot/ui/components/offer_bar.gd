class_name OfferBar
extends VBoxContainer
## What the core offers to do, a button for each, in its words: the button sends
## the offer's command as it is. A refused one stands disabled with the core's
## sentence, the advised one and the chosen one are marked, and one that is to be
## confirmed asks first. Where a command needs something from the rider, the
## screen is told with `wanted`.

## The rider has to give something first: `action` is a word of `CoreTypes.Action`.
signal wanted(action: String)
## The command of `action` is about to be sent.
signal sending(action: String)

## What `asking` holds of an open question.
const ASKED := 1
const ASKED_NOW := 2

var _offers: Array[CoreTypes.Offer]
var _core: CoreProxy
var _about := ""
var _asking: Dictionary
var _enabled := true
var _answered: Callable
## Above 0, the buttons stand one under another, this high: a dialog's.
var _tall := 0.0
## Slim links, for what is rarely done.
var _quiet := false
## The offers' `about_text` is left out: a slim line has no room under a button.
var _bare := false
## The action that stands out when the core advises none.
var _lead := ""
## A question takes the place of the whole row, on one line.
var _lined := false
## The sentences already under a button: one reason for two is said once.
var _said := {}


## `about` tells apart the buttons of one bar from those of another: an address.
## `asking` keeps which question is open; a screen that is made anew gives the
## same one again. Without the core (`enabled` false) nothing can be pressed.
## `answered(action, result)` hears what the core said to a command: it is the
## screen's, since the bar may be gone by then.
func _init(offers: Array[CoreTypes.Offer], core: CoreProxy, about := "", asking := {},
		enabled := true, answered := Callable()) -> void:
	_offers = offers
	_core = core
	_about = about
	_asking = asking
	_enabled = enabled
	_answered = answered
	add_theme_constant_override("separation", 6)
	_compose()


## Lays the buttons out as a dialog's, one under another, and gives the lead to
## `lead` if the core advises none of them.
func stacked(height: float, lead := "") -> OfferBar:
	_tall = height
	_lead = lead
	add_theme_constant_override("separation", 12)
	_remake()
	return self


## For a row near the foot of a screen: a question takes the row's place, on one
## line, so that nothing below it moves.
func in_a_line() -> OfferBar:
	_lined = true
	_remake()
	return self


## For a slim line: the buttons, and a refused one's sentence, but not what goes
## with an offer besides.
func without_asides() -> OfferBar:
	_bare = true
	_remake()
	return self


## For what is rarely done: slim links in a row, and a question takes their place.
func quiet() -> OfferBar:
	_quiet = true
	add_theme_constant_override("separation", 2)
	_remake()
	return self


## Takes back the question that is asked here; true if there was one.
func take_back() -> bool:
	if not is_visible_in_tree():
		return false
	for offer in _offers:
		if _asking.erase(_key(offer)):
			_remake()
			return true
	return false


## The name the keyboard and the tests know a button by.
static func key_of(offer: CoreTypes.Offer, about: String, with_label := false) -> String:
	var parts := PackedStringArray([offer.action])
	# Where one action is offered in two ways, the words tell them apart.
	if offer.action == CoreTypes.Action.USE_AS or with_label:
		parts.append(offer.label)
	if about:
		parts.append(about)
	return " ".join(parts)


func _key(offer: CoreTypes.Offer) -> String:
	var twins := _offers.filter(func(one: CoreTypes.Offer) -> bool: return one.action == offer.action)
	return key_of(offer, _about, twins.size() > 1)


func _compose() -> void:
	_said.clear()
	if _tall > 0.0:
		_compose_stacked()
		return
	if _lined or _quiet:
		for offer in _offers:
			if _asking.get(_key(offer), false):
				add_child(_question(offer))
				return
	var buttons := UI.flow(20 if _quiet else 8)
	add_child(buttons)
	for offer in _offers:
		buttons.add_child(_button(offer))
	for offer in _offers:
		_tell(offer)
		if _asking.get(_key(offer), false):
			add_child(_question(offer))


## Each with its own sentences under it; its question takes its place.
func _compose_stacked() -> void:
	for offer in _offers:
		if _asking.get(_key(offer), false):
			add_child(_question(offer))
		else:
			add_child(_button(offer))
			_tell(offer, HORIZONTAL_ALIGNMENT_CENTER)


func _button(offer: CoreTypes.Offer) -> Button:
	var advised := _offers.any(func(one: CoreTypes.Offer) -> bool: return one.is_advised)
	var is_first := offer.is_advised or not advised and offer.action == _lead
	var variation := "Primary" if is_first else "NavCurrent" if offer.is_chosen else ""
	var height: float = _tall if _tall > 0.0 else Tokens.TARGET
	if _quiet:
		variation = "Link"
		height = 24.0
	var button := UI.button(offer.label, variation, _press.bind(offer), height)
	button.set_meta("focus_key", _key(offer))
	# A dialog's buttons come up where something else was pressed.
	if _tall > 0.0:
		SafeAnswers.guard(button, true)
	button.disabled = not _enabled or offer.refused_text != null
	# The one that already holds has nothing to send.
	if offer.is_chosen:
		button.mouse_default_cursor_shape = Control.CURSOR_ARROW
	return button


func _tell(offer: CoreTypes.Offer, align := HORIZONTAL_ALIGNMENT_LEFT) -> void:
	for sentence: Variant in [null if _bare else offer.about_text, offer.refused_text]:
		if sentence != null and not _said.has(sentence):
			_said[sentence] = true
			var line := UI.paragraph(str(sentence), "SmallMuted", 1.4)
			line.horizontal_alignment = align
			# What is refused, and in a row also what goes with the advised one,
			# is to be noticed; a dialog's advised one stands out already.
			if sentence == offer.refused_text or offer.is_advised and _tall <= 0.0:
				line.add_theme_color_override("font_color", Tokens.c("warning"))
			add_child(line)


func _question(offer: CoreTypes.Offer) -> Control:
	var key := _key(offer)
	var yes := UI.button(offer.label, "Primary", func() -> void:
		_asking.erase(key)
		_remake()
		_send(offer), 32.0 if _quiet else Tokens.TARGET)
	yes.set_meta("focus_key", "yes " + key)
	var no := UI.button("Cancel", "", func() -> void:
		_asking.erase(key)
		_remake(), 32.0 if _quiet else Tokens.TARGET)
	no.set_meta("focus_key", "no " + key)
	var words := UI.paragraph(str(offer.confirm_text), "", 1.4)
	# The keyboard goes to "Cancel" when the question first appears.
	var is_new: bool = _asking[key] == ASKED_NOW
	_asking[key] = ASKED
	if not _lined:
		if _tall > 0.0:
			SafeAnswers.pair(no, yes, true)
		return UI.vbox(6, [words, SafeAnswers.row(no, yes, 8, is_new)])
	SafeAnswers.pair(no, yes, _tall > 0.0)
	if is_new:
		SafeAnswers.focus(no)
	words.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	return UI.hbox(8, [UI.expand(words), no, yes])


func _remake() -> void:
	UI.clear(self)
	_compose()


func _press(offer: CoreTypes.Offer) -> void:
	if offer.is_chosen:
		return
	if offer.confirm_text != null:
		_asking[_key(offer)] = ASKED_NOW
		_remake()
	elif offer.command == null:
		wanted.emit(offer.action)
	else:
		_send(offer)


func _send(offer: CoreTypes.Offer) -> void:
	if offer.command == null:
		wanted.emit(offer.action)
	else:
		sending.emit(offer.action)
		_carry_out(_core, offer.command, offer.action, _answered)


## Static, so that it hears the answer also when the page was made anew.
static func _carry_out(core: CoreProxy, command: Variant, action: String, answered: Callable) -> void:
	var result: Dictionary = await core.send(command)
	if not result.get("ok", false):
		var failure: Dictionary = result.get("failure", {})
		core.failed.emit(str(failure.get("message", CoreProxy.REFUSED)))
	if answered.is_valid():
		answered.call(action, result)
