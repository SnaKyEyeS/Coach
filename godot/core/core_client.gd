extends Node
## The interface's connection to the core, which runs in another process
## (`coach-host`). It holds the latest state of each area, tells when one changes,
## and passes commands on. The protocol is described in `docs/protocol.md`.
##
## - It finds the host by itself, starts one if there is none, and connects again
##   whenever the connection is lost. States that have arrived stay meanwhile.
## - It is plain GDScript and depends on nothing else in the project.
## - It never waits: once a frame it takes from the socket what is there, for
##   `BUDGET_USEC` at most. A thread would keep the connection alive while the main
##   thread loads a world, but the host is patient enough for that, and without one
##   every signal comes in order and no lock is needed.
##
## Numbers arrive as floats, as Godot's JSON gives them. In commands a whole number
## may be an int or a float.

## A new state of an area is there: `state(area)`. Areas that changed together are
## all there before the first is told.
signal changed(area: String)
## One of:
## - `connecting`: no host has been reached yet; it is looked for, or started.
## - `ready`: the states are there and commands are carried out.
## - `lost`: there was a connection to a core whose process lives; it is being made
##   again.
## - `silent`: as `lost`, after the core had said nothing for a long while.
## - `ended`: the process of the core we were connected to is gone. Another is
##   started.
## - `gave_up`: the core ended three times within a minute. None is started until
##   `try_again` is called.
## - `version_mismatch`: the host speaks another version. It is asked again.
## `problem()` has the reason in words.
signal connection_changed(status: String)
## A service beside the core, such as the `chat` with the coach, tells something: what
## that service defines, in order. The states that changed before are there.
signal event(service: String, event: Variant)
## This client was too slow and has missed events: ask the service how things stand.
signal events_missed()
## What `build_trouble` says has changed.
signal trouble_changed()

## The version of the protocol this client speaks.
const PROTOCOL := 1
## Each side says something at least this often.
const HEARTBEAT_MSEC := 3_000
## A host that has said nothing for so long is taken for gone. One that ends or is
## killed is noticed at once.
const SILENCE_MSEC := 15_000
## How long after a failed attempt the next is made: as a rule, and while a host is
## starting.
const RETRY_MSEC := 500
const RETRY_STARTING_MSEC := 50
## How long after a host could not be started the next is tried.
const START_AGAIN_MSEC := 5_000
## After so many ends of the core within this long, no other is started by itself.
const ENDS := 3
const ENDS_WITHIN_MSEC := 60_000
## How much of a frame may go into messages. One message is always taken in whole.
const BUDGET_USEC := 4_000

## Who this is, for the host's log.
var client_name := "interface"
## Which areas to be sent; empty for all. For before the node enters the tree.
var wanted_areas := PackedStringArray()
## Which services to hear; empty for all.
var wanted_services := PackedStringArray()
## Whose data: empty for `$COACH_DATA_DIR`, else `coach` in the user's data directory
## (on macOS, `Coach` in his `Library/Application Support`).
var data_directory := ""
## Where the address files are: empty for `$XDG_RUNTIME_DIR/coach` (on macOS, which has
## none, `run` in the directory above).
var runtime_directory := ""
## Whether to start a host when there is none.
var starts_host := true
## What starts it: empty for `$COACH_HOST`, else `coach-host` beside this program, as it
## is packaged, else on the search path.
var host_program := ""
## What that is told besides the directories.
var host_arguments := PackedStringArray()
## Another version to speak, for tests.
var protocol := PROTOCOL
## Which build of the host this interface came with: `coach-host launch` says it in
## `COACH_BUILD`; a package that has no launcher says it in the project setting
## `coach/build`. Empty: not checked.
var build := _build()

var _host_build := ""
## Whether a host of another build was already asked to give way.
var _has_replaced := false
var _trouble := ""
## When the core ended, lately.
var _ends: Array[int] = []

var _status := "connecting"
var _problem := ""
var _areas := PackedStringArray()
var _services := PackedStringArray()
## Area to `{"<area>": content}`, and to the number of its change.
var _states := {}
var _revisions := {}

var _stream: StreamPeerUDS
var _is_ready := false
var _incoming := PackedByteArray()
## Where in `_incoming` the next message begins, and how far it was searched.
var _begin := 0
var _searched := 0
var _outgoing := PackedByteArray()
var _heard_at := 0
var _said_at := 0
var _retry_at := 0

## The program that starts a host: `stdio`, `stderr`, `pid`; empty if none runs.
var _starter := {}
var _start_at := 0

## The process of the host last connected to; 0 before there was one.
var _host_pid := 0

