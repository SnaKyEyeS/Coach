class_name LeaveQuestion
## The question before what is not saved is let go of.


## `leave` is called if the rider lets it go, `stay` if he keeps at it.
static func ask(shell: Shell, question: String, leave: Callable, stay := Callable()) -> void:
	var yes := UI.button("Leave without saving", "", func() -> void:
		shell.close_popover()
		leave.call(), Tokens.TARGET)
	yes.name = "Leave"
	var no := UI.button("Keep editing", "Primary", func() -> void:
		shell.close_popover()
		if stay.is_valid():
			stay.call(), Tokens.TARGET)
	no.name = "Stay"
	no.ready.connect(no.grab_focus)
	shell.open_popover(Popover.new(UI.vbox(18, [UI.paragraph(question, "Lead", 1.4), UI.flow(10, [no, yes])]),
		420.0))
