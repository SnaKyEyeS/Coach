class_name Shell
extends Control
## The window's content: the top bar, the screen, the device bar, and what lies
## above them. It owns navigation, the theme, the zoom and the keys that work
## everywhere. It does not know its window: `main.gd` (or a capture) scales it.

signal zoom_wanted(factor: float)
## Told before the screen named is made: whatever must give way to it does now.
signal going(to: String)
## The window may close now: see `request_close`.
signal close_wanted
## Another session is outlined as the one that was moved, or none any more.
signal moved_changed

const SCREENS := {
	"home": "res://ui/screens/home/home_screen.gd",
	"calendar": "res://ui/screens/calendar/calendar_screen.gd",
	"start": "res://ui/screens/start/start_screen.gd",
	"ride": "res://ui/screens/ride/ride_screen.gd",
	"recover": "res://ui/screens/recover/recover_screen.gd",
	"workouts": "res://ui/screens/workouts/workouts_screen.gd",
	"plans": "res://ui/screens/plans/plans_screen.gd",
	"plan": "res://ui/screens/plan/plan_screen.gd",
	"plan_grid": "res://ui/screens/plan_grid/plan_grid_screen.gd",
	"workout_editor": "res://ui/screens/workout_editor/workout_editor_screen.gd",
}
## The pages under the top bar's "Settings" are listed in `SettingsPage.PAGES`.
## Screens without the top bar and the device bar.
const FULL := ["ride"]
## In a window lower than this (design pixels) the device bar gives its room to
## the screen; the devices are still shown before a ride.
const SHORT := 560.0
## How long the line of a move stays.
const MOVE_SAID_S := 8.0
const DIED := "The core stopped during your ride. Recording stopped then, and the trainer may have held its last load: check that it is free. The core is running again."

var core: CoreProxy
var chat: CoachChat
var screen: Screen
var screen_name := ""
var popover: Popover
## Whether the rider has the coach's drawer open. It is not shown over a ride.
var coach_open := false
var coach_panel: CoachPanel
## What the core said of the last move, while its undo line is up; else empty.
var moved := {}
var _moved_timer := Timer.new()
## Who had the keyboard before the pop-ups that are up, and on which screen.
var _opener: KeptFocus.Held
var _opener_screen := ""
## The files being imported, or the last that were.
var imports := ImportRun.new()
## The pop-up of the ride made ready for Strava, while it is up.
var _post: Popover
## How its words are copied, and its folder and page opened; tests stand in.
var copy_text := DisplayServer.clipboard_set
var open_outside := OS.shell_open
## The question that closing the window in a ride asks, while it is asked.
var closing_box: CloseQuestion
## Forces dark or light whatever the settings say (captures).
var forced_theme := ""
## The top bar, while a screen has one.
var _top_bar: TopBar

## The 3D world behind the ride screen, while there is one.
var world: WorldSlot
## The one slot, kept from the first world on (see `WorldSlot`).
var _slot: WorldSlot
var _args := {}
var _back := ColorRect.new()
var _top := VBoxContainer.new()
var notices := NoticeStrip.new()
var _banner := VBoxContainer.new()
var _side: CoachSide
var _body: MarginContainer
## What is being got ready behind the screens, in a line above the device bar.
var _preparing := Label.new()
var _preparing_box := MarginContainer.new()
var _foot := VBoxContainer.new()
var _layers := Control.new()
var _failure := ""
## The core's process ended while a ride was on, and whether that is still to say.
var _core_died := false
var _died_note := false
## Whether the core's question has been put over a screen, and whether it is there now.
var _asked := false
var _asking := false
## The highest number of an urgent notice already shown.
var _urgent_seen := 0
var _short := false


