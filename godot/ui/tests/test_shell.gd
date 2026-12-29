extends TestCase


func test_navigation_between_the_pages() -> void:
	var stage := await open()
	for page in [["Settings", "settings"], ["Rider", "rider"], ["Devices", "devices"], ["Workouts", "workouts"],
			["Calendar", "calendar"]]:
		check(stage.press(page[0]), page[0])
		await stage.frames()
		equal(stage.shell.screen_name, page[1], "screen")


func test_zoom_keys_go_through_the_core() -> void:
	var stage := await open()
	stage.key(KEY_EQUAL, true)
	await stage.frames()
	equal(stage.fixture.sent[-1], {"zoom": {"zoom": "in"}}, "in")
	equal(stage.zoom, 1.1, "applied")
	stage.key(KEY_MINUS, true)
	await stage.frames()
	equal(stage.zoom, 1.0, "out")
	stage.key(KEY_EQUAL, true)
	await stage.frames()
	stage.key(KEY_0, true)
	await stage.frames()
	equal(stage.zoom, 1.0, "reset")
	stage.fixture.set_setting("interface.zoom", 300)
	await stage.frames()
	equal(stage.zoom, 1.75, "never beyond what the layouts hold")


func test_theme_follows_the_setting() -> void:
	var stage := await open(Vector2i(1440, 900), "mockup", "ready", "")
	stage.fixture.set_setting("interface.theme", "light")
	await stage.frames()
	check(not Tokens.dark, "light")
	stage.fixture.set_setting("interface.theme", "dark")
	await stage.frames()
	check(Tokens.dark, "dark")


func test_connecting_and_lost_are_said() -> void:
	var stage := await open(Vector2i(1440, 900), "mockup", "connecting")
	check(stage.texts().contains("Connecting…"), "connecting")
	check(stage.texts().contains("Loading…"), "no invented content")
	stage.fixture.set_status("ready")
	await stage.frames(5)
	check(stage.texts().contains("Friday 25 December"), "then the home page")
	stage.fixture.set_status("lost")
	await stage.frames(5)
	check(stage.texts().contains("Connection lost"), "lost")
	check(stage.texts().contains("Friday 25 December"), "what was there stays")


func test_a_refused_command_is_said() -> void:
	var stage := await open()
	stage.fixture.fail_with = "A ride is in progress."
	stage.core.act("show_this_week")
	await stage.frames()
	check(stage.texts().contains("A ride is in progress."), "the failure")


func test_tab_gives_the_keyboard_to_the_first_control() -> void:
	var stage := await open()
	stage.key(KEY_TAB)
	await stage.frames()
	var focused := stage.gui_get_focus_owner()
	equal(str(focused.get_meta("focus_key", "")) if focused else "nothing", "home", "the mark, which is the way home")


func test_idle_screens_ask_for_no_processing() -> void:
	var stage := await open()
	for node in stage.shell.find_children("*", "", true, false):
		check(not node.is_processing(), "%s processes while idle" % node.name)
		break
	var busy := stage.shell.find_children("*", "", true, false).filter(
		func(n: Node) -> bool: return n.is_processing())
	equal(busy.size(), 0, "nothing processes on the home screen")


func test_text_colours_contrast_enough() -> void:
	for dark in [true, false]:
		Tokens.dark = dark
		for ink in ["text", "muted", "accent", "good", "warning", "bad_text", "heart", "power", "text_soft"]:
			for ground in ["bg", "panel", "day", "card"]:
				var ratio := _contrast(Tokens.c(ink), Tokens.c(ground))
				check(ratio >= 4.5, "%s on %s, dark=%s: %.2f" % [ink, ground, dark, ratio])
		for ground in ["card_head", "today"]:
			check(_contrast(Tokens.c("text_soft"), Tokens.c(ground)) >= 4.5, "soft on " + ground)
		for zone in range(1, 8):
			check(_contrast(Tokens.zone_ink(zone), Tokens.c("bg")) >= 4.5, "zone %d ink, dark=%s" % [zone, dark])
		check(_contrast(Tokens.c("on_accent"), Tokens.c("accent")) >= 4.5, "on accent, dark=%s" % dark)
	Tokens.dark = true
	checks += 1


func _contrast(a: Color, b: Color) -> float:
	var la := a.srgb_to_linear().get_luminance()
	var lb := b.srgb_to_linear().get_luminance()
	return (maxf(la, lb) + 0.05) / (minf(la, lb) + 0.05)


func test_markdown() -> void:
	equal(Markdown.to_bbcode("A **b** c"), "A [b]b[/b] c", "bold")
	equal(Markdown.to_bbcode("- one\n- two\n\nend"), "[ul]one\ntwo[/ul]\n\nend", "list")
	equal(Markdown.to_bbcode("1. one"), "[ul bullet=1.]one[/ul]", "numbered")
	equal(Markdown.to_bbcode("3. c\n4. d\n\n5. e"), "[ul bullet=3.]c[/ul]\n[ul bullet=4.]d[/ul]\n\n[ul bullet=5.]e[/ul]",
		"numbers are those written")
	equal(Markdown.to_bbcode("- a\n  - b\n  - c\n- d"), "[ul]a\n[ul]b\nc[/ul]\nd[/ul]", "one level inside")
	equal(Markdown.to_bbcode("1. a\n   - b\n2. c"), "[ul bullet=1.]a\n[ul]b[/ul][/ul]\n[ul bullet=2.]c[/ul]",
		"bullets under a number")
	equal(Markdown.to_bbcode("- a\n\t1. b\n    - deeper"), "[ul]a\n[ul bullet=1.]b[/ul]\n[ul]deeper[/ul][/ul]",
		"tabs, and no third level")
	equal(Markdown.to_bbcode("  - alone"), "[ul]alone[/ul]", "indented with nothing over it")
	equal(Markdown.to_bbcode("half **b"), "half **b", "unfinished mark")
	equal(Markdown.to_bbcode("[x]"), "[lb]x]", "brackets")
