extends SceneTree
## The client against a real host: see run.sh.

const Client := preload("res://core_client.gd")
## How long anything may take, in seconds.
const PATIENCE := 30.0

var client: Client
var statuses := PackedStringArray()
## How often each area has changed.
var changes := {}
var failures := 0


func _initialize() -> void:
	run()


func run() -> void:
	the_key_is_that_of_the_host()
	await it_starts_a_host_and_has_every_area()
	if failures:
		# The rest would only wait for what does not come.
		print("DONE")
		quit(1)
		return
	await commands_are_answered()
	await a_ride_is_seen_live()
	await a_long_frame_loses_nothing()
	await a_dropped_connection_to_a_living_host_is_lost()
	await a_frozen_host_is_silent()
	await it_finds_the_next_host_when_one_is_killed()
	await it_finds_the_next_host_when_one_is_stopped()
	await three_ends_in_a_minute_are_given_up()
	await another_version_is_told_apart()
	await a_host_that_cannot_be_started_is_told()
	OS.execute("kill", [str(host_pid())])
	print("%d failure(s)" % failures)
	print("DONE")
	quit(1 if failures else 0)


# Checks.


func three_ends_in_a_minute_are_given_up() -> void:
	print("a core that keeps ending")
	client.try_again()
	for nth in 3:
		await until(func() -> bool: return client.status() == "ready", "ready before end %d" % (nth + 1))
		var pid := host_pid()
		OS.execute("kill", ["-9", str(pid)])
		await until(func() -> bool: return client.status() in ["ended", "gave_up"], "end %d is seen" % (nth + 1))
	check(client.status() == "gave_up", "given up after the third: " + client.status())
	var end := Time.get_ticks_msec() + 8000
	while Time.get_ticks_msec() < end:
		await process_frame
	check(client.status() == "gave_up", "and none is started by itself")
	client.try_again()
	await until(func() -> bool: return client.status() == "ready", "until asked to")


func check(is_good: bool, what: String) -> void:
	print("  %s  %s" % ["ok  " if is_good else "FAIL", what])
	if not is_good:
		failures += 1


## Waits frame by frame until something is so.
func until(is_so: Callable, what: String, patience := PATIENCE) -> void:
	var end := Time.get_ticks_msec() + int(patience * 1000)
	while not is_so.call() and Time.get_ticks_msec() < end:
		await process_frame
	check(is_so.call(), what)


func ok(command: Dictionary) -> Variant:
	var result: Dictionary = await client.send(command)
	check(result.ok, "%s %s" % [command.keys()[0], "" if result.ok else result])
	return result.get("answer")


func live() -> Dictionary:
	var ride: Variant = client.state("live_ride").get("live_ride", {}).get("ride")
	return ride if ride is Dictionary else {}


func stage() -> Variant:
	return client.state("ride").get("ride")


func host_pid() -> int:
	var file := OS.get_environment("COACH_DATA_DIR").path_join("host.lock")
	return int(JSON.parse_string(FileAccess.get_file_as_string(file)).pid)


func new_client() -> Client:
	var made := Client.new()
	root.add_child(made)
	return made


# Stories.


func the_key_is_that_of_the_host() -> void:
	# The same example as in crates/coach-host/src/place.rs.
	for path in ["/home/rider/.local/share/coach", "/home/rider/x/../.local//share/./coach/"]:
		check(Client.key(path) == "cdd9ec0848c4be00", "the key of %s" % path)


func it_starts_a_host_and_has_every_area() -> void:
	print("a host is started")
	client = Client.new()
	client.connection_changed.connect(func(status: String) -> void: statuses.append(status))
	client.changed.connect(func(area: String) -> void: changes[area] = changes.get(area, 0) + 1)
	check(client.areas().is_empty() and client.state("ride").is_empty(), "nothing at first")
	check(client.revision("ride") == 0 and client.status() == "connecting", "it is connecting")
	var early: Dictionary = {}
	var ask := func() -> void: early.merge(await client.send({"start_ride": null}))
	ask.call()
	root.add_child(client)
	await until(func() -> bool: return client.status() == "ready", "it is ready")
	check(early.get("failure", {}).get("kind") == "disconnected", "too early is told")
	check(statuses == PackedStringArray(["ready"]), "told once: %s" % statuses)
	check("live_ride" in client.areas(), "%d areas" % client.areas().size())
	for area in client.areas():
		check(
			client.state(area).has(area) and client.revision(area) > 0 and changes.has(area),
			"%s, revision %d" % [area, client.revision(area)]
		)
	check(client.problem().is_empty(), "no problem: %s" % client.problem())


