class_name Dates
## The little date arithmetic with which the fixtures move through the calendar.

const DAY := 86400
const MONTHS := ["January", "February", "March", "April", "May", "June", "July",
	"August", "September", "October", "November", "December"]


static func _unix(date: String) -> int:
	return int(Time.get_unix_time_from_datetime_string(date + "T12:00:00"))


static func _text(unix: int) -> String:
	return Time.get_datetime_string_from_unix_time(unix).left(10)


static func add_days(date: String, days: int) -> String:
	return _text(_unix(date) + days * DAY)


## The first day of the month so many months from that of `date`.
static func month_start(date: String, months := 0) -> String:
	var year := int(date.substr(0, 4))
	var month := int(date.substr(5, 2)) - 1 + months
	year += floori(month / 12.0)
	return "%04d-%02d-01" % [year, posmod(month, 12) + 1]


## "December 2026"
static func month(date: String) -> String:
	return "%s %s" % [MONTHS[int(date.substr(5, 2)) - 1], date.left(4)]
