extends TestCase
## The mark in the top bar stands where the name did.


func _mark(stage: Stage) -> Logo:
	var found := stage.shell.find_children("*", "TextureRect", true, false).filter(
		func(n: Node) -> bool: return n is Logo)
	equal(found.size(), 1, "one mark")
	return found[0]


func test_the_mark_is_called_coach() -> void:
	var stage := await open()
	var mark := _mark(stage)
	equal([mark.accessibility_name, mark.tooltip_text], ["Coach", "Coach"], "its name")
	check(mark.is_visible_in_tree() and mark.size.y <= Tokens.BAR_BUTTON, "in the bar's height: %s" % mark.size)
	check(stage.find_text("Coach", stage.shell.get(&"_top")) == null, "the word is gone")


func test_each_theme_has_the_mark_that_reads_on_it() -> void:
	var stage := await open(Vector2i(1440, 900), "mockup", "ready", "dark")
	equal(_mark(stage).texture, Logo.BARE, "no tile on dark")
	stage = await open(Vector2i(1440, 900), "mockup", "ready", "light")
	var tiled := _mark(stage).texture as AtlasTexture
	check(tiled != null and tiled.atlas == Logo.TILED, "the tile on light")
