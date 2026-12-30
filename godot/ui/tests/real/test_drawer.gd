extends RealCase
## The width of the coach's drawer is kept by the core.


func _width(stage: Stage) -> float:
	return stage.shell.coach_panel.size.x


func test_a_dragged_width_is_there_after_the_app_starts_again() -> void:
	var stage := await open_real("drawer")
	stage.shell.toggle_coach(true)
	await stage.frames(8)
	equal(_width(stage), float(Tokens.COACH_WIDTH), "the default at first")
	var grip := stage.shell.find_child("Grip", true, false) as EdgeGrip
	var from := middle_of(grip)
	stage.notification(Node.NOTIFICATION_VP_MOUSE_ENTER)
	pointer(stage, from, true)
	pointer(stage, from - Vector2(220, 0))
	await stage.frames(3)
	await let_go(stage, from - Vector2(220, 0))
	var wide := Tokens.COACH_WIDTH + 220
	await until(func() -> bool: return int(stage.shell.setting(CoachSide.SETTING, 0)) == wide, "the core has it")

	var first := host_pid()
	close()
	OS.kill(first)
	await get_tree().create_timer(1.0).timeout
	var again := await open_real("drawer")
	check(host_pid() != first, "another host")
	again.shell.toggle_coach(true)
	await again.frames(8)
	equal(_width(again), float(wide), "as wide as it was left")