func _init(with_core: CoreProxy, with_chat: CoachChat) -> void:
	core = with_core
	chat = with_chat
	chat.looking_at = _looking_at
	coach_panel = CoachPanel.new(core, chat)
	coach_panel.closed.connect(toggle_coach.bind(false))
	chat.changed.connect(_show_coach_state)
	_side = CoachSide.new(coach_panel)
	_body = _side.page
	set_anchors_preset(Control.PRESET_FULL_RECT)
	_back.set_anchors_preset(Control.PRESET_FULL_RECT)
	add_child(_back)
	_preparing.theme_type_variation = "SmallMuted"
	_preparing.text_overrun_behavior = TextServer.OVERRUN_TRIM_ELLIPSIS
	_preparing_box.add_theme_constant_override("margin_left", 24)
	_preparing_box.add_theme_constant_override("margin_bottom", 6)
	_preparing_box.add_child(_preparing)
	_preparing_box.visible = false
	var column := UI.vbox(0, [_top, notices, _banner, _side, _preparing_box, _foot])
	column.set_anchors_preset(Control.PRESET_FULL_RECT)
	_side.size_flags_vertical = Control.SIZE_EXPAND_FILL
	add_child(column)
	_layers.set_anchors_preset(Control.PRESET_FULL_RECT)
	_layers.mouse_filter = Control.MOUSE_FILTER_IGNORE
	add_child(_layers)


func _ready() -> void:
	core.changed.connect(_on_changed)
	core.connection_changed.connect(_on_connection)
	core.trouble_changed.connect(_refresh_banner)
	core.failed.connect(_on_failure)
	core.sent.connect(forget_move)
	_moved_timer.wait_time = MOVE_SAID_S
	_moved_timer.one_shot = true
	_moved_timer.timeout.connect(forget_move)
	add_child(_moved_timer)
	notices.dismissed.connect(_dismiss)
	DisplayServer.set_system_theme_change_callback(_apply_theme)
	resized.connect(_on_resized)
	get_viewport().gui_focus_changed.connect(KeptFocus.took_keyboard)
	_apply_zoom()
	screen_name = "home"
	_apply_theme()
	_follow_ride()
	_follow_post()


func setting(key: String, otherwise: Variant) -> Variant:
	for item in core.object("settings").get("items", []):
		if item.key == key:
			return item.value
	return otherwise


## Shows a screen.
func go(to: String, args := {}) -> void:
	# An interrupted ride is decided on before the home page and the calendar.
	if to in ["home", "calendar", "recover"] and _is_interrupted():
		to = "recover"
	elif to == "recover":
		to = "home"
	close_popover()
	forget_move()
	# A ride takes the screen whatever is on it; what is not saved waits in the core.
	if screen and to != screen_name and to != "ride" and screen.holds_back(go.bind(to, args)):
		return
	if screen and screen_name == "ride" and to != "ride":
		screen.leaving()
	going.emit(to)
	if screen and (to != screen_name or args != _args):
		chat.drop_prefill()
	screen_name = to
	_args = args
	if to != "ride":
		release_world()
	if screen:
		screen.get_parent().remove_child(screen)
		screen.queue_free()
	screen = (load(SCREENS.get(to, SettingsPage.script_of(to))) as GDScript).new()
	screen.setup(core, self, args)
	screen.size_flags_vertical = Control.SIZE_EXPAND_FILL
	_body.add_child(screen)
	refresh_chrome()


## Opens the coach's drawer over the page that is shown, with `prefill` put in
## the field for the rider to go on from, unless he has words of his own there.
## `about` is what it asks about where the page does not say it: {"page", "id"},
## as for a ride in its pop-up.
func ask_coach(prefill := "", about := {}) -> void:
	chat.prefill(prefill, about)
	toggle_coach(true)


func toggle_coach(open: bool) -> void:
	coach_open = open
	_show_coach()
	if open and not _is_full():
		coach_panel.opened()


func _show_coach() -> void:
	var shown := coach_open and not _is_full()
	chat.is_shown = shown
	_side.show_pane(shown)
	_show_coach_state()


func _show_coach_state() -> void:
	if _top_bar:
		_top_bar.show_coach(coach_open, chat.is_busy, chat.has_unread())


## How long the drawer slides; 0 at once.
func set_slide(seconds: float) -> void:
	_side.slide_s = seconds


## The page the rider has open, for the core to say what it shows.
func _looking_at() -> Dictionary:
	var here := {"page": screen_name}
	var stage: Variant = core.content("ride")
	if screen_name == "ride" and stage is Dictionary and stage.has("over") and stage.over.get("ride") != null:
		here.id = str(stage.over.ride)
	return here


## Asks for `choice` to be ridden and shows the screen before the ride.
func prepare_ride(choice: Variant) -> void:
	prepare({"choose": {"ride": choice}})


