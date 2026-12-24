class_name World
extends RefCounted
## The contract of a world. A world lives in res://worlds/<id>/, its `world.gd`
## extends this class, and it needs nothing outside its directory but core/.
## See README.md.

var id := ""


static func load_world(p_id: String) -> World:
	var w: World = load("res://worlds/%s/world.gd" % p_id).new()
	w.id = p_id
	return w


## The worlds present, in name order.
static func ids() -> PackedStringArray:
	var out := PackedStringArray()
	for d in DirAccess.get_directories_at("res://worlds"):
		if FileAccess.file_exists("res://worlds/%s/world.gd" % d):
			out.append(d)
	out.sort()
	return out


func dir() -> String:
	return "res://worlds/" + id


func route_path() -> String:
	return dir() + "/route.json"


## Landform rules, read by Landscape and Terrain. Override and merge.
func land_rules() -> Dictionary:
	return {
		"relief": 24.0,  ## height of the random hills, m
		"rise": 20.0,  ## how the far surroundings rise, m
		"valley_slope": 0.036,  ## land falls towards the water; 0 for none
		"bank": 0.12, "banks": {},  ## scenery kind -> roadside bank height, m
		"falls": {},  ## scenery kind -> drop of the land on its view side, m
		"woods": {},  ## scenery kind -> [full, none] woodland distance, m
		"canopy": {},  ## scenery kind -> 0..1 closedness over the road
		"far_wood": 0.22,  ## noise level above which distant land is wooded
		# [radius, crest height, variation] of each distant hill line, m.
		"ridges": [[1750.0, 55.0, 55.0], [2500.0, 105.0, 80.0], [3500.0, 170.0, 120.0], [5000.0, 260.0, 170.0]],
	}


## Light, air and camera cues. `time` picks a time of day if the world has several.
## Keys: sun {azimuth, elevation, colour}, fog {colour, begin, end, curve, max,
## scatter}, glow, shadows, vista {kind: weight}, river [kinds].
func settings(_time: String) -> Dictionary:
	return {}


func sky_material() -> Material:
	return null


func ground_material(_land: Landscape) -> Material:
	return null


## 0 tarmac, 1 packed earth, 2 cobbles. UV = (m across, m along), COLOR.r canopy.
func road_material(_surface: int) -> Material:
	return null


func water_material() -> Material:
	return null


## Distant hill line `layer`, 0 nearest.
func ridge_material(_layer: int) -> Material:
	return null


func rider_material(_part: String) -> Material:
	return null


## The vegetation and prop kit: the mesh of `kind`, variant 0 or 1.
func mesh(_kind: String, _variant: int) -> Mesh:
	return null


## The scatter rules: what grows where.
func plant(_p: Planting) -> void:
	pass


## Landmarks, air effects and anything else.
func extras(_root: Node3D, _p: Planting) -> void:
	pass


## Called every frame with the rider's distance.
func update(_s: float, _canopy: float) -> void:
	pass
