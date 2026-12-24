class_name CoachChat
extends RefCounted
## The conversation with the coach, as the panel draws it, over the host's `chat`
## service: it tells `ChatCommand`s and reads `ChatEvent`s as `crates/coach-chat`
## writes them (examples in its golden files). It keeps the conversation while
## the panel is closed.

signal changed
## The last thing the coach said is another: the side column shows it.
signal word_changed

const SERVICE := "chat"

## Turns, oldest first:
##   {"who": "rider", "text", "pending"?}
##   {"who": "coach", "blocks", "live"?}, a block being {"text"},
##   {"tool", "label", "done", "failed"} or {"proposal"}
##   {"who": "app", "text", "kind"?, "remedy"?, "retry_at"?}: the app about the conversation
##   {"who": "note", "text"}: what only this interface knows
var turns: Array[Dictionary] = []
var is_busy := false
## {} until the first answer to `check`, then {"ready": {…}} or
## {"unavailable": {"kind", "message"}} as the chat says it.
var status := {}
var is_checking := false
## What the backend says while it tries again.
var retrying := ""
## What the rider has typed and not sent; kept when the panel closes.
var draft := ""
## What a waiting proposal would do, by its id, as the chat tells it.
var previews := {}
## The previews the rider has unfolded.
var unfolded := {}

var _core: CoreProxy
## The id of the conversation, or "" for one not begun.
var _conversation := ""
var _listed := false
## Proposals that were there when the message under way was sent.
var _before := {}
## Proposals seen waiting: one that is accepted and was never here waited for
## nobody, so the coach's freedom applied it.
var _waited := {}
## Changes the chat announced as made without asking.
var _applied := {}
var _preview_asked := {}
## Text of the answer under way may be missing.
var _holed := false
var _word := ""


func _init(core: CoreProxy) -> void:
	_core = core
	core.event.connect(_on_event)
	core.events_missed.connect(_on_missed)
	core.changed.connect(_on_area)
	core.connection_changed.connect(_on_connection)
	_on_connection(core.status())


## Whether there is a chat to talk to.
func is_available() -> bool:
	return _core.status() == "ready" and _core.services().has(SERVICE)


## "ready", "unavailable" or "unknown".
func readiness() -> String:
	return "unknown" if status.is_empty() else str(status.keys()[0])


## Why it cannot be talked to: {"kind", "message"}, or {}.
func blocker() -> Dictionary:
	return status.get("unavailable", {})


## Looks whether the coach can be talked to.
func check() -> void:
	if not is_available():
		return
	is_checking = true
	_tell("check_status")
	changed.emit()


func ask(text: String) -> void:
	text = text.strip_edges()
	if text.is_empty() or is_busy or not is_available():
		return
	_before = {}
	for proposal in _proposals():
		_before[str(proposal.id)] = true
	turns.append({"who": "rider", "text": text, "pending": true})
	is_busy = true
	_holed = false
	draft = ""
	changed.emit()
	_tell({"send": {"text": text}})


## Stops the answer under way.
func stop() -> void:
	if is_busy:
		_tell("cancel")


## Leaves this conversation for one not begun.
func start_anew() -> void:
	if not is_busy:
		_tell("new")


## The proposals the coach has made with the answer under way: they wait for the
## rider while the coach waits for him.
func proposals_under_way() -> Array:
	if not is_busy:
		return []
	return _proposals().filter(func(p: Dictionary) -> bool:
		return str(p.get("source", "")) == "coach" and not _before.has(str(p.id)))


## Whether this accepted proposal was carried out without asking.
func was_applied_freely(proposal: Dictionary) -> bool:
	if str(proposal.get("status", "")) != "accepted":
		return false
	# The core's own word once its cards carry it; until then, what was seen here.
	if proposal.has("applied_without_asking"):
		return bool(proposal.applied_without_asking)
	var id := str(proposal.id)
	return _applied.has(id) or not _waited.has(id)


## Asks once what a waiting proposal would do to the calendar.
func want_preview(id: String) -> void:
	if previews.has(id) or _preview_asked.has(id) or not is_available():
		return
	_preview_asked[id] = true
	_tell({"preview": {"proposal": id}})


func unfold(id: String) -> void:
	if not unfolded.erase(id):
		unfolded[id] = true
	changed.emit()


## The last thing the coach said, as plain text.
func last_word() -> String:
	return _word


func _tell(command: Variant) -> void:
	_core.tell(SERVICE, command)


func _proposals() -> Array:
	var state := _core.object("proposals")
	return Array(state.get("pending", [])) + Array(state.get("recent", []))


func _on_area(area: String) -> void:
	# A service that failed and the choice of model are said in the panel.
	if area == "system" or area == "settings":
		changed.emit()
	if area != "proposals":
		return
	for proposal in _core.object("proposals").get("pending", []):
		_waited[str(proposal.id)] = true
	changed.emit()


func _on_connection(now: String) -> void:
	if now == "ready":
		_on_area("proposals")
		if not _conversation.is_empty():
			_on_missed()
		elif not _listed and _core.services().has(SERVICE):
			_tell("list")
	elif is_busy:
		# Whether the answer goes on is asked once the connection is back.
		_holed = true
		changed.emit()


func _on_missed() -> void:
	if _conversation.is_empty():
		_tell("list")
	else:
		_holed = true
		_tell({"open": {"conversation": _conversation}})