## Sends a command of the core that chooses a ride, and shows the screen before
## the ride, made with `args`.
func prepare(command: Variant, args := {}) -> void:
	# The page after a ride is left first, so that the ride is let go.
	if screen_name == "ride":
		go("home")
	var from := screen
	var proxy := core
	var result: Dictionary = await proxy.send(command)
	if not result.get("ok", false):
		var failure: Dictionary = result.get("failure", {})
		proxy.failed.emit(str(failure.get("message", "The core refused the command.")))
	elif screen == from:
		go("start", args)


## The menu of the top bar's "Ride"; nothing over a ride or without the core.
func open_ride_menu(by_key := false) -> void:
	if not _top_bar or not is_ready_for_commands():
		return
	var layer := Popover.new(_ride_menu(by_key), 300.0)
	layer.set_meta("ride_menu", true)
	layer.drop_from(_top_bar.ride_button.get_global_rect().end - _layers.global_position + Vector2(0, 4))
	open_popover(layer)


func _ride_menu(take_focus := false) -> RideMenu:
	var menu := RideMenu.new(core.object("preparation").get("ride_offers", []), take_focus)
	menu.picked.connect(func(choice: Variant) -> void:
		close_popover()
		prepare_ride(choice))
	menu.workouts_wanted.connect(func() -> void: go("workouts"))
	return menu


## Only when the offers have changed: the keyboard's place stays otherwise.
func _renew_ride_menu() -> void:
	var offers: Array = core.object("preparation").get("ride_offers", [])
	for node in popover.find_children("*", "VBoxContainer", true, false):
		if node is RideMenu and (node as RideMenu).offered != offers:
			popover.set_content(_ride_menu())
			return


func _has_ride_menu() -> bool:
	return popover != null and popover.has_meta("ride_menu")


## Whether a letter typed now is for a text and not a shortcut.
func _is_typing() -> bool:
	var focus := get_viewport().gui_get_focus_owner()
	return focus is LineEdit or focus is TextEdit or focus != null and focus.has_meta("takes_text")


## The world of the ride, behind everything but the plain background. It stays
## while the ride screen is made anew.
func world_for(id: String, title: String, quality := "") -> WorldSlot:
	if not _slot:
		_slot = WorldSlot.new()
		add_child(_slot)
		move_child(_slot, _back.get_index() + 1)
	world = _slot
	world.quality = quality
	world.visible = true
	world.show_world(id, title)
	return world


func release_world() -> void:
	if world:
		world.release()
		world.visible = false
		world = null


func _is_interrupted() -> bool:
	return not core.object("launch").get("unfinished", []).is_empty()


## Whether the screen has the window to itself: the ride, but not the page after it.
func _is_full() -> bool:
	return screen_name in FULL and not (screen != null and screen.get(&"shows_chrome") == true)


## The top bar, the banner and the device bar.
func refresh_chrome() -> void:
	if not screen:
		return
	var full := _is_full()
	UI.clear(_top)
	UI.clear(_foot)
	_top_bar = null
	_preparing_box.visible = not _preparing.text.is_empty() and not full
	if not full:
		# A plan's week has its own place for the line of a move.
		var line: UndoLine = null if screen_name == "plan" else UndoLine.new(self)
		var extra := screen.top_bar_extra()
		if line and extra:
			extra = UI.hbox(16, [line, extra])
		_top_bar = TopBar.new(screen_name, extra if extra else line, is_ready_for_commands())
		_top_bar.chosen.connect(func(to: String) -> void: go(to))
		_top_bar.ride_wanted.connect(open_ride_menu)
		_top_bar.coach_wanted.connect(func() -> void: toggle_coach(not coach_open))
		_top.add_child(_top_bar)
		_add_status()
	_show_coach()
	_refresh_banner()
	_refresh_notices()


func _add_status() -> void:
	_short = size.y < SHORT
	if not _short:
		_foot.add_child(DeviceStatus.new(CoreTypes.devices(core), core.object("sync"),
			is_ready_for_commands()))


func _on_resized() -> void:
	if (size.y < SHORT) != _short and screen:
		refresh_chrome()


