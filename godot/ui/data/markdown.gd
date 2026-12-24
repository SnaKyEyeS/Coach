class_name Markdown
## The part of Markdown the coach writes, as BBCode for a `RichTextLabel`:
## paragraphs, headings, bold, italic, `code` and lists.


static func to_bbcode(source: String) -> String:
	var out := PackedStringArray()
	var list := ""
	for raw in source.split("\n"):
		var line := raw.strip_edges()
		var kind := ""
		if line.begins_with("- ") or line.begins_with("* "):
			kind = "ul"
			line = line.substr(2)
		else:
			var dot := line.find(". ")
			if dot > 0 and line.left(dot).is_valid_int():
				kind = "ol"
				line = line.substr(dot + 2)
		if kind != list:
			if not list.is_empty():
				out[out.size() - 1] += "[/%s]" % list
			list = kind
			out.append(("[%s]" % ("ul" if kind == "ul" else "ol type=1") if kind else "") + _inline(line))
		else:
			out.append(_inline(line))
	if not list.is_empty():
		out[out.size() - 1] += "[/%s]" % list
	return "\n".join(out)


static func _inline(line: String) -> String:
	var text := line.replace("[", "[lb]")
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
