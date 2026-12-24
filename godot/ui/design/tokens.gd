class_name Tokens
## Every colour, size, space and radius of the interface. Views name tokens from
## here and hold no literal colours.
##
## Dark values are those of the approved mock-ups and of the earlier app's
## `theme.rs` (Nord). Light values are its "Snow Storm" palette; the surfaces
## the mock-ups add (cards, today, dashed edges) are derived from it.

const DARK := {
	"bg": "212121", "panel": "262626", "day": "232427", "today": "232c33",
	"card": "26282c", "card_hover": "2c2f35", "card_head": "2e3440",
	"line": "2e3440", "line_modal": "3b4252", "line_strong": "4c566a", "dashed": "687285",
	"text": "eceff4", "text_soft": "c3cad6", "muted": "9aa1ad", "faint": "8b919b",
	"accent": "88c0d0", "accent_hover": "a9d6e2", "on_accent": "1b1e24",
	"good": "a3be8c", "warning": "ebcb8b", "bad": "bf616a", "bad_text": "d9848d",
	"heart": "e0899a", "power": "ebcb8b", "scrim": "000000a6",
	"surface_float": "212121f0", "done_swatch": "2c3038",
	"world_top": "3d5560", "world_mid": "56705f", "world_low": "2b3529",
	"on_zone": "1b1e24", "world_edge": "ffffff14",
}

const LIGHT := {
	"bg": "eceff4", "panel": "f4f6f9", "day": "f2f4f8", "today": "dde9ee",
	"card": "fbfcfd", "card_hover": "ffffff", "card_head": "dfe4ec",
	"line": "ccd3de", "line_modal": "cbd3df", "line_strong": "9aa5b9", "dashed": "7d889d",
	"text": "2e3440", "text_soft": "434c5e", "muted": "4c566a", "faint": "5a6579",
	"accent": "3f5f86", "accent_hover": "34517a", "on_accent": "ffffff",
	"good": "4d6638", "warning": "7a5712", "bad": "ae4750", "bad_text": "9f3b45",
	"heart": "a5335e", "power": "7a5712", "scrim": "2e344073",
	"surface_float": "eceff4f0", "done_swatch": "dfe4ec",
	"world_top": "b7ccd6", "world_mid": "a9c0a4", "world_low": "8fa282",
	"on_zone": "2e3440", "world_edge": "ccd3de",
}

## Zone colours where they fill an area, zones 1 to 7.
const ZONE_FILL_DARK := ["8b919b", "81a1c1", "a3be8c", "ebcb8b", "d08770", "bf616a", "b48ead"]
const ZONE_FILL_LIGHT := ["8b94a7", "6a8cb8", "82a366", "d0a03e", "c87052", "bf616a", "9f7399"]
## Zone colours for lines and text, legible on the background.
const ZONE_INK_DARK := ["9aa1ad", "81a1c1", "a3be8c", "ebcb8b", "d08770", "d9848d", "b48ead"]
const ZONE_INK_LIGHT := ["4c566a", "41607f", "4d6638", "7a5712", "96442b", "9f3b45", "7c4f70"]

## Type scale in logical pixels.
const TEXT := {
	"tiny": 12, "small": 13, "body": 14, "input": 16, "subtitle": 16, "lead": 18,
	"title": 22, "h2": 26, "h1": 30, "target": 54, "countdown": 76, "hero": 132, "hero_power": 150,
}
const SPACE := {"xs": 4, "s": 8, "m": 12, "l": 16, "xl": 24}
const RADIUS := {"chip": 4, "s": 6, "m": 8, "l": 10, "xl": 12}

## Height of what can be pressed.
const TARGET := 44
const TOP_BAR := 56
const STATUS_BAR := 44
## Below this logical width the side column of the home screen moves above the
## calendar and the coach panel takes the whole page.
const NARROW := 1100
## Below this the two columns of the other screens become one.
const ONE_COLUMN := 960
## The calendar scrolls sideways rather than get narrower than this.
const CALENDAR_MIN := 760
## The sizes of the interface that the layouts are made for, in percent.
const ZOOM_RANGE := Vector2i(80, 175)

static var dark := true


static func c(name: String) -> Color:
	var table := DARK if dark else LIGHT
	assert(table.has(name), "no colour token " + name)
	return Color(table[name])


## Fill of a zone, numbered from 1; a free step has no zone (0 or null).
static func zone(number: Variant) -> Color:
	if number == null or int(number) < 1:
		return c("faint")
	return Color((ZONE_FILL_DARK if dark else ZONE_FILL_LIGHT)[mini(int(number), 7) - 1])


static func zone_ink(number: Variant) -> Color:
	if number == null or int(number) < 1:
		return c("muted")
	return Color((ZONE_INK_DARK if dark else ZONE_INK_LIGHT)[mini(int(number), 7) - 1])


static func size(name: String) -> int:
	assert(TEXT.has(name), "no text size " + name)
	return TEXT[name]