## The rider asked to close the window. In a ride he is asked what becomes of
## it; otherwise, and without the core, it closes.
func request_close() -> void:
	if closing_box:
		return
	var stage: Variant = core.content("ride")
	if not is_ready_for_commands() or not (stage is String and stage in ["starting", "riding"]):
		if not (screen and is_ready_for_commands() and screen.holds_back(func() -> void: close_wanted.emit())):
			close_wanted.emit()
		return
	close_popover()
	closing_box = CloseQuestion.new(core, _is_finished())
	closing_box.cancelled.connect(_drop_close_question)
	closing_box.close_wanted.connect(func() -> void:
		_drop_close_question()
		close_wanted.emit())
	_layers.add_child(closing_box)


func _is_finished() -> bool:
	var live: Variant = core.object("live_ride").get("ride")
	return live is Dictionary and str(live.get("progress", "")) == "finished"


func _drop_close_question() -> void:
	if closing_box:
		var was := closing_box
		closing_box = null
		_layers.remove_child(was)
		was.queue_free()


## Hangs `content` as a menu whose top right corner is at `corner`, a point of
## the window's layout.
func open_menu(content: Control, corner: Vector2, width := 210.0) -> void:
	var layer := Popover.new(content, width)
	layer.drop_from(corner - _layers.global_position + Vector2(0, 4))
	open_popover(layer)


## Who has the keyboard now has it again when the pop-up has gone, or those
## that follow it.
func open_popover(layer: Popover) -> void:
	# The first of those that follow one another, also where one is closed and
	# the next opened at once.
	if popover == null and _opener == null:
		_opener = KeptFocus.mark(self)
		_opener_screen = screen_name
	if popover:
		_layers.remove_child(popover)
		popover.queue_free()
	popover = layer
	layer.close_requested.connect(close_popover)
	_layers.add_child(layer)


func close_popover() -> void:
	if popover:
		var was := popover
		popover = null
		was.closed.emit()
		_layers.remove_child(was)
		was.queue_free()
		# Once the page has been made anew, if it is, and no other pop-up came.
		_give_back.call_deferred()


func _give_back() -> void:
	if popover != null or _opener == null:
		return
	var held := _opener
	_opener = null
	if not closing_box and _opener_screen == screen_name:
		KeptFocus.give_back(self, held)


## Sends a command the core offered, as it is; a refusal is said in the notices.
func carry_out(command: Variant) -> void:
	var proxy := core
	var result: Dictionary = await proxy.send(command)
	if not result.get("ok", false):
		var failure: Dictionary = result.get("failure", {})
		proxy.failed.emit(str(failure.get("message", "The core refused the command.")))
		return
	var answer: Variant = result.get("answer")
	if answer is Dictionary and (answer as Dictionary).has("moved"):
		_say_moved(answer.moved)


## Says what was moved, until a while has passed or anything else is done.
func _say_moved(said: Dictionary) -> void:
	moved = said
	_moved_timer.start()
	moved_changed.emit()


func forget_move() -> void:
	if moved.is_empty():
		return
	moved = {}
	_moved_timer.stop()
	moved_changed.emit()


## The session that was moved, while that is said; "" for none.
func moved_id() -> String:
	return str(moved.get("id", ""))


## The ride the core has made ready for Strava is shown while there is one.
func _follow_post() -> void:
	var post: Variant = core.object("strava_post").get("post")
	var is_up := _post != null and popover == _post
	if not post is Dictionary:
		if is_up:
			close_popover()
		return
	var when := ""
	var ride: Variant = core.object("review").get("open")
	if ride is Dictionary and str(ride.id) == str(post.ride_id):
		when = Format.text(ride, "when_text")
	if is_up:
		# The same words and drawings, and what he has just said of it.
		_post.set_content(_post_content(post, _post.get_meta("when") if when.is_empty() else when))
		return
	# What gives way to it is closed as if by the rider: its ride is let go.
	close_popover()
	_post = Popover.new(_post_content(post, when), StravaPostView.WIDTH)
	_post.set_meta("when", when)
	_post.closed.connect(func() -> void:
		_post = null
		if core.object("strava_post").get("post") is Dictionary:
			core.act("close_strava_post"))
	open_popover(_post)


func _post_content(post: Dictionary, when: String) -> StravaPostView:
	var view := StravaPostView.new(post, when)
	view.close_wanted.connect(close_popover)
	view.command_wanted.connect(carry_out)
	view.copy_wanted.connect(func(text: String) -> void: copy_text.call(text))
	view.open_wanted.connect(func(what: String) -> void: open_outside.call(what))
	return view


