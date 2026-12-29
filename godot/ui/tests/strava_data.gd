extends RefCounted
## HAND-MADE, until the core's golden examples are joined: the area `strava`, the
## card's settings and a ride's rows, in the shape the core sends them. To be
## deleted with the join.


static func offer(action: String, label: String, command: Variant, confirm: Variant = null) -> Dictionary:
	return {"action": action, "label": label, "command": command, "refused_text": null,
		"confirm_text": confirm, "about_text": null, "is_advised": false, "is_chosen": false}


## The account: "not_linked", "signing_in", "linked" or "refused".
static func account(link: String, problem: Variant = null) -> Dictionary:
	var unlink := offer("unlink", "Unlink", {"unlink_strava": null}, "Unlink Strava?")
	var offers: Array = {"not_linked": [offer("link", "Link", null)],
		"signing_in": [offer("call_off", "Cancel", {"cancel_strava_sign_in": null})],
		"linked": [unlink],
		"refused": [offer("sign_in", "Link again", {"sign_in_strava": null}), unlink]}[link]
	return {"link": link, "link_text": {"not_linked": "Not linked",
			"signing_in": "Finish signing in in your browser…", "linked": "Linked", "refused": "Not accepted"}[link],
		"problem_text": problem,
		"sign_in_url": "https://www.strava.com/oauth/authorize?client_id=41234" if link == "signing_in" else null,
		"help_title": "How to set it up",
		"help_text": "Make an API application on Strava with \"localhost\" as its Authorization Callback Domain, then type its two codes here.",
		"application_url": "https://www.strava.com/settings/api", "offers": offers}


static func setting(key: String, label: String, options: Array, help := "") -> Dictionary:
	var made: Array = []
	for one: Array in options:
		var choice := offer("set_setting", one[1], {"set_setting": {"key": key, "value": one[0]}})
		choice.is_chosen = made.is_empty()
		made.append(choice)
	return {"key": key, "section": "Strava", "group": "strava", "label": label, "help": help,
		"form_kind": "choice", "value": options[0][0], "value_text": options[0][1], "options": made}


## The card's settings as the core narrows them for this link.
static func settings(link: String) -> Array:
	if link in ["not_linked", "signing_in"]:
		return [setting("strava.publish", "Send rides to Strava", [["ask", "Ask after each ride"], ["never", "Never"]],
			"Without a link, you upload the file yourself.")]
	return [setting("strava.publish", "Send rides to Strava",
			[["ask", "Ask after each ride"], ["always", "Always"], ["never", "Never"]]),
		setting("strava.visibility", "Who sees them",
			[["as_on_strava", "As set on Strava"], ["followers", "Followers"], ["only_you", "Only you"]])]


## Puts the account and its settings on the stage.
static func give(stage: Stage, link: String, problem: Variant = null) -> void:
	var all: Dictionary = stage.fixture.object_of("settings").duplicate(true)
	all.items = all.items.filter(func(item: Dictionary) -> bool: return not str(item.key).begins_with("strava."))
	all.items.append_array(settings(link))
	stage.fixture.set_area("settings", all)
	stage.fixture.set_area("strava", account(link, problem))


# --- A ride's rows. -------------------------------------------------------------

static func row(service: String, status: String, words: String, action: Variant = null,
		link_text: Variant = null, link_url: Variant = null) -> Dictionary:
	return {"service": service, "name": {"intervals_icu": "intervals.icu", "strava": "Strava", "local": "Local"}[service],
		"status": status, "state_text": words, "offer": action, "link_text": link_text, "link_url": link_url}


static func local(status := "good", words := "Saved", action: Variant = null) -> Dictionary:
	return row("local", status, words, action)


## Every case of the contract's table for intervals.icu, by name.
static func intervals_cases(ride: String) -> Dictionary:
	var send := offer("upload", "Send", {"answer_upload": {"id": ride, "send": true}})
	var again := offer("upload", "Try again", {"answer_upload": {"id": ride, "send": true}})
	var page := ["Open in intervals.icu", "https://intervals.icu/activities/i99"]
	var make := func(status: String, words: String, action: Variant = null, link: Array = [null, null]) -> Dictionary:
		return row("intervals_icu", status, words, action, link[0], link[1])
	return {"no account": make.call("none", "Not connected"),
		"came from there": make.call("good", "From intervals.icu", null, page),
		"asks": make.call("none", "Not sent", send),
		"kept here": make.call("none", "Not sent"),
		"on its way": make.call("working", "Sending…"),
		"offline": make.call("none", "Offline: sent later"),
		"key refused": make.call("trouble", "Key no longer accepted"),
		"waiting": make.call("none", "Sent later"),
		"refused": make.call("trouble", "Refused: the file is not a ride that can be read", again),
		"there": make.call("good", "Sent", null, page)}


## The same for Strava.
static func strava_cases(ride: String) -> Dictionary:
	var send := offer("publish", "Send", {"send_to_strava": {"ride_id": ride}})
	var again := offer("publish", "Try again", {"send_to_strava": {"ride_id": ride}})
	var prepare := offer("publish", "Prepare…", {"prepare_strava_post": {"ride_id": ride}})
	var make := func(status: String, words: String, action: Variant = null, link: Array = [null, null]) -> Dictionary:
		return row("strava", status, words, action, link[0], link[1])
	return {"not sent": make.call("none", "Not sent", send),
		"on its way": make.call("working", "Sending…"),
		"offline": make.call("none", "Offline: sent later"),
		"limit": make.call("none", "Limit reached: sent later"),
		"waiting": make.call("none", "Sent later"),
		"link refused": make.call("trouble", "Link again in Settings"),
		"subscription": make.call("trouble", "Subscription ended: not sent"),
		"refused": make.call("trouble", "Refused: already there", again),
		"sent": make.call("good", "Sent", null, ["View on Strava", "https://www.strava.com/activities/1"]),
		"by hand": make.call("good", "Sent"),
		"no link": make.call("none", "Not linked", prepare),
		"from elsewhere": make.call("none", "Recorded elsewhere")}


## Gives a ride the two services' rows and the row of this computer.
static func with_rows(ride: Dictionary, services := ["intervals_icu", "strava"]) -> Dictionary:
	var id := str(ride.id)
	ride.services = services.map(func(service: String) -> Dictionary:
		return (intervals_cases(id).asks if service == "intervals_icu" else strava_cases(id)["not sent"]))
	ride.local_row = local()
	return ride
