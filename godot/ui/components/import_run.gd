class_name ImportRun
extends RefCounted
## The files the rider chose to import, taken in one after another, and what
## became of them. It is the shell's, so that leaving the screen does not stop
## it. A file that is refused gives no notice of its own when there are others:
## it is listed with the rest.

## What the core reads as a workout or a plan; it goes by what is in the file.
const FILTERS: Array[String] = [
	"*.json, *.zwo, *.erg, *.mrc, *.fit, *.JSON, *.ZWO, *.ERG, *.MRC, *.FIT ; Workouts, plans and rides",
	"* ; All files",
]

## A file is done with.
signal changed

## For a caller with no report of its own: every refused file gives a notice,
## not only a single one.
var says_every_refusal := false

var total := 0
var done := 0
## What came in, as the core answers it (`imported`), each with its file's name.
var came: Array[Dictionary] = []
## How many rides were there already, and how many plans.
var known := 0
var known_plans := 0
## The core's sentence for each file it refused.
var refused := PackedStringArray()


func is_running() -> bool:
	return done < total


## Forgets what was said of the last files; not while they are being taken in.
func forget() -> void:
	if not is_running():
		total = 0
		done = 0
		came = []
		known = 0
		known_plans = 0
		refused = PackedStringArray()


func start(core: CoreProxy, paths: PackedStringArray) -> void:
	if is_running() or paths.is_empty():
		return
	forget()
	total = paths.size()
	changed.emit()
	for path in paths:
		var result: Dictionary = await core.send({"import_file": {"path": path}})
		done += 1
		if result.get("ok", false):
			_keep(path.get_file(), result.get("answer"))
		else:
			var failure: Dictionary = result.get("failure", {})
			var why := str(failure.get("message", "The file could not be imported."))
			if failure.get("kind") in ["disconnected", "closed"]:
				# The others would only fail the same way.
				done = total
				refused.append("Stopped at %s: %s" % [path.get_file(), why])
				core.failed.emit(why)
				changed.emit()
				return
			refused.append(why if why.begins_with(path.get_file()) else "%s: %s" % [path.get_file(), why])
			if total == 1:
				core.failed.emit(why)
			elif says_every_refusal:
				core.failed.emit(refused[-1])
		changed.emit()


func _keep(file_name: String, answer: Variant) -> void:
	if not answer is Dictionary or not answer.has("imported"):
		return
	var imported: Dictionary = answer.imported
	if imported.has("ride") and imported.ride.is_known:
		known += 1
	if imported.has("plan") and imported.plan.is_known:
		known_plans += 1
	came.append({"file": file_name, "imported": imported})


## What is under the heading of an import, or null: how far it is, then what it
## brought. One file is said in its own words; several are counted, and what
## was refused is listed with the core's reasons.
func report() -> Control:
	if total == 0:
		return null
	if is_running():
		return UI.paragraph("Importing file %d of %d…" % [done + 1, total], "SmallMuted")
	if total == 1:
		# A file that was refused alone is in the notices.
		return null if came.is_empty() else UI.paragraph(str(came[0].imported.values()[0].text), "SmallMuted")
	var lines := UI.vbox(4)
	lines.name = "Report"
	for line in said_all():
		lines.add_child(UI.paragraph(line, "SmallMuted", 1.35))
	for why in refused:
		var one := UI.paragraph(why, "SmallMuted", 1.35)
		one.add_theme_color_override("font_color", Tokens.c("warning"))
		lines.add_child(one)
	return lines


## What several files brought, a line for each thing there is to say; the
## refused come after, one by one.
func said_all() -> PackedStringArray:
	var counts := {"ride": 0, "workout": 0, "plan": 0, "course": 0}
	var besides := PackedStringArray()
	for one in came:
		var kind: String = one.imported.keys()[0]
		var what: Dictionary = one.imported[kind]
		if not (kind in ["ride", "plan"] and what.is_known):
			counts[kind] += 1
		if kind == "course" and not what.has_altitude:
			besides.append("%s has no altitude, so its route is flat." % one.file)
		# A workout and a route say what of the file they cannot hold.
		var left_out: Array = what.left_out if kind in ["workout", "course"] else []
		if not left_out.is_empty():
			besides.append("%s, left out: %s." % [one.file, "; ".join(PackedStringArray(left_out))])
	var kinds := PackedStringArray()
	for kind: String in counts:
		if counts[kind] > 0:
			kinds.append(_count(counts[kind], "route" if kind == "course" else kind))
	var new_ones: int = came.size() - known - known_plans
	var lines := PackedStringArray(["Nothing new came in from the %d files." % total if new_ones == 0
		else "Imported %d of %d files: %s." % [new_ones, total, ", ".join(kinds)]])
	if known > 0:
		lines.append("%s there already." % ("1 ride was" if known == 1 else "%d rides were" % known))
	if known_plans > 0:
		lines.append("%s there already." % ("1 plan was" if known_plans == 1 else "%d plans were" % known_plans))
	lines.append_array(besides)
	if not refused.is_empty():
		lines.append("%s refused:" % ("1 file was" if refused.size() == 1
			else "%d files were" % refused.size()))
	return lines


static func _count(number: int, thing: String) -> String:
	return "%d %s%s" % [number, thing, "" if number == 1 else "s"]