## `text` empty takes the line away. Not over a ride.
func say_preparing(text: String) -> void:
	_preparing.text = text
	_preparing_box.visible = not text.is_empty() and not _is_full()


## Whether the core can be asked for anything now.
func is_ready_for_commands() -> bool:
	return core.status() == "ready"


## How the core is away, above the screen; the ride screen says it itself while
## a ride is on it.
func _refresh_banner() -> void:
	UI.clear(_banner)
	var text := ""
	match core.status():
		"connecting":
			text = "Connecting to the core…"
		"lost":
			text = "Connection to the core lost. Trying again…  What is shown may be out of date."
		"silent":
			text = "The core does not answer. What is shown is old. Trying again…"
		"ended":
			text = "The core has stopped. Starting it again…"
		"gave_up":
			text = "The core keeps stopping, so it is not started again by itself."
		"version_mismatch":
			text = "This interface and the core are of different versions. Restart Coach."
	# The ride screen says itself how the core is away; only the button is added.
	if screen_name == "ride" and screen.get(&"overlay") and core.status() != "gave_up":
		text = ""
	match core.build_trouble():
		"older_ride":
			text = "An older core is still running your ride. It is replaced after the ride."
		"old_window":
			text = "This window is of another build than the core. Close Coach and open it again."
	if text.is_empty():
		return
	var label := UI.paragraph(text, "", 1.3)
	var banner := UI.panel("Banner", label)
	_banner.add_child(UI.margin(banner, 24, 10, 24, 0))


## The notice strip: the interface's own, then the core's, and a command that
## has just failed.
func _refresh_notices() -> void:
	var entries: Array = []
	if _died_note:
		entries.append({"key": "died", "urgent": true, "text": DIED})
	var question := _question()
	if not question.is_empty():
		entries.append({"key": null, "urgent": true, "text": "%s %s" % [question.text, question.rides],
			"actions": _answers(question).map(func(offer: Dictionary) -> Array:
				return [str(offer.label), "Primary" if offer.is_advised else "",
					_answer_question.bind(offer.command)])})
	var listed: Array = core.object("notices").get("notices", []).duplicate()
	listed.reverse()
	for notice in listed:
		entries.append({"key": int(notice.id), "urgent": bool(notice.is_urgent), "text": str(notice.text)})
	if _failure:
		entries.push_front({"key": "failure", "urgent": false, "text": _failure})
	notices.show_entries(entries)


## What the core asks after an account is connected, or {}. Nothing is sent there
## until it is answered.
func _question() -> Dictionary:
	var question: Variant = core.object("sync").get("question")
	return question if question is Dictionary else {}


## What can be answered, the advised one first: it is chosen already.
static func _answers(question: Dictionary) -> Array:
	var offers: Array = question.offers.duplicate()
	offers.sort_custom(func(a: Dictionary, b: Dictionary) -> bool: return a.is_advised and not b.is_advised)
	return offers


func _answer_question(command: Variant) -> void:
	if _asking:
		close_popover()
	await carry_out(command)


## Asks it over the screen as soon as it is there, with "no" already chosen. Closed
## without an answer it stays in the notice strip and in the settings.
func _follow_question() -> void:
	var question := _question()
	if question.is_empty():
		if _asking:
			close_popover()
		_asked = false
	elif not _asked and not screen_name in FULL:
		_asked = true
		var buttons: Array = _answers(question).map(func(offer: Dictionary) -> Button:
			return UI.button(str(offer.label), "Primary" if offer.is_advised else "",
				_answer_question.bind(offer.command)))
		var first: Button = buttons[0]
		first.ready.connect(func() -> void: first.grab_focus())
		var box := UI.vbox(18, [UI.paragraph(str(question.text), "Lead", 1.4),
			UI.paragraph(str(question.rides), "Muted", 1.45), UI.flow(10, buttons)])
		var layer := Popover.new(box, 500.0)
		layer.closed.connect(func() -> void: _asking = false)
		open_popover(layer)
		_asking = true
	_refresh_notices()


func _dismiss(key: Variant) -> void:
	if key is int:
		core.act("dismiss_notice", {"id": key})
		return
	if key == "died":
		_died_note = false
	else:
		_failure = ""
	_refresh_notices()


