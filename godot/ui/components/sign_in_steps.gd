class_name SignInSteps
## The parts of a sign-in under way, once the core has asked for it: the page to
## sign in on, and the field for the code that page shows. The coach's drawer and
## his page of the settings show the same ones.

const HINT := "Sign in there, then paste the code here."
const OPEN := "Open the sign-in page"
const SEND := "Send code"
const CHECKING := "Checking the code…"


## The page's link, or null: only a web address is handed to the desktop.
static func link(chat: CoachChat, shell: Shell = null) -> LinkButton:
	var url := str(chat.signing_in.get("url", ""))
	if not url.begins_with("https://"):
		return null
	var open := LinkButton.new()
	open.text = OPEN
	open.set_meta("focus_key", "sign-in page")
	open.pressed.connect(func() -> void:
		if shell:
			shell.open_outside.call(url)
		else:
			OS.shell_open(url))
	return open


## The address of the page, to be copied.
static func address(chat: CoachChat) -> LineEdit:
	var field := LineEdit.new()
	field.text = str(chat.signing_in.get("url", ""))
	field.editable = false
	field.set_meta("focus_key", "sign-in address")
	return field


static func code(chat: CoachChat, placeholder: String) -> LineEdit:
	var field := LineEdit.new()
	field.placeholder_text = placeholder
	field.text = chat.code_draft
	field.set_meta("focus_key", "sign-in code")
	field.text_changed.connect(func(text: String) -> void: chat.code_draft = text)
	field.text_submitted.connect(func(_text: String) -> void: chat.send_code())
	return field


static func send(chat: CoachChat) -> Button:
	var button := UI.button(SEND, "Primary", func() -> void: chat.send_code())
	button.set_meta("focus_key", "sign-in send")
	UI.as_wide_as(button, [SEND, CHECKING])
	tell_send(button, chat)
	return button


## The button says that the code is being checked, until the core answers.
static func tell_send(button: Button, chat: CoachChat) -> void:
	var sent: bool = chat.signing_in.get("sent", false)
	button.text = CHECKING if sent else SEND
	button.disabled = sent
