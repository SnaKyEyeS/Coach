class_name SettingsPage
extends Screen
## A page under the top bar's "Settings": they share one column, and their names
## stand where a title does, to switch between them. To add one: extend this,
## give `page` the content, and add a line to `PAGES`.

## [id, name, script], in the order of the names. The first is the one the top
## bar's entry opens.
const PAGES := [
	["settings", "General", "res://ui/screens/settings/settings_screen.gd"],
	["rider", "Rider", "res://ui/screens/rider/rider_screen.gd"],
	["devices", "Devices", "res://ui/screens/devices/devices_screen.gd"],
	["coach_settings", "Coach", "res://ui/screens/settings/coach_settings_screen.gd"],
]


## The script of the page with this id, or "".
static func script_of(id: String) -> String:
	for entry: Array in PAGES:
		if entry[0] == id:
			return entry[2]
	return ""


static func ids() -> Array:
	return PAGES.map(func(entry: Array) -> String: return entry[0])


func page_width() -> String:
	return "wide"


func escape() -> void:
	shell.go("home")


## `content` under the names; `at_right` stands at the right end of their line.
func page(content: Control, at_right: Array = []) -> Control:
	var titles := TitleSwitch.new(PAGES, shell.screen_name)
	titles.chosen.connect(_switch)
	var head := UI.hbox(12, [UI.expand(titles)] + at_right)
	var scroll := UI.scroll(UI.margin(UI.vbox(16, [head, content]), 24, 24))
	# The column is as wide on a page that scrolls as on one that does not.
	scroll.vertical_scroll_mode = ScrollContainer.SCROLL_MODE_RESERVE
	scroll.set_meta("scroll_key", "page")
	return scroll


## The keyboard, if a name had it, is on that name of the page that comes.
func _switch(to: String) -> void:
	var held := get_viewport().gui_get_focus_owner()
	var had_it := held != null and is_ancestor_of(held)
	var is_ring_shown := had_it and held.has_focus(true)
	var navigation := shell
	navigation.go(to)
	if had_it:
		KeptFocus.give_back(navigation.screen, KeptFocus.on("title " + to, is_ring_shown))
