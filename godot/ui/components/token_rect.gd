class_name TokenRect
extends ColorRect
## A rectangle filled with a colour of the tokens, named rather than copied: it
## takes it again whenever the theme changes, so what is made once and stays as
## long as the window needs nobody to repaint it.

var _token: String


func _init(token: String) -> void:
	_token = token
	color = Tokens.c(token)


func _notification(what: int) -> void:
	if what == NOTIFICATION_THEME_CHANGED:
		color = Tokens.c(_token)
