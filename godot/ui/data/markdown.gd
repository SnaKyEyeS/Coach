class_name Markdown
## The part of Markdown the coach writes, as BBCode for a `RichTextLabel`:
## paragraphs, headings, bold, italic, `code` and lists, with one level of lists
## inside them.

## Spaces before a list's line from which it belongs under the line above.
const NESTED_FROM := 2

## A space that no line breaks at.
const TIE := "\u00a0"
## What a number is not parted from, when it stands after a space.
const UNITS := "%|W/kg|W|kW|kJ|km/h|km|m|h|min|s|bpm|rpm|kg|°C"


## `text` with each number tied to the unit after it, an hour to its minutes
## ("1 h 15") and the two sides of a "×" to it. For all that the coach writes.
static func tie(text: String) -> String:
	for rule: Array in [
			["(\\d) (?=(?:%s)(?![\\p{L}\\d]))" % UNITS, "$1" + TIE],
			["(\\d\u00a0h) (?=\\d{1,2}(?!\\d))", "$1" + TIE],
			["(\\d) × (?=\\d)", "$1" + TIE + "×" + TIE]]:
		text = RegEx.create_from_string(rule[0]).sub(text, rule[1], true)
	return text


static func to_bbcode(source: String) -> String:
	var out := PackedStringArray()
	# What is open: "", "ul" or "ol", at the top and inside it.
	var top := ""
	var nested := ""
	for raw in source.split("\n"):
		var line := raw.strip_edges()
		var item := _item(line)
		if item.is_empty():
			top = _close(out, top, nested)
			nested = ""
			out.append(_inline(line))
			continue
		var kind: String = item.kind
		var tag := "[ul]" if kind == "ul" else "[ul bullet=%s.]" % item.number
		var words: String = _inline(item.words)
		var before := raw.left(raw.length() - raw.lstrip(" \t").length())
		var indent := before.length() + before.count("\t") * (NESTED_FROM - 1)
		var is_under := indent >= NESTED_FROM and not top.is_empty()
		# Bullets that follow one another share a list; a number is its own, for
		# it is the number written.
		if is_under:
			if nested != "ul" or kind != "ul":
				nested = _close(out, nested)
				words = tag + words
			nested = kind
		else:
			if top != "ul" or kind != "ul":
				top = _close(out, top, nested)
				words = tag + words
			else:
				_close(out, nested)
			top = kind
			nested = ""
		out.append(words)
	_close(out, top, nested)
	return "\n".join(out)


## {"kind", "number", "words"} of a list's line, or {}.
static func _item(line: String) -> Dictionary:
	if line.begins_with("- ") or line.begins_with("* "):
		return {"kind": "ul", "number": "", "words": line.substr(2)}
	var dot := line.find(". ")
	if dot > 0 and line.left(dot).is_valid_int():
		return {"kind": "ol", "number": line.left(dot), "words": line.substr(dot + 2)}
	return {}


## Ends the list that is open (and first the one inside it) on the last line;
## returns "", for what is open then.
static func _close(out: PackedStringArray, open: String, inside := "") -> String:
	for one in [inside, open]:
		if not one.is_empty():
			out[out.size() - 1] += "[/ul]"
	return ""


static func _inline(line: String) -> String:
	var text := tie(line).replace("[", "[lb]")
	var heading := text.lstrip("#")
	if heading != text and heading.begins_with(" "):
		return "[b]%s[/b]" % _spans(heading.strip_edges())
	return _spans(text)


## A mark counts only with its partner and words between them: the text may
## still be arriving.
static func _spans(text: String) -> String:
	for rule in [["`([^`]+)`", "code"], ["\\*\\*([^*]+)\\*\\*", "b"],
			["(?<![*\\w])\\*([^*\\s][^*]*)\\*(?![*\\w])", "i"]]:
		var pattern := RegEx.create_from_string(rule[0])
		text = pattern.sub(text, "[%s]$1[/%s]" % [rule[1], rule[1]], true)
	return text