var _last_id := 0
## The commands without an answer, by number.
var _open := {}
## Those that could not be sent. They are told in the next frame: nobody can wait for
## a signal before he has it.
var _failed: Array[Request] = []


## A command that waits for its answer.
class Request:
	signal answered(result: Dictionary)


## The latest state of an area as the wire has it, `{"<area>": content}`: the content
## may be a word, as `{"ride": "idle"}`. Empty before the first has arrived. Not to be
## changed.
func state(area: String) -> Dictionary:
	return _states.get(area, {})


## Counts the changes of an area; 0 before the first state. It begins again when the
## host was started anew.
func revision(area: String) -> int:
	return _revisions.get(area, 0)


## Every area the host has; empty before the first connection.
func areas() -> PackedStringArray:
	return _areas


## Has a command carried out: `{"zoom": {"zoom": "in"}}`, or `{"start_ride": null}` for
## one that needs nothing. `await` gives `{"ok": true, "answer": …}` or
## `{"ok": false, "failure": {"kind", "message", "details"}}`; when it does, the states
## show the effect. Without a connection the kind is `disconnected`, which the host
## never says: whether the command was carried out is then not known.
func send(command: Variant) -> Signal:
	var request := Request.new()
	if _is_ready:
		_last_id += 1
		_open[_last_id] = request
		_say({"command": {"id": _last_id, "command": _with_whole_numbers(command)}})
		_flush()
	else:
		_failed.append(request)
	return request.answered


## The services the host runs, of which `event` tells.
func services() -> PackedStringArray:
	return _services


## Says something to a service, as that defines it. What comes of it is told by
## `event`. Without a connection nothing happens.
func tell(service: String, message: Variant) -> void:
	if _is_ready:
		_say({"tell": {"service": service, "message": _with_whole_numbers(message)}})
		_flush()


## Asks the host to start a service that has failed. There is no answer: its entry
## in the `system` area goes when it runs again.
func restart(service: String) -> void:
	if _is_ready:
		_say({"restart": {"service": service}})
		_flush()


## The status that was told last.
func status() -> String:
	return _status


## `older_ride`: a core of another build is running a ride, and stays for it.
## `old_window`: asked to give way, the core is still of another build than this
## interface, which is then the old one. Empty: nothing is wrong.
func build_trouble() -> String:
	return _trouble


## Starts a core again after it was given up.
func try_again() -> void:
	_ends.clear()
	_start_at = 0
	_retry_at = 0
	if _status == "gave_up":
		_set_status("ended")
		# Asked for: not one more end.
		_ends.clear()


## Why there is no connection, in words; empty if there is one or nothing is known.
func problem() -> String:
	return _problem


func _init() -> void:
	# Also while the scene is paused.
	process_mode = PROCESS_MODE_ALWAYS


func _exit_tree() -> void:
	if _stream:
		_stream.disconnect_from_host()
		_stream = null


func _process(_delta: float) -> void:
	_tell_failed()
	var now := Time.get_ticks_msec()
	_watch_starter(now)
	# A process that is just ending may still be there when its socket closes.
	if _status in ["lost", "silent"] and not _is_ready and not is_running(_host_pid):
		_set_status("ended")
	_watch_build(now)
	if not _stream:
		if now < _retry_at:
			return
		_retry_at = now + RETRY_MSEC
		if not _connect(now):
			return
	_receive(now)
	if not _stream:
		return
	# After what had arrived was read: a long frame of ours is not the host's silence.
	if now - _heard_at > SILENCE_MSEC:
		_lose("The background program does not answer.", false, "silent")
		return
	if now - _said_at > HEARTBEAT_MSEC:
		_say("alive")
	_flush()


# Finding the host.


## The name of the host's address file, from the path of the data directory.
static func key(data: String) -> String:
	return data.simplify_path().sha256_text().left(16)


static func _build() -> String:
	var said := OS.get_environment("COACH_BUILD")
	return said if said else str(ProjectSettings.get_setting("coach/build", ""))


## Where macOS wants an app to keep its things.
static func _support() -> String:
	return OS.get_environment("HOME").path_join("Library/Application Support/Coach")


func _data() -> String:
	if data_directory:
		return data_directory
	var named := OS.get_environment("COACH_DATA_DIR")
	if named:
		return named
	var home := OS.get_environment("XDG_DATA_HOME")
	if not home.is_absolute_path():
		if OS.get_name() == "macOS":
			return _support()
		home = OS.get_environment("HOME").path_join(".local/share")
	return home.path_join("coach")


func _runtime() -> String:
	if runtime_directory:
		return runtime_directory
	var system := OS.get_environment("XDG_RUNTIME_DIR")
	if not system.is_absolute_path() and OS.get_name() == "macOS":
		return _support().path_join("run")
	return system.path_join("coach")


