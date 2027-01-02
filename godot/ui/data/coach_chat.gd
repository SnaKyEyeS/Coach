class_name CoachChat
extends RefCounted
## The conversation with the coach, as the panel draws it, over the host's `chat`
## service: it tells `ChatCommand`s and reads `ChatEvent`s as `crates/coach-chat`
## writes them (examples in its golden files). It keeps the conversation while
## the panel is closed.

signal changed
## The last thing the coach said is another: the side column shows it.
signal word_changed
## The providers' cards, or what is pressed on them, are other than they were.
signal cards_changed

const SERVICE := "chat"
## Said in one conversation while the coach answers in another.
const ELSEWHERE := "Your coach is still answering in another conversation."
## Said where an answer was under way and will not come.
const LOST := "The answer was lost. Ask again."

## Turns, oldest first:
##   {"who": "rider", "text", "pending"?}
##   {"who": "coach", "blocks", "looked"?, "live"?}, a block being {"text"} or
##   {"proposal"}
##   {"who": "app", "text", "kind"?, "offers"?, "retry_text"?}: the app about the conversation
##   {"who": "note", "text"}: what only this interface knows
var turns: Array[Dictionary] = []
var is_busy := false
## {} until the chat has said how the coach stands, then {"state", "text"}: the
## core's word ("ready", "not_installed", "not_signed_in", "failed") and its
## sentence.
var status := {}
var is_checking := false
## The providers as the chat tells them: {"chosen", "cards", "words"}, or {}
## until it has.
var providers := {}
## Whether something pressed on a card is not yet answered: a second press
## sends nothing.
var is_pressed := false
## Whether the cards were asked for: they are asked again of a chat that comes
## up after the asking.
var _wants_providers := false
## What the backend says while it tries again.
var retrying := ""
## What the rider has typed and not sent; kept when the panel closes.
var draft := ""
## Says which page the rider has open, as {"page", "id"?}: it goes with each
## message, for the coach to be told.
var looking_at := Callable()
## Whether the conversation is on the screen: what comes then is read.
var is_shown := false:
	set(value):
		# Also as it goes: what came while it was up has been seen.
		if value or is_shown:
			_has_unread = false
		is_shown = value
var _has_unread := false
## What the rider may ask, as the chat tells it: [{"text"}].
var suggestions: Array = []
## What the coach is doing, {"text", "waits"}, by the conversation he does it
## in: a look at a ride runs beside what the rider reads.
var _working_in := {}
## The page beside the drawer as it is to be told and as it was told; null while
## the drawer is closed.
var _at: Variant = null
var _told_at: Variant = null
## Whether the answer under way was cut off with the core, and is still to be said.
var _cut := false
## Whether the coach had stopped working when last looked.
var _was_broken := false
## Whether a message was sent since the conversation was last asked for.
var _asked_since_open := false
## What a waiting proposal would do, by its id, as the chat tells it.
var previews := {}
## The previews the rider has unfolded.
var unfolded := {}
## The sign-in under way, or {}: {"url": the page or "", "sent": whether a code
## was handed in}.
var signing_in := {}
## How the last sign-in ended, in words, or "".
var sign_in_said := ""
## The code the rider has typed and not sent.
var code_draft := ""
## The proposal whose card shows the field to answer it in words, or "".
var answer_open := ""
## What is typed in such fields, by proposal.
var answer_drafts := {}
## Proposals declined with words since this conversation came up: each keeps its
## line there, wherever its card stood.
var answered := {}
## Proposals an answer in words is on its way for.
var declining := {}
## The conversation the words of an answer are being sent in, until they are kept
## there, or "".
var _answer_sent := ""
## The conversations there are, the latest first, as last told.
var conversations: Array = []
## Whether they have been told at all.
var has_conversations := false

var _core: CoreProxy
## The id of the conversation, or "" for one not begun.
var _conversation := ""
## The conversation whose answer is under way while `is_busy`, or "" if that is
## not known yet.
var _answering := ""
## A conversation asked for only to learn whether it is still being answered.
var _probing := ""
var _listed := false
## Whether a message was sent over a look: what still comes of it is not kept.
var _overtaken := false
## Proposals that were there when the message under way was sent.
var _before := {}
var _preview_asked := {}
## Text of the answer under way may be missing.
var _holed := false
var _word := ""
var _awaiting_status := false