## An urgent notice that is new must not lie under something the rider opened.
func _on_notices() -> void:
	for notice in core.object("notices").get("notices", []):
		if notice.is_urgent and int(notice.id) > _urgent_seen:
			_urgent_seen = int(notice.id)
			close_popover()
	_refresh_notices()


func _on_connection(status: String) -> void:
	var stage: Variant = core.content("ride")
	var is_gone := status in ["ended", "gave_up"]
	if is_gone and stage is String and stage != "idle":
		_core_died = true
	elif status == "ready" and _core_died:
		_core_died = false
		_died_note = true
		# A new core counts its notices from the start.
		_urgent_seen = 0
	refresh_chrome()
	if screen:
		screen.queue_refresh()


func _on_failure(message: String) -> void:
	_failure = message
	_refresh_notices()
	get_tree().create_timer(6.0).timeout.connect(func() -> void:
		if _failure == message:
			_failure = ""
			_refresh_notices())


func _on_changed(area: String) -> void:
	match area:
		"calendar":
			# The month in the top bar is the calendar's.
			refresh_chrome()
		"preparation":
			if _has_ride_menu():
				_renew_ride_menu()
		"notices":
			_on_notices()
		"strava_post":
			_follow_post()
		"settings":
			_apply_zoom()
			if _wanted_dark() != Tokens.dark:
				_apply_theme()
		"devices", "sync":
			if area == "sync":
				_follow_question()
			if not _is_full():
				UI.clear(_foot)
				_add_status()
		"ride":
			if closing_box:
				_follow_close()
			_follow_ride()
		"live_ride":
			# A workout that ends under the question changes what can be asked.
			if closing_box and not closing_box.is_busy and closing_box.is_finished != _is_finished():
				_drop_close_question()
				request_close()
		"launch":
			if (screen_name in ["home", "calendar"] and _is_interrupted()) \
					or (screen_name == "recover" and not _is_interrupted()):
				go("home")


## A ride that is over while the question is up: closed if it was asked to be and
## nothing went wrong, else the question goes and what happened is there to read.
func _follow_close() -> void:
	var stage: Variant = core.content("ride")
	if stage is String and stage in ["starting", "riding", "ending"]:
		return
	var wished := closing_box.is_busy
	var over: Dictionary = stage.over if stage is Dictionary and stage.has("over") else {}
	_drop_close_question()
	if wished and (over.get("problems", []) as Array).is_empty():
		close_wanted.emit()


## The ride decides which screen there is while it lasts.
func _follow_ride() -> void:
	var stage: Variant = core.content("ride")
	var riding: bool = stage is String and stage in ["starting", "riding", "ending"]
	var over: bool = stage is Dictionary and stage.has("over")
	if (riding or over) and screen_name != "ride":
		go("ride")
	elif stage is String and stage == "idle" and screen_name == "ride":
		go("home")


func _wanted_dark() -> bool:
	var choice := forced_theme if forced_theme else str(setting("interface.theme", "system"))
	if choice == "system":
		return DisplayServer.is_dark_mode() if DisplayServer.is_dark_mode_supported() else true
	return choice == "dark"


func _apply_theme() -> void:
	Tokens.dark = _wanted_dark()
	theme = ThemeBuilder.build()
	_back.color = Tokens.c("bg")
	RenderingServer.set_default_clear_color(Tokens.c("bg"))
	coach_panel.restyle()
	go(screen_name, _args)


func zoom_percent() -> int:
	return clampi(int(setting("interface.zoom", 100)), Tokens.ZOOM_RANGE.x, Tokens.ZOOM_RANGE.y)


func _apply_zoom() -> void:
	zoom_wanted.emit(zoom_percent() / 100.0)


func _zoom(step: String) -> void:
	# The core keeps the size; at the ends of what the layouts hold it stays.
	var now := int(setting("interface.zoom", 100))
	if (step == "in" and now >= Tokens.ZOOM_RANGE.y) or (step == "out" and now <= Tokens.ZOOM_RANGE.x):
		return
	core.act("zoom", {"zoom": step})


