extends TestCase
## The host's address file as the client may find it: a host removes it when it ends,
## and what is there need not be an address. Each is "no host yet": one is started, and
## the engine reports nothing (the runner fails a test on any error it does).

const Client := preload("res://core/core_client.gd")


func test_an_empty_address_file_is_no_host_yet() -> void:
	await _finds_no_host_behind("")


func test_half_an_address_file_is_no_host_yet() -> void:
	await _finds_no_host_behind('{\n  "socket": "/run/co')


func test_an_address_file_that_holds_no_object_is_no_host_yet() -> void:
	await _finds_no_host_behind('["/run/coach.sock"]')


func test_an_address_without_a_socket_is_no_host_yet() -> void:
	await _finds_no_host_behind('{"pid": 1, "secret": "s"}')


func _finds_no_host_behind(text: String) -> void:
	var directory := OS.get_user_data_dir().path_join("address-file-test")
	DirAccess.make_dir_recursive_absolute(directory)
	var client := Client.new()
	client.data_directory = directory
	client.runtime_directory = directory
	# A start that fails at once, and says so.
	client.host_program = "false"
	var file := directory.path_join(Client.key(directory) + ".json")
	FileAccess.open(file, FileAccess.WRITE).store_string(text)
	add_child(client)
	var end := Time.get_ticks_msec() + 5000
	while client.problem().is_empty() and Time.get_ticks_msec() < end:
		await get_tree().process_frame
	check(not client.problem().is_empty(), "a host was to be started")
	equal(client.status(), "connecting", "it goes on looking")
	remove_child(client)
	client.queue_free()
	DirAccess.remove_absolute(file)
	DirAccess.remove_absolute(directory)