func _init(core: CoreProxy) -> void:
	_core = core
	core.event.connect(_on_event)
	core.events_missed.connect(_on_missed)
	core.changed.connect(_on_area)
	core.connection_changed.connect(_on_connection)
	_on_connection(core.status())


## Whether something waits for the rider: a change to decide on, or an answer he
## has not seen. A look at a ride that changed nothing is none.
func has_unread() -> bool:
	if not _waiting().is_empty() or _waits_for_rider():
		return true
	return _has_unread and not is_shown


func _waits_for_rider() -> bool:
	return _working_in.values().any(func(one: Dictionary) -> bool: return one.waits)


func _waiting() -> Array:
	return Array(_core.object("proposals").get("pending", [])).filter(
		func(p: Dictionary) -> bool: return str(p.get("source", "")) == "coach").map(
		func(p: Dictionary) -> String: return str(p.id))


## Whether there is a chat to talk to.
func is_available() -> bool:
	return _core.status() == "ready" and _core.services().has(SERVICE)


## "ready", "unavailable" or "unknown".
func readiness() -> String:
	var state := str(status.get("state", "unknown"))
	return state if state in ["ready", "unknown"] else "unavailable"


## The core's sentence for a coach that has stopped working in this run of the
## app, or "": what the rider can do about it is in it.
func broken() -> String:
	for failure in _core.object("system").get("services_down", []):
		if str(failure.service) == SERVICE:
			return str(failure.text)
	return ""


func restart() -> void:
	_core.restart(SERVICE)


func sign_in() -> void:
	signing_in = {"url": "", "sent": false}
	sign_in_said = ""
	code_draft = ""
	changed.emit()
	_tell("sign_in")


func send_code() -> void:
	var code := code_draft.strip_edges()
	if code.is_empty() or signing_in.is_empty() or signing_in.get("sent", false):
		return
	signing_in.sent = true
	changed.emit()
	cards_changed.emit()
	_tell({"sign_in_code": {"code": code}})


func cancel_sign_in() -> void:
	_tell("cancel_sign_in")


## Why it cannot be talked to: {"state", "text"}, or {}.
func blocker() -> Dictionary:
	return status if readiness() == "unavailable" else {}


## Looks whether the coach can be talked to.
func check() -> void:
	if not is_available():
		return
	is_checking = true
	_tell("check_status")
	changed.emit()


## The page beside the drawer, {"page", "id"?}, or null while it is closed. It is
## told at once and at each change: the first starts the coach, and what may be
## asked depends on it.
func look_at(at: Variant) -> void:
	_at = at
	_tell_looking()


func _tell_looking() -> void:
	if _at == _told_at or not is_available():
		return
	_told_at = _at
	_tell({"looking": {} if _at == null else {"at": _at}})


## Asks for the providers' cards; from then on each change of them is told.
func list_providers() -> void:
	_wants_providers = true
	if is_available():
		_tell("list_providers")


## The card of the chosen provider, or {}.
func card() -> Dictionary:
	for one: Dictionary in providers.get("cards", []):
		if str(one.id) == str(providers.chosen):
			return one
	return {}


## Carries out what a card offers, once until the chat has answered.
func press(command: Variant) -> void:
	if is_pressed or not is_available():
		return
	is_pressed = true
	var named: String = command if command is String else command.keys()[0]
	match named:
		"sign_in":
			sign_in()
		"check_status":
			check()
		_:
			_tell(command)
	cards_changed.emit()


func choose_provider(id: String) -> void:
	if id != str(providers.get("chosen", "")):
		press({"select_provider": {"id": id}})


## Sends a command of the chat's that the core offered.
func carry_out(command: Dictionary) -> void:
	if is_available():
		_tell(command)


## What the coach is doing in the conversation shown: {"text", "waits"}, or {}.
func working() -> Dictionary:
	return _working_in.get(_conversation, {})


## Whether he writes or uses his tools, here or in any other conversation.
## Waiting for the rider's answer is not that.
func is_working() -> bool:
	if _working_in.values().any(func(one: Dictionary) -> bool: return not one.waits):
		return true
	return is_busy and not _working_in.has(_answering) \
		and not (_answering.is_empty() and _waits_for_rider())


## Whether another conversation or message must wait for the answer under way. A
## look at a ride gives way to the rider.
func holds() -> bool:
	return is_busy and not _is_look()


