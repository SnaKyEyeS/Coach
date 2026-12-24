class_name Format
## Turns values the core gives into words. Only formatting happens here: no
## number is derived from others. Lengths of time come from the core as text.

const MONTHS := ["January", "February", "March", "April", "May", "June", "July",
	"August", "September", "October", "November", "December"]
const WEEKDAYS := ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"]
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
	return DASH if value == null else "%.1f" % float(value)


## A distance in metres as "31 km".
static func km(metres: Variant) -> String:
	return "" if metres == null else "%d km" % int(round(float(metres) / 1000.0))


## The text of a span of the wire, or nothing.
static func span(value: Variant) -> String:
	return str(value.get("text", "")) if value is Dictionary else ""


## A number as short as it can be: 60, not 60.0.
static func plain(value: Variant) -> String:
	if value == null:
		return ""
	var number := float(value)
	return str(int(number)) if number == floorf(number) else str(snappedf(number, 0.1))


static func _parts(date: String) -> Dictionary:
	return Time.get_datetime_dict_from_datetime_string(date.left(10) + "T12:00:00", true)


## The time of day of a moment, here: "19:00".
static func clock_time(unix_ms: Variant) -> String:
	var bias := int(Time.get_time_zone_from_system().bias)
	var p := Time.get_datetime_dict_from_unix_time(int(float(unix_ms) / 1000.0) + bias * 60)
	return "%02d:%02d" % [p.hour, p.minute]


## "7 Dec 2026"
static func date(day: String) -> String:
	var p := _parts(day)
	return "%d %s %d" % [p.day, MONTHS[p.month - 1].left(3), p.year]


## "Sat 3 Apr 2027"
static func weekday_date(day: String) -> String:
	var p := _parts(day)
	return "%s %s" % [WEEKDAYS[p.weekday], date(day)]


## "December 2026"
static func month(day: String) -> String:
	var p := _parts(day)
	return "%s %d" % [MONTHS[p.month - 1], p.year]