## Opens the connection and says hello. Starts a host if nobody listens.
func _connect(now: int) -> bool:
	var address := _address()
	var stream := StreamPeerUDS.new()
	# Behind the file of a host that was killed nobody listens; the engine reports that
	# as an error, once for each attempt until the next host is there.
	if address.is_empty() or stream.connect_to_host(str(address.socket)) != OK:
		_start_host(now)
		return false
	_stream = stream
	_incoming.clear()
	_begin = 0
	_searched = 0
	_outgoing.clear()
	_heard_at = now
	# Another process than before: the one before is gone, however fast it was.
	var pid := int(address.get("pid", 0))
	if _host_pid and pid != _host_pid and _status in ["lost", "silent"]:
		_set_status("ended")
	_host_pid = pid
	_say({"hello": {
		"protocol": protocol,
		"secret": str(address.get("secret", "")),
		"client": client_name,
	}})
	_flush()
	return true


## What the host's address file says; empty if there is no address to be had. A host
## removes the file when it ends, at any moment, so it is opened once and not asked
## for first; and whatever cannot be read is "no host", which the engine is not to
## report as an error.
func _address() -> Dictionary:
	var file := FileAccess.open(_runtime().path_join(key(_data()) + ".json"), FileAccess.READ)
	if not file:
		return {}
	var json := JSON.new()
	if json.parse(file.get_as_text()) != OK or not json.data is Dictionary \
			or str(json.data.get("socket", "")).is_empty():
		return {}
	return json.data


## A host of another build than ours is replaced when no ride is on it:
## `coach-host start` does that.
func _watch_build(now: int) -> void:
	var trouble := ""
	if _is_ready and build and _host_build != build:
		var ride: Variant = state("ride").get("ride")
		if ride is String and ride != "idle":
			trouble = "older_ride"
		elif _has_replaced and not _starter:
			trouble = "old_window"
		elif not _has_replaced and starts_host and not _starter:
			_has_replaced = true
			_start_at = 0
			_start_host(now)
	elif _is_ready:
		_has_replaced = false
	if trouble != _trouble:
		_trouble = trouble
		trouble_changed.emit()


func _start_host(now: int) -> void:
	if not starts_host or _starter or now < _start_at or _status == "gave_up":
		return
	_start_at = now + START_AGAIN_MSEC
	var program := host_program
	if not program:
		program = OS.get_environment("COACH_HOST")
	if not program:
		program = OS.get_executable_path().get_base_dir().path_join("coach-host")
		if not FileAccess.file_exists(program):
			program = ""
	if not program:
		program = "coach-host"
	var arguments := PackedStringArray([
		"start", "--data-dir", _data(), "--runtime-dir", _runtime(),
	])
	arguments.append_array(host_arguments)
	_starter = OS.execute_with_pipe(program, arguments, false)
	if not _starter:
		_problem = "%s cannot be started." % program


## Looks after the program that starts the host. It ends when the host listens.
func _watch_starter(now: int) -> void:
	if not _starter:
		return
	if OS.is_process_running(_starter.pid):
		_retry_at = mini(_retry_at, now + RETRY_STARTING_MSEC)
		return
	if OS.get_process_exit_code(_starter.pid) == 0:
		_start_at = 0
		_retry_at = now
	else:
		var said: String = _starter.stderr.get_as_text().strip_edges()
		_problem = said if said else "The background program cannot be started."
	_starter = {}


# Listening.


## Takes from the socket what is there, and in as many messages as there is time for.
func _receive(now: int) -> void:
	_stream.poll()
	# It stays connected until everything that was sent is read.
	var is_connected_still := _stream.get_status() == StreamPeerSocket.STATUS_CONNECTED
	var available := _stream.get_available_bytes() if is_connected_still else 0
	if available > 0:
		var read := _stream.get_partial_data(available)
		if read[0] == OK:
			_incoming.append_array(read[1])
			_heard_at = now
	var until := Time.get_ticks_usec() + BUDGET_USEC
	while _stream and Time.get_ticks_usec() < until:
		var end := _incoming.find(10, _searched)
		if end < 0:
			_searched = _incoming.size()
			break
		var line := _incoming.slice(_begin, end).get_string_from_utf8()
		_begin = end + 1
		_searched = _begin
		_take_in(JSON.parse_string(line))
	if _begin > 0:
		_incoming = _incoming.slice(_begin)
		_searched -= _begin
		_begin = 0
	# Only when everything it said was taken in.
	if _stream and not is_connected_still and _incoming.find(10) < 0:
		_lose("The connection to the background program is gone.")