## Whether the turn in the conversation shown is one nobody sent from the rider's
## side: the last that was kept is not his.
func _is_look() -> bool:
	return is_busy and not answers_elsewhere() and _is_asked_by_app()


## Whether the last thing asked here was the app's own line, which begins a look,
## and not the rider's. What the app says of a failure has a kind.
func _is_asked_by_app() -> bool:
	for i in range(turns.size() - 1, -1, -1):
		if turns[i].who == "rider":
			return false
		if turns[i].who == "app" and not turns[i].has("kind"):
			return true
	return false


## Leaves a look to itself: nothing here waits for it.
func _leave_look() -> void:
	if _is_look():
		is_busy = false
		_answering = ""
		retrying = ""


## Sends what the rider says; false if it cannot be sent now. A look at a ride
## gives way to it: the core stops it first.
func ask(text: String) -> bool:
	text = text.strip_edges()
	if text.is_empty() or (is_busy and not _is_look()) or not is_available():
		return false
	if _is_look():
		_overtake()
	_note_proposals()
	turns.append({"who": "rider", "text": text, "pending": true})
	is_busy = true
	_answering = _conversation
	_holed = false
	_asked_since_open = true
	var message := {"text": text}
	if looking_at.is_valid():
		message.at = looking_at.call()
	# Sending a question again leaves what is being written.
	if draft.strip_edges() == text:
		draft = ""
	changed.emit()
	_tell({"send": message})
	return true


## A look that is written here ends for what the rider sends: what still comes of
## it is not kept, and what was written of it comes again if the core kept it.
func _overtake() -> void:
	_overtaken = true
	retrying = ""
	if turns[-1].get("live", false):
		turns.pop_back()


## The proposals there are before an answer is under way.
func _note_proposals() -> void:
	_before = {}
	for proposal in _proposals():
		_before[str(proposal.id)] = true


## The conversation shown, or "" for one not begun.
func shown_conversation() -> String:
	return _conversation


## The conversation being answered while `is_busy`, or "".
func answering_conversation() -> String:
	return _answering if is_busy else ""


## Whether the answer under way is in another conversation than the one shown.
func answers_elsewhere() -> bool:
	return is_busy and not _answering.is_empty() and _answering != _conversation


## Asks for the conversations there are.
func list_conversations() -> void:
	if is_available():
		_tell("list")


## Shows another conversation. An answer under way goes on in its own. `command`
## is the core's own way of asking for it, sent as it is, shown already or not.
func open(id: String, command := {}) -> void:
	if not is_available():
		return
	if id == _conversation:
		if not command.is_empty():
			_tell(command)
		return
	_show_conversation(id)
	_reopen(command)
	changed.emit()


## Nothing of the conversation shown is kept: `id` takes its place.
func _show_conversation(id: String) -> void:
	_leave_look()
	_conversation = id
	turns = []
	_overtaken = false
	retrying = ""
	_cut = false
	answer_open = ""
	answered = {}


## The page the next message is about, whatever page is open when it is sent.
func ask_about(subject: Dictionary) -> void:
	carry_out({"ask_about": {"subject": subject}})


func delete(id: String) -> void:
	_tell({"delete": {"conversation": id}})


## Shows the field to answer a proposal in words, or "" for none.
func open_answer(id: String) -> void:
	answer_open = id
	changed.emit()


## Answers a proposal in words, which declines it with them. The words stay in
## their field until the core has taken them.
func decline_with(id: String, words: String) -> void:
	if declining.has(id) or not is_available():
		return
	declining[id] = true
	answer_drafts[id] = words
	var answer := {"proposal": id, "words": words}
	if looking_at.is_valid():
		answer.at = looking_at.call()
	_tell({"answer": answer})


## What became of an answer. Where nobody waited for it, its words are sent on as
## a message, in the conversation the proposal came from.
func _answered(body: Dictionary) -> void:
	var id := str(body.proposal)
	declining.erase(id)
	if not body.taken:
		return
	if answer_open == id:
		answer_open = ""
	answer_drafts.erase(id)
	var to := Format.text(body, "conversation")
	if not to.is_empty():
		_note_proposals()
		_answer_sent = to
		if to != _conversation:
			_show_conversation(to)
			return
		if _is_look():
			_overtake()
	answered[id] = true


## Stops the answer under way.
func stop() -> void:
	if is_busy:
		_tell("cancel")