func _on_event(service: String, event: Variant) -> void:
	if service != SERVICE or not event is Dictionary or event.is_empty():
		return
	var kind: String = event.keys()[0]
	var body: Variant = event[kind]
	match kind:
		"status":
			is_checking = false
			# A word for one without fields, an object for one with.
			status = body if body is Dictionary else {str(body): {}}
		"conversations":
			_conversations(body)
		"opened":
			_opened(body)
		"message":
			if _is_ours(body):
				_message(body.message)
		"text":
			if _is_ours(body):
				retrying = ""
				var blocks: Array = _live().blocks
				if blocks.is_empty() or not blocks[-1].has("text"):
					blocks.append({"text": ""})
				blocks[-1].text += str(body.text)
		"tool_started":
			if _is_ours(body):
				_live().blocks.append({"tool": str(body.call), "label": str(body.label),
					"done": false, "failed": false})
		"tool_finished":
			if _is_ours(body):
				_tool_finished(body)
		"retrying":
			if _is_ours(body):
				retrying = str(body.message)
		"turn_ended":
			if _is_ours(body):
				_ended(str(body.outcome))
		"preview":
			previews[str(body.proposal)] = body
		"applied":
			_announced(str(body.proposal))
		"failed":
			_failed(body)
		_:
			return
	changed.emit()


func _is_ours(body: Dictionary) -> bool:
	return str(body.get("conversation", "")) == _conversation


func _conversations(lines: Array) -> void:
	if _listed or not _conversation.is_empty() or is_busy:
		return
	_listed = true
	var latest := {}
	for line in lines:
		if latest.is_empty() or float(line.started_at_unix_ms) >= float(latest.started_at_unix_ms):
			latest = line
	if not latest.is_empty():
		_conversation = str(latest.id)
		_tell({"open": {"conversation": _conversation}})


func _opened(body: Dictionary) -> void:
	var id: Variant = body.get("conversation")
	var messages: Array = body.get("messages", [])
	_conversation = str(id) if id != null else ""
	# One begun by the message just sent: what is shown stays.
	if is_busy and messages.is_empty():
		return
	var live: Dictionary = turns[-1] if not turns.is_empty() and turns[-1].get("live", false) else {}
	turns = []
	for message in messages:
		turns.append(_turn_of(message))
	if is_busy:
		# Read again in the middle of an answer: is it over by now?
		if not turns.is_empty() and turns[-1].who != "rider":
			is_busy = false
			retrying = ""
		elif not live.is_empty():
			turns.append(live)
	_remember_word()


func _turn_of(message: Dictionary) -> Dictionary:
	var speaker := str(message.get("speaker", "app"))
	var text := str(message.get("text", ""))
	if speaker != "coach":
		return {"who": speaker, "text": text}
	var blocks: Array = [] if text.is_empty() else [{"text": text}]
	for id in message.get("proposals", []):
		blocks.append({"proposal": str(id)})
	return {"who": "coach", "blocks": blocks}


## A message as it was kept: it takes the place of what was shown of it.
func _message(message: Dictionary) -> void:
	var speaker := str(message.get("speaker", "app"))
	var live: Dictionary = turns[-1] if not turns.is_empty() and turns[-1].get("live", false) else {}
	if speaker == "rider":
		for turn in turns:
			if turn.get("pending", false) and turn.text == str(message.text):
				turn.erase("pending")
				return
		turns.append(_turn_of(message))
	elif speaker == "coach" and not live.is_empty():
		live.erase("live")
		# What was streamed keeps its tool lines, unless parts of it were lost.
		if _holed:
			live.blocks = _turn_of(message).blocks
		else:
			for id in message.get("proposals", []):
				live.blocks.append({"proposal": str(id)})
		_remember_word()
	else:
		if not live.is_empty():
			live.erase("live")
		turns.append(_turn_of(message))
		_remember_word()


func _live() -> Dictionary:
	is_busy = true
	if turns.is_empty() or not turns[-1].get("live", false):
		turns.append({"who": "coach", "blocks": [], "live": true})
	return turns[-1]


func _tool_finished(body: Dictionary) -> void:
	var blocks: Array = _live().blocks
	for block in blocks:
		if block.get("tool", "") == str(body.call):
			block.done = true
			block.failed = bool(body.failed)
			return
	blocks.append({"tool": str(body.call), "label": str(body.label), "done": true,
		"failed": bool(body.failed)})


func _ended(outcome: String) -> void:
	is_busy = false
	retrying = ""
	for turn in turns:
		turn.erase("live")
		turn.erase("pending")
	if outcome == "cancelled":
		turns.append({"who": "note", "text": "You stopped the answer."})


## A change the coach made in the freedom the rider gave him.
func _announced(id: String) -> void:
	_applied[id] = true
	if is_busy:
		_live().blocks.append({"proposal": id})
	else:
		turns.append({"who": "coach", "blocks": [{"proposal": id}]})


func _failed(failure: Dictionary) -> void:
	is_checking = false
	var kind := str(failure.get("kind", "service"))
	var message := str(failure.get("message", ""))
	if kind == "not_installed" or kind == "not_logged_in":
		status = {"unavailable": failure}
	# A turn that failed has said so in a message already.
	if turns.is_empty() or turns[-1].who != "app" or turns[-1].text != message:
		turns.append({"who": "app", "text": message})
	turns[-1].merge({"kind": kind, "remedy": str(failure.get("remedy", "")),
		"retry_at": failure.get("retry_at_unix_ms")}, true)


func _remember_word() -> void:
	var word := ""
	for turn in turns:
		if turn.who != "coach":
			continue
		for block in turn.blocks:
			if block.has("text"):
				word = str(block.text)
	word = word.get_slice("\n\n", 0).replace("**", "")
	if word != _word:
		_word = word
		word_changed.emit()


## The last message the rider sent, for another try.
func last_asked() -> String:
	for i in range(turns.size() - 1, -1, -1):
		if turns[i].who == "rider":
			return turns[i].text
	return ""
