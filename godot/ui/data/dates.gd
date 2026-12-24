class_name Dates
## The little date arithmetic that moving through the calendar needs.

const DAY := 86400


static func _unix(date: String) -> int:
	return int(Time.get_unix_time_from_datetime_string(date + "T12:00:00"))


static func _text(unix: int) -> String:
	return Time.get_datetime_string_from_unix_time(unix).left(10)


static func add_days(date: String, days: int) -> String:
	return _text(_unix(date) + days * DAY)


## The Monday on or before a day.
static func monday(date: String) -> String:
	var weekday: int = Time.get_datetime_dict_from_unix_time(_unix(date)).weekday
	return add_days(date, -((weekday + 6) % 7))


## The first day of the month so many months from that of `date`.
static func month_start(date: String, months := 0) -> String:
	var year := int(date.substr(0, 4))
	var month := int(date.substr(5, 2)) - 1 + months
	year += floori(month / 12.0)
	return "%04d-%02d-01" % [year, posmod(month, 12) + 1]