## Leaves this conversation for one not begun.
func start_anew() -> void:
	if not holds():
		_leave_look()
		_tell("new")


## The proposals the coach has made with the answer under way: they wait for the
## rider while the coach waits for him.
func proposals_under_way() -> Array:
	if not is_busy or answers_elsewhere():
		return []
	return _proposals().filter(func(p: Dictionary) -> bool:
		return str(p.get("source", "")) == "coach" and not _before.has(str(p.id)))


## Asks what a waiting proposal would do to the calendar. Once: it is asked again
## by itself when the calendar or a plan changes.
func want_preview(id: String) -> void:
	if previews.has(id) or _preview_asked.has(id) or not is_available():
		return
	_preview_asked[id] = true
	_tell({"preview": {"proposal": id}})


## What was shown of waiting proposals is of the calendar and the plans as they
## were: it is asked again, and stays up until the answer is there.
func _ask_previews_again() -> void:
	if not is_available():
		return
	for proposal: Dictionary in Array(_core.object("proposals").get("pending", [])):
		var id := str(proposal.id)
		if _preview_asked.has(id):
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
		if not broken().is_empty() and not _was_broken and not is_shown:
			_has_unread = true
		_was_broken = not broken().is_empty()
		# Nothing more comes of an answer that was under way.
		if _was_broken:
			is_pressed = false
			signing_in = {}
			_working_in = {}
			if is_busy:
				_give_up()
		changed.emit()
	if area in ["calendar", "plan", "open_plan"]:
		_ask_previews_again()
	if area != "proposals":
		return
	_place_proposals()
	changed.emit()


## A proposal made while the answer is written stands where it was made: what is
## said after it comes under it.
func _place_proposals() -> void:
	if turns.is_empty() or not turns[-1].get("live", false):
		return
	var blocks: Array = turns[-1].blocks
	for proposal: Dictionary in proposals_under_way():
		var id := str(proposal.id)
		if not blocks.any(func(block: Dictionary) -> bool: return block.get("proposal", "") == id):
			blocks.append({"proposal": id})


func _on_connection(now: String) -> void:
	if now != "ready":
		# Nothing is known of what a core that is gone was doing or was told.
		_working_in = {}
		_told_at = null
		is_pressed = false
		cards_changed.emit()
		_overtaken = false
		declining = {}
		_answer_sent = ""
	if now == "ready":
		_tell_looking()
		if _wants_providers and is_available():
			_tell("list_providers")
		_on_area("proposals")
		if not _conversation.is_empty() or answers_elsewhere():
			_on_missed()
		elif not _listed and _core.services().has(SERVICE):
			_tell("list")
	elif now in ["ended", "gave_up"] and is_busy:
		# The process that was answering is gone, and the answer with it.
		_give_up()
		_cut = true
		turns.append({"who": "note", "text": LOST})
		if not is_shown:
			_has_unread = true
		changed.emit()
	elif is_busy:
		# Whether the answer goes on is asked once the connection is back.
		_holed = true
		changed.emit()


func _on_missed() -> void:
	# What is still under way says so again, or is asked below.
	_working_in = {}
	var elsewhere := answers_elsewhere()
	if elsewhere:
		_probing = _answering
		_tell({"open": {"conversation": _answering}})
	if not _conversation.is_empty():
		_holed = _holed or not elsewhere
		_reopen()
		return
	if elsewhere:
		# Back to the one not begun.
		_tell("new")
	_tell("list")


func _reopen(command := {}) -> void:
	_asked_since_open = false
	_tell({"open": {"conversation": _conversation}} if command.is_empty() else command)