func _input(event: InputEvent) -> void:
	var key := event as InputEventKey
	if not key or not key.pressed:
		return
	if key.is_command_or_control_pressed():
		match key.keycode:
			KEY_PLUS, KEY_EQUAL, KEY_KP_ADD:
				_zoom("in")
			KEY_MINUS, KEY_KP_SUBTRACT:
				_zoom("out")
			KEY_0, KEY_KP_0:
				_zoom("reset")
			_:
				return
	elif closing_box and key.keycode != KEY_TAB:
		# No key reaches the ride past a question; the buttons have their own.
		if key.keycode != KEY_ESCAPE or key.echo:
			return
		_drop_close_question()
	elif key.keycode == KEY_ESCAPE and not key.echo:
		var line := get_viewport().gui_get_focus_owner() as LineEdit
		if line and line.is_editing() and not line.has_meta("escape_passes"):
			KeptFocus.leave_field(line)
		elif popover:
			close_popover()
		elif coach_open and not _is_full() and _is_in_drawer():
			toggle_coach(false)
		elif screen:
			screen.escape()
	elif screen_name == "ride" and screen.handle_key(key):
		pass
	elif key.keycode == KEY_R and not key.alt_pressed and not key.meta_pressed \
			and (_has_ride_menu() or popover == null and _top_bar != null and not _is_typing()):
		if not key.echo:
			if _has_ride_menu():
				close_popover()
			else:
				open_ride_menu(true)
	elif key.keycode == KEY_C and not key.alt_pressed and not key.meta_pressed \
			and popover == null and _top_bar != null and not _is_typing():
		if not key.echo:
			toggle_coach(not coach_open)
	elif _step_beside_drawer(key):
		pass
	elif key.keycode == KEY_TAB and get_viewport().gui_get_focus_owner() == null:
		var first := _first_focusable(closing_box if closing_box else (popover if popover else self))
		if first:
			first.grab_focus()
	else:
		return
	get_viewport().set_input_as_handled()


func _is_in_drawer() -> bool:
	var focus := get_viewport().gui_get_focus_owner()
	return focus != null and coach_panel.is_ancestor_of(focus)


## Moves the keyboard as Tab or an arrow would, but never onto what of the page
## lies more than half under the coach's drawer: it cannot be seen there. False
## if the key is none of those or nothing lies over the page.
func _step_beside_drawer(key: InputEventKey) -> bool:
	var focus := get_viewport().gui_get_focus_owner()
	if focus == null or popover != null or closing_box != null or not chat.is_shown or focus is TextEdit:
		return false
	for way: Array in [["ui_focus_next", &"find_next_valid_focus"], ["ui_focus_prev", &"find_prev_valid_focus"]]:
		if not key.is_action_pressed(way[0], true, true):
			continue
		var next := focus.call(way[1]) as Control
		for i in 1000:
			if next == null or next == focus or not _is_under_drawer(next):
				break
			next = next.call(way[1]) as Control
		if next != null and not _is_under_drawer(next):
			next.grab_focus()
		return true
	# In a field and on a slider the arrows are its own.
	if focus is LineEdit or focus is Range:
		return false
	for way: Array in [["ui_left", SIDE_LEFT], ["ui_right", SIDE_RIGHT], ["ui_up", SIDE_TOP], ["ui_down", SIDE_BOTTOM]]:
		if key.is_action_pressed(way[0], true, true):
			var next := focus.find_valid_focus_neighbor(way[1])
			return next != null and _is_under_drawer(next)
	return false


func _is_under_drawer(control: Control) -> bool:
	if not _body.is_ancestor_of(control):
		return false
	var rect := control.get_global_rect()
	return rect.intersection(coach_panel.get_global_rect()).get_area() > rect.get_area() / 2.0


## While something of the app's is carried over a page, the drawer is out of the
## way: every place it could be put down can be reached.
func _notification(what: int) -> void:
	if what == NOTIFICATION_DRAG_BEGIN and is_inside_tree():
		if get_viewport().gui_get_drag_data() is Dictionary:
			_side.set_aside(true)
	elif what == NOTIFICATION_DRAG_END:
		_side.set_aside(false)


func _first_focusable(under: Node) -> Control:
	for node in under.find_children("*", "Control", true, false):
		var control := node as Control
		if control.focus_mode == Control.FOCUS_ALL and control.is_visible_in_tree():
			return control
	return null
