class_name Format
## Turns values the core gives into words. Only formatting happens here: no
## number is derived from others. Lengths of time come from the core as text.

const DASH := "–"


static func has(value: Variant) -> bool:
	return value != null and not (value is String and value.is_empty())


## A text the core may leave out: `str(null)` would show "<null>".
static func text(from: Dictionary, key: String, fallback := "") -> String:
	var value: Variant = from.get(key)
	return fallback if value == null else str(value)


## A whole number with its unit, or a dash.
static func whole(value: Variant, unit := "") -> String:
	if value == null:
		return DASH
	var text := str(int(round(float(value))))
	return text if unit.is_empty() else text + " " + unit


static func one_decimal(value: Variant) -> String:
	if value == null:
		return DASH
	var text := "%.1f" % float(value)
	# What rounds to nothing is not below it.
	return "0.0" if text == "-0.0" else text


## The text of a span of the wire, or nothing.
static func span(value: Variant) -> String:
	return str(value.get("text", "")) if value is Dictionary else ""


## A number as short as it can be: 60, not 60.0.
static func plain(value: Variant) -> String:
	if value == null:
		return ""
	var number := float(value)
	return str(int(number)) if number == floorf(number) else str(snappedf(number, 0.1))