func _on_event(service: String, event: Variant) -> void:
	if service != SERVICE or not event is Dictionary or event.is_empty():
		return
	var kind: String = event.keys()[0]
	var body: Variant = event[kind]
	if kind in ["providers", "connection", "trouble", "sign_in_page", "sign_in_ended"]:
		is_pressed = false
		cards_changed.emit.call_deferred()
	match kind:
		"providers":
			providers = body
		"connection":
			is_checking = false
			status = {"state": str(body.state), "text": str(body.text)}
			_after_sign_in()
		"sign_in_page":
			if not signing_in.is_empty():
				signing_in.url = str(body.url)
		"sign_in_ended":
			signing_in = {}
			code_draft = ""
			_awaiting_status = not body.cancelled
			sign_in_said = "You cancelled the sign-in." if body.cancelled else ""
		"conversations":
			_conversations(body)
		"opened":
			_opened(body)
		"message":
			if _is_ours(body):
				_message(body.message)
		"text":
			if _is_ours(body) and not _overtaken:
				retrying = ""
				var blocks: Array = _live().blocks
				if blocks.is_empty() or not blocks[-1].has("text"):
					blocks.append({"text": ""})
				blocks[-1].text += str(body.text)
		"tool":
			# Said by the working line; the answer it belongs to begins here.
			if _is_ours(body) and not _overtaken:
				_live()
		"working":
			_set_working(str(body.conversation), body.working)
		"suggestions":
			suggestions = body
		"retrying":
			if _is_ours(body) and not _overtaken:
				retrying = str(body.text)
		"turn_ended":
			_working_in.erase(str(body.get("conversation", "")))
			if _is_ours(body) and _overtaken:
				pass
			elif _is_ours(body):
				var was_look := _is_asked_by_app()
				_ended(str(body.outcome), was_look)
				if str(body.outcome) != "cancelled" and not is_shown and not was_look:
					_has_unread = true
			elif is_busy and str(body.get("conversation", "")) == _answering:
				_give_up()
				if str(body.outcome) != "cancelled":
					_has_unread = true
		"answered":
			_answered(body)
		"preview":
			previews[str(body.proposal)] = body
		"applied":
			_announced(str(body.proposal))
		"trouble":
			_trouble(body)
		_:
			return
	changed.emit()


func _after_sign_in() -> void:
	if not _awaiting_status:
		return
	_awaiting_status = false
	if readiness() == "ready":
		turns.append({"who": "note", "text": "You are signed in."})
	else:
		sign_in_said = "You are still not signed in."


func _is_ours(body: Dictionary) -> bool:
	return str(body.get("conversation", "")) == _conversation


func _conversations(lines: Array) -> void:
	conversations = lines
	has_conversations = true
	if _listed:
		return
	_listed = true
	if not _conversation.is_empty() or is_busy:
		return
	# The latest the rider has had a part in: a look's alone is not his.
	var latest := {}
	for line in lines:
		if not line.get("riders_own", false):
			continue
		if latest.is_empty() or float(line.started_at_unix_ms) >= float(latest.started_at_unix_ms):
			latest = line
	if not latest.is_empty():
		_conversation = str(latest.id)
		_reopen()


func _opened(body: Dictionary) -> void:
	if str(body.get("conversation", "")) == _conversation:
		_overtaken = false
	var id: Variant = body.get("conversation")
	var messages: Array = body.get("messages", [])
	var opened := str(id) if id != null else ""
	if not opened.is_empty():
		_set_working(opened, body.get("working"))
	if not _probing.is_empty() and opened == _probing and opened != _conversation:
		_probing = ""
		if not body.get("answering", false):
			_give_up()
		return
	if opened != _conversation and not _conversation.is_empty():
		answered = {}
	_conversation = opened
	# The answer under way is in the one just begun for it.
	if is_busy and _answering.is_empty():
		_answering = opened
	var elsewhere := answers_elsewhere()
	# One begun by the message just sent: what is shown stays.
	if is_busy and messages.is_empty() and not elsewhere:
		return
	# Asked before the message that is now waited for: it says how things were.
	if is_busy and _asked_since_open:
		return
	if elsewhere:
		turns = []
		for message in messages:
			turns.append(_turn_of(message))
		_remember_word()
		return
	var was_waiting := is_busy
	var live: Dictionary = turns[-1] if not turns.is_empty() and turns[-1].get("live", false) else {}
	turns = []
	for message in messages:
		turns.append(_turn_of(message))
	# The chat says whether it is answering; without that, an answer or a word of
	# the app at the end says that it is over.
	var answering: Variant = body.get("answering")
	if answering != null:
		is_busy = answering
		if answering:
			# What was written of the answer before is not here any more.
			_holed = _holed or live.is_empty()
			_answering = opened
		else:
			_answering = ""
	elif is_busy and not turns.is_empty() and turns[-1].who != "rider":
		is_busy = false
	var is_open: bool = turns.is_empty() or turns[-1].who == "rider"
	if not is_busy:
		retrying = ""
	elif is_open and not live.is_empty():
		turns.append(live)
	# What ended while nothing was heard of it has come, or never will.
	if _cut or (was_waiting and not is_busy):
		if is_open and not is_busy:
			turns.append({"who": "note", "text": LOST})
		if not is_shown and not _is_asked_by_app():
			_has_unread = true
	_cut = false
	_remember_word()


