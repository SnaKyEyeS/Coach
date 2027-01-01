class_name Tokens
## Every colour, size, space and radius of the interface. Views name tokens from
## here and hold no literal colours.
##
## Dark values are those of the approved mock-ups and of the removed GPUI front
## end's `theme.rs` (Nord). Light values are its "Snow Storm" palette; the surfaces
## the mock-ups add (cards, today, dashed edges) are derived from it.

## What the ride over a world is drawn with, the same in both themes: it lies
## on the world's dark panel colour or on the picture itself.
const RIDE := {
	"ink": "eceff4", "soft": "c3cad6", "muted": "9aa1ad", "edge": "ffffff14", "raised": "ffffff12",
	"shade": "0b0f14", "shadow": "000000", "track": "4c566a", "drain": "1b1e24cc", "next": "8b919b2e",
	"line": "ffffff", "dot_edge": "1b1e24", "on_zone": "1b1e24",
	"button": "2e3440", "button_edge": "4c566a", "button_hover": "3b4252", "main": "88c0d0",
	"main_hover": "a9d6e2", "on_main": "1b1e24", "end": "d9848d", "good": "a3be8c", "warning": "ebcb8b",
}

## The road's gradient in the core's five classes: one warm family, none of it a
## zone colour.
const RAMP := {
	"down": "7f8a9c", "easy": "b9c2cf", "moderate": "e6d3a3", "hard": "dd9a5b", "steep": "b9563c",
}

const DARK := {
	"bg": "212121", "panel": "262626", "day": "232427", "today": "232c33",
	"card": "26282c", "card_hover": "2c2f35", "card_head": "2e3440",
	"line": "2e3440", "line_modal": "3b4252", "line_strong": "4c566a", "dashed": "687285",
	"text": "eceff4", "text_soft": "c3cad6", "muted": "9aa1ad", "faint": "8b919b",
	"accent": "88c0d0", "accent_hover": "a9d6e2", "on_accent": "1b1e24",
	"good": "a3be8c", "warning": "ebcb8b", "bad": "bf616a", "bad_text": "d9848d",
	"heart": "e0899a", "power": "ebcb8b", "scrim": "000000a6",
	"surface_float": "212121f0", "done_swatch": "2c3038", "drawer_shadow": "00000038",
	"world_top": "3d5560", "world_mid": "56705f", "world_low": "2b3529",
	"on_zone": "1b1e24", "world_edge": "ffffff14",
	"form_transition": "ebcb8b", "form_fresh": "81a1c1", "form_grey": "a7adb8",
	"form_optimal": "a3be8c", "form_high_risk": "d9848d",
}

const LIGHT := {
	"bg": "eceff4", "panel": "f4f6f9", "day": "f2f4f8", "today": "dde9ee",
	"card": "fbfcfd", "card_hover": "ffffff", "card_head": "dfe4ec",
	"line": "ccd3de", "line_modal": "cbd3df", "line_strong": "9aa5b9", "dashed": "7d889d",
	"text": "2e3440", "text_soft": "434c5e", "muted": "4c566a", "faint": "5a6579",
	"accent": "3f5f86", "accent_hover": "34517a", "on_accent": "ffffff",
	"good": "4d6638", "warning": "7a5712", "bad": "ae4750", "bad_text": "9f3b45",
	"heart": "a5335e", "power": "7a5712", "scrim": "2e344073",
	"surface_float": "eceff4f0", "done_swatch": "dfe4ec", "drawer_shadow": "2e344018",
	"world_top": "b7ccd6", "world_mid": "a9c0a4", "world_low": "8fa282",
	"on_zone": "2e3440", "world_edge": "ccd3de",
	"form_transition": "7a5712", "form_fresh": "34608c", "form_grey": "5a6579",
	"form_optimal": "4d6638", "form_high_risk": "9f3b45",
}

## Zone colours where they fill an area, zones 1 to 7.
const ZONE_FILL_DARK := ["8b919b", "81a1c1", "a3be8c", "ebcb8b", "d08770", "bf616a", "b48ead"]
const ZONE_FILL_LIGHT := ["8b94a7", "6a8cb8", "82a366", "d0a03e", "c87052", "bf616a", "9f7399"]
## Zone colours for lines and text, legible on the background.
const ZONE_INK_DARK := ["9aa1ad", "81a1c1", "a3be8c", "ebcb8b", "d08770", "d9848d", "b48ead"]
const ZONE_INK_LIGHT := ["4c566a", "41607f", "4d6638", "7a5712", "96442b", "9f3b45", "7c4f70"]

