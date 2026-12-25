extends Object
## One of several offers, side by side: the chosen one filled, a refused one not
## to be pressed, each with what the core says of it when pointed at.


## `picked(offer)` is told of one that is pressed and does not hold already.
static func make(offers: Array[CoreTypes.Offer], height: int, picked: Callable, enabled := true) -> Segmented:
	var options: Array = []
	var chosen := ""
	for i in offers.size():
		options.append([str(i), offers[i].label])
		if offers[i].is_chosen:
			chosen = str(i)
	var segments := Segmented.new(options, chosen, height)
	var buttons := segments.find_children("*", "Button", true, false)
	for i in buttons.size():
		var button := buttons[i] as Button
		button.disabled = not enabled or offers[i].refused_text != null
		var told: Variant = offers[i].refused_text if offers[i].refused_text != null else offers[i].about_text
		button.tooltip_text = "" if told == null else str(told)
	segments.chosen.connect(func(value: String) -> void:
		var offer := offers[int(value)]
		if not offer.is_chosen:
			picked.call(offer))
	return segments