func _turn_of(message: Dictionary) -> Dictionary:
	var speaker := str(message.get("speaker", "app"))
	var text := str(message.get("text", ""))
	if speaker != "coach":
		return {"who": speaker, "text": text}
	var blocks: Array = [] if text.is_empty() else [{"text": text}]
	for id in message.get("proposals", []):
		blocks.append({"proposal": str(id)})
	return {"who": "coach", "blocks": blocks, "looked": Format.text(message, "looked_text")}


## A message as it was kept: it takes the place of what was shown of it.
func _message(message: Dictionary) -> void:
	var speaker := str(message.get("speaker", "app"))
	var live: Dictionary = turns[-1] if not turns.is_empty() and turns[-1].get("live", false) else {}
	if speaker == "rider":
		_overtaken = false
		# The words of an answer, sent on by the core: its turn begins.
		if _answer_sent == _conversation:
			_answer_sent = ""
			is_busy = true
			_answering = _conversation
		for turn in turns:
			if turn.get("pending", false) and turn.text == str(message.text):
				turn.erase("pending")
				return
		turns.append(_turn_of(message))
	elif speaker == "coach" and not live.is_empty():
		live.erase("live")
		live.looked = Format.text(message, "looked_text")
		# What was streamed stays, unless parts of it were lost.
		if _holed:
			live.blocks = _turn_of(message).blocks
		else:
			for id in message.get("proposals", []):
				live.blocks.append({"proposal": str(id)})
		_remember_word()
	else:
		if not live.is_empty():
			live.erase("live")
		# What comes while a message of the rider's is not yet kept is older.
		var at := turns.size()
		while at > 0 and turns[at - 1].get("pending", false):
			at -= 1
		turns.insert(at, _turn_of(message))
		_remember_word()


func _live() -> Dictionary:
	is_busy = true
	_answering = _conversation
	if turns.is_empty() or not turns[-1].get("live", false):
		turns.append({"who": "coach", "blocks": [], "live": true})
	return turns[-1]


func _set_working(conversation: String, working: Variant) -> void:
	if working is Dictionary:
		_working_in[conversation] = working
	else:
		_working_in.erase(conversation)


func _give_up() -> void:
	is_busy = false
	_answering = ""
	retrying = ""
	for turn in turns:
		turn.erase("live")
		turn.erase("pending")


## A look that was stopped was not the rider's to stop: nothing is said of it.
func _ended(outcome: String, was_look := false) -> void:
	_give_up()
	if outcome == "cancelled" and not was_look:
		turns.append({"who": "note", "text": "You stopped the answer."})


## A change the coach made in the freedom the rider gave him.
func _announced(id: String) -> void:
	if not is_shown:
		_has_unread = true
	if is_busy:
		# One of another conversation is read there.
		if not answers_elsewhere():
			_live().blocks.append({"proposal": id})
	else:
		turns.append({"who": "coach", "blocks": [{"proposal": id}]})


func _trouble(trouble: Dictionary) -> void:
	is_checking = false
	if not is_shown:
		_has_unread = true
	# A message that was not taken, after the look it was sent over has gone.
	if _overtaken:
		_overtaken = false
		_give_up()
	# A coach that has stopped is said once, by the core's own sentence.
	if not broken().is_empty():
		_give_up()
		return
	var kind := str(trouble.kind)
	# A sign-in that could not even begin.
	if not signing_in.is_empty() and str(signing_in.url).is_empty():
		signing_in = {}
	var message := str(trouble.text)
	if kind == "not_installed" or kind == "not_logged_in":
		status = {"state": "not_installed" if kind == "not_installed" else "not_signed_in", "text": message}
	# What went wrong in another conversation is kept and read there.
	if answers_elsewhere() and not kind in ["not_installed", "not_logged_in", "busy"]:
		return
	# A turn that failed has said so in a message already.
	if turns.is_empty() or turns[-1].who != "app" or turns[-1].text != message:
		turns.append({"who": "app", "text": message})
	turns[-1].merge({"kind": kind, "offers": trouble.offers,
		"retry_text": Format.text(trouble, "retry_text")}, true)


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