## How bright the tiles of the streets, which are light in both themes, are
## shown in the dark one.
const STREETS_IN_DARK := 0.65

## Type scale in logical pixels.
const TEXT := {
	"tiny": 12, "small": 13, "body": 14, "input": 16, "subtitle": 16, "lead": 18,
	"title": 22, "h2": 26, "h1": 30, "target": 54, "countdown": 76, "hero": 132, "hero_power": 150,
}
const SPACE := {"xs": 4, "s": 8, "m": 12, "l": 16, "xl": 24}

## Height of what can be pressed: a word of body size with little above and
## below it.
const TARGET := 36
## The choices that stand out in a dialog or a column, and the line of the chat.
const TARGET_LARGE := 40
## The one thing a page is for, the start of a ride.
const TARGET_MAIN := 44
const TOP_BAR := 48
## The buttons of the top bar: lower than [constant TARGET], for a pointer at a desk.
const BAR_BUTTON := 32
## Inside an outlined box, on every side: a card, a roomier one, a dialog, and a
## small box within one of these.
const PADDING := {"card": 16, "roomy": 18, "dialog": 20, "inset": 12}
const STATUS_BAR := 44
## The margin at each end of both bars, which span the window whatever the page.
const BAR_SIDE := 24
## Below this logical width a screen's side column moves above or under the rest.
const NARROW := 1100
## Below this the two columns of the other screens become one.
const ONE_COLUMN := 960
## The calendar scrolls sideways rather than get narrower than this.
const CALENDAR_MIN := 760
## The widest a page's content gets (`Screen.page_width`): a card that asks one
## thing, a list, a page of columns, and the home page.
## Below these a page fills the window; the ride and the editor always do.
const PAGE := {"narrow": 720, "regular": 900, "wide": 1280, "broad": 1684}
## The tallest a page whose pictures take the room gets, so that they keep their
## shape in a high window; it then stands at the top.
const PAGE_TALL := 1000
## The most a workout's picture grows on the home page, for one of its shape to be
## read and no more.
const PROFILE_MAX := 240
## How strong a zone of form is as a band behind its line.
const FORM_BAND_ALPHA := 0.13
## The margin at each side of a page, outside its named width.
const PAGE_SIDE := 24
## The width of the coach's drawer, which lies over the screen's right edge.
const COACH_WIDTH := 380
## How far its faint shadow reaches past its left edge, and how far of that is
## shifted to the left.
const DRAWER_SHADOW := 5
const DRAWER_SHADOW_SHIFT := 2
## The time a wave takes over the dots of the coach's button.
const WAVE_S := 1.1
## The sizes of the interface that the layouts are made for, in percent.
const ZOOM_RANGE := Vector2i(80, 175)

static var dark := true


## The room a column of this name takes: its content and the page's margins.
static func page_column(named: String) -> float:
	return PAGE[named] + 2.0 * PAGE_SIDE


static func c(name: String) -> Color:
	var table := DARK if dark else LIGHT
	assert(table.has(name), "no colour token " + name)
	return Color(table[name])


static func ride(name: String) -> Color:
	assert(RIDE.has(name), "no ride colour " + name)
	return Color(RIDE[name])


## A jersey of a race, by the core's index, as the worlds dress the rider seen
## there (`RiderLooks`); 0 is the rider's own, whose colour is that of the world
## he rides in, "" without one.
static func jersey(index: int, world := "") -> Color:
	return RiderLooks.own(world) if index <= 0 else RiderLooks.jersey(index).main


static func ramp(steepness: String) -> Color:
	assert(RAMP.has(steepness), "no gradient colour " + steepness)
	return Color(RAMP[steepness])


## A zone's colour over the world, whatever the theme.
static func ride_zone(number: int) -> Color:
	if number < 1:
		return ride("muted")
	return Color(ZONE_FILL_DARK[mini(number, 7) - 1])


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
