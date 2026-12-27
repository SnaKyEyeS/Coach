class_name WorldCache
extends RefCounted
## The generated geometry of one world on disk, so that only the first ride
## over a route pays for generating it. The key covers the route, every script
## that generates, and the cost knobs; any change to them gives a new file.

const DIR := "user://world-cache"


static func path(world: World, detail: float) -> String:
	var files := PackedStringArray([world.route_path()])
	for d: String in [World.root().path_join("core"), World.root().path_join("kits"), world.dir()]:
		_scripts(d, files)
	var key := PackedStringArray([str(detail), Engine.get_version_info().string])
	for f in files:
		key.append(FileAccess.get_md5(f))
	# One file per world and route: preparing another route keeps this one.
	return "%s/%s.%s-%s.bin" % [DIR, world.id, world.route_path().md5_text().left(8), "|".join(key).md5_text()]


static func _scripts(dir: String, out: PackedStringArray) -> void:
	var names := DirAccess.get_files_at(dir)
	names.sort()
	for f in names:
		if f.ends_with(".gd") or f.ends_with(".json"):
			out.append(dir.path_join(f))
	var subs := DirAccess.get_directories_at(dir)
	subs.sort()
	for d in subs:
		_scripts(dir.path_join(d), out)


## {} when there is nothing usable.
static func read(p: String) -> Dictionary:
	var f := FileAccess.open_compressed(p, FileAccess.READ, FileAccess.COMPRESSION_ZSTD)
	if not f:
		return {}
	var v: Variant = f.get_var()
	return v if v is Dictionary else {}


## Replaces the older files for the same world and route.
static func write(p: String, world_id: String, data: Dictionary) -> void:
	DirAccess.make_dir_recursive_absolute(DIR)
	for old in DirAccess.get_files_at(DIR):
		if old.begins_with(p.get_file().get_slice("-", 0) + "-") or old.begins_with(world_id + "-"):
			DirAccess.remove_absolute(DIR.path_join(old))
	var f := FileAccess.open_compressed(p + ".part", FileAccess.WRITE, FileAccess.COMPRESSION_ZSTD)
	if f:
		f.store_var(data)
		f.close()
		DirAccess.rename_absolute(p + ".part", p)