func commands_are_answered() -> void:
	print("commands")
	await ok({"fill_with_demo": null})
	check(client.state("calendar").calendar.next is Dictionary, "the calendar has a session")
	var weeks: Dictionary = await ok({"weeks_between": {"first": "2026-01-01", "last": "2026-01-31"}})
	check(weeks.weeks.size() >= 4, "an answer has content")
	var before := client.revision("settings")
	# A whole number that is a float, as everything is that came from the host.
	await ok({"set_setting": {"key": "interface.zoom", "value": 110.0}})
	check(client.revision("settings") > before, "the state shows it when the answer is there")
	var refused: Dictionary = await client.send({"start_ride": null})
	check(not refused.ok and refused.failure.kind == "not_ready", "a refusal: %s" % refused)
	var mistaken: Dictionary = await client.send({"dance": {}})
	check(not mistaken.ok and mistaken.failure.kind == "invalid", "a mistake: %s" % mistaken)
	check("chat" in client.services(), "services: %s" % client.services())
	var told := []
	client.event.connect(func(service: String, event: Variant) -> void: told.append([service, event]))
	client.tell("chat", "list")
	await until(func() -> bool: return not told.is_empty(), "a service answers with an event")
	check(told == [["chat", {"conversations": []}]], "which is %s" % [told])


func a_ride_is_seen_live() -> void:
	print("a ride")
	await ok({"choose": {"ride": "free"}})
	await until(
		func() -> bool: return client.state("preparation").preparation.can_start, "it can start"
	)
	await ok({"start_ride": null})
	await until(func() -> bool: return stage() == "riding", "it is ridden")
	check(client.state("ride_setup").ride_setup.ride is Dictionary, "with its set-up")
	await until(func() -> bool: return live().get("progress") == "riding", "the timer runs")
	var before: int = changes.live_ride
	var elapsed: float = live().elapsed.s
	await create_timer(3.0).timeout
	check(changes.live_ride - before >= 6, "%d live states in 3 s" % (changes.live_ride - before))
	check(live().elapsed.s >= elapsed + 2.0, "it goes on")
	check(live().power_w is float, "with power: %s" % live().power_w)
	await ok({"act": {"action": "pause"}})
	await until(func() -> bool: return live().progress == "paused", "it is paused")
	await ok({"act": {"action": "resume"}})
	await until(func() -> bool: return live().progress == "riding", "it goes on again")


func a_long_frame_loses_nothing() -> void:
	print("a frame of 4 s, as when a world is loaded")
	OS.delay_msec(4000)
	var before: float = live().elapsed.s
	await until(func() -> bool: return live().elapsed.s >= before + 4.0, "the ride has gone on")
	check(client.status() == "ready", "and the connection with it")
	await ok({"act": {"action": "save"}})
	await until(func() -> bool: return stage() is Dictionary, "it is over")
	check(stage().over.ride is String, "and saved")
	check(stage().over.trainer is Dictionary, "the trainer is free: %s" % stage().over.trainer)


func a_dropped_connection_to_a_living_host_is_lost() -> void:
	print("the connection drops, the host lives")
	statuses.clear()
	var same := host_pid()
	client._stream.disconnect_from_host()
	await until(func() -> bool: return client.status() == "ready" and statuses.size() > 1, "back")
	check(statuses == PackedStringArray(["lost", "ready"]), "told: %s" % statuses)
	check(host_pid() == same, "the same process")


func a_frozen_host_is_silent() -> void:
	print("the host stands still")
	statuses.clear()
	var same := host_pid()
	OS.execute("kill", ["-STOP", str(same)])
	await until(func() -> bool: return client.status() == "silent", "it is silent")
	OS.execute("kill", ["-CONT", str(same)])
	await until(func() -> bool: return client.status() == "ready", "and back")
	check(statuses == PackedStringArray(["silent", "ready"]), "told: %s" % statuses)
	check(host_pid() == same, "the same process")


func it_finds_the_next_host_when_one_is_killed() -> void:
	print("the host is killed")
	statuses.clear()
	var killed := host_pid()
	client.send({"fill_with_demo": null})
	OS.kill(killed)
	var cut_off: Dictionary = await client.send({"show_this_week": null})
	check(cut_off.get("ok") == false, "a command that was cut off: %s" % cut_off)
	check(not client.state("calendar").is_empty(), "what was shown stays")
	await until(func() -> bool: return client.status() == "ready", "there is another")
	# A process that is still ending may be taken for living for a moment.
	check(statuses in [PackedStringArray(["ended", "ready"]), PackedStringArray(["lost", "ended", "ready"])],
		"told: %s" % statuses)
	check(host_pid() != killed, "it is another process")
	await ok({"show_this_week": null})


func it_finds_the_next_host_when_one_is_stopped() -> void:
	print("the host is stopped")
	statuses.clear()
	OS.execute("kill", [str(host_pid())])
	await until(func() -> bool: return "ended" in statuses, "it has ended")
	await until(func() -> bool: return client.status() == "ready", "there is another")
	await ok({"show_this_week": null})


func another_version_is_told_apart() -> void:
	print("another version")
	var old := Client.new()
	old.protocol = 999
	root.add_child(old)
	await until(func() -> bool: return old.status() == "version_mismatch", "it is told")
	check("999" in old.problem(), old.problem())
	old.queue_free()


func a_host_that_cannot_be_started_is_told() -> void:
	print("a host that cannot be started")
	var nowhere := Client.new()
	nowhere.data_directory = "/proc/nowhere"
	root.add_child(nowhere)
	await until(func() -> bool: return not nowhere.problem().is_empty(), "it is told")
	check(nowhere.status() == "connecting", nowhere.problem())
	nowhere.queue_free()