func _take_in(message: Variant) -> void:
	# A word alone is a sign of life.
	if not message is Dictionary or message.is_empty():
		return
	var kind: String = message.keys()[0]
	var content: Variant = message[kind]
	match kind:
		"states":
			_take_in_states(content)
		"answer":
			_answer(content.id, {"ok": true, "answer": content.answer})
		"failure":
			_answer(content.id, {"ok": false, "failure": content.failure})
		"welcome":
			_host_build = str(content.get("build", ""))
			_areas = PackedStringArray(content.areas)
			_services = PackedStringArray(content.services)
			var wanted := {"services": wanted_services if wanted_services else _services}
			if wanted_areas:
				wanted.areas = wanted_areas
			_say({"subscribe": wanted})
		"event":
			event.emit(content.service, content.event)
		"missed":
			events_missed.emit()
		"refused":
			_lose(content.message, content.reason == "version")
		"not_understood":
			push_error("The host does not understand: %s" % content.message)


func _take_in_states(snapshots: Array) -> void:
	var names := PackedStringArray()
	for snapshot: Dictionary in snapshots:
		var area: String = snapshot.state.keys()[0]
		_states[area] = snapshot.state
		_revisions[area] = int(snapshot.revision)
		names.append(area)
	if not _is_ready:
		_is_ready = true
		_problem = ""
		_set_status("ready")
	for area in names:
		changed.emit(area)


func _answer(id: float, result: Dictionary) -> void:
	var request: Request = _open.get(int(id))
	if request:
		_open.erase(int(id))
		request.answered.emit(result)


# Speaking.


func _say(message: Variant) -> void:
	_outgoing.append_array((JSON.stringify(message) + "\n").to_utf8_buffer())
	_said_at = Time.get_ticks_msec()


## Gives the socket as much as it takes; the rest waits for the next frame.
func _flush() -> void:
	if not _stream or _outgoing.is_empty():
		return
	var written := _stream.put_partial_data(_outgoing)
	# If that failed the connection is gone, and the next look at it says so.
	if written[0] == OK:
		_outgoing = _outgoing.slice(written[1])


## JSON knows one kind of number, Godot writes 5.0 for a float that is whole, and the
## core takes that for no integer. 5 is good for both.
static func _with_whole_numbers(value: Variant) -> Variant:
	match typeof(value):
		TYPE_FLOAT:
			return int(value) if value == floorf(value) and absf(value) < 1e15 else value
		TYPE_DICTIONARY:
			var fields := {}
			for field: Variant in value:
				fields[field] = _with_whole_numbers(value[field])
			return fields
		TYPE_ARRAY:
			return value.map(_with_whole_numbers)
	return value


# Losing the connection.


## Whether that process is there and not merely waiting to be collected. Where it
## cannot be known (no `/proc`), it is taken to be.
static func is_running(pid: int) -> bool:
	if pid <= 0 or not DirAccess.dir_exists_absolute("/proc/self"):
		return true
	var file := FileAccess.open("/proc/%d/stat" % pid, FileAccess.READ)
	if not file:
		return false
	# "pid (name) state …", and the name may hold anything.
	var line := file.get_line()
	return not line.substr(line.rfind(")") + 1).strip_edges().left(1) in ["Z", "X"]


func _lose(why: String, is_other_version := false, as_status := "lost") -> void:
	_stream.disconnect_from_host()
	_stream = null
	_problem = why
	_retry_at = Time.get_ticks_msec() + (RETRY_MSEC if not _is_ready else 0)
	_is_ready = false
	for request: Request in _open.values():
		_failed.append(request)
	_open.clear()
	if is_other_version:
		_set_status("version_mismatch")
	elif _status == "ready":
		_set_status(as_status if is_running(_host_pid) else "ended")


func _tell_failed() -> void:
	var requests := _failed
	_failed = []
	for request in requests:
		request.answered.emit({"ok": false, "failure": {
			"kind": "disconnected",
			"message": "Coach's background program is not connected.",
			"details": [],
		}})


func _set_status(status_now: String) -> void:
	# The end of a host that was asked to give way is not counted against it.
	if status_now == "ended" and _status != "ended" and not (_has_replaced and _starter):
		var now := Time.get_ticks_msec()
		_ends.append(now)
		_ends = _ends.filter(func(at: int) -> bool: return now - at < ENDS_WITHIN_MSEC)
		# The first is followed at once, a second one after a pause.
		if _ends.size() > 1:
			_start_at = maxi(_start_at, now + START_AGAIN_MSEC)
		if _ends.size() >= ENDS:
			status_now = "gave_up"
	elif status_now == "lost" and _status == "gave_up":
		return
	if status_now != _status:
		_status = status_now
		connection_changed.emit(status_now)
