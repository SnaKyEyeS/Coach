extends TestCase
## The mark in the top bar stands where the name did.


func _mark(stage: Stage) -> Logo:
	var found := stage.shell.find_children("*", "TextureRect", true, false).filter(
		func(n: Node) -> bool: return n is Logo)
	equal(found.size(), 1, "one mark")
	return found[0]


func test_the_mark_is_the_button_home() -> void:
	var stage := await open()
	var mark := _mark(stage)
	var button := mark.get_parent().get_parent() as Button
	equal([button.accessibility_name, button.tooltip_text], ["Home", "Home"], "its name")
	check(mark.is_visible_in_tree() and mark.size.y <= Tokens.BAR_BUTTON, "in the bar's height: %s" % mark.size)
	check(button.focus_mode == Control.FOCUS_ALL, "reached by the keyboard")
	stage.shell.go("plans")
	await stage.frames()
	(_mark(stage).get_parent().get_parent() as Button).pressed.emit()
	await stage.frames()
	equal(stage.shell.screen_name, "home", "it goes home")
	check(stage.find_text("Coach", stage.shell.get(&"_top")) == null, "the word is gone")


## The colour drawn at a place of the file, given in its 128 units.
func _colour(mark: Logo, x: float, y: float) -> String:
	var at := (Vector2(x, y) - Vector2(8, 8)) * Logo.SHARPNESS
	return "#" + mark.texture.get_image().get_pixelv(Vector2i(at)).to_html(false)


func test_each_theme_has_the_mark_that_reads_on_it() -> void:
	var stage := await open(Vector2i(1440, 900), "mockup", "ready", "dark")
	equal([_colour(_mark(stage), 36, 50), _colour(_mark(stage), 20, 108)], [Logo.WHEEL, Logo.PALE_GREY],
		"on dark, as the file has it")
	stage = await open(Vector2i(1440, 900), "mockup", "ready", "light")
	equal([_colour(_mark(stage), 36, 50), _colour(_mark(stage), 20, 108)],
		["#" + Tokens.c("text").to_html(false), Logo.DEEP_GREY], "on light, a dark wheel and deeper slices")
	equal(_mark(stage).texture.get_image().get_pixel(1, 1).a, 0.0, "and no tile: its corner is clear")
