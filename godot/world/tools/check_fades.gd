extends SceneTree
## Checks that planted things fade: one cell of quads drawn with a shader that
## includes plants.gdshaderinc, seen from several distances. Needs a window:
##   godot --path harness --rendering-method mobile -s tools/check_fades.gd

const PlantingScript := preload("res://core/planting.gd")


func _init() -> void:
	_run.call_deferred()


func _run() -> void:
	var shader := Shader.new()
	shader.code = "shader_type spatial;\nrender_mode unshaded, cull_disabled;\n#include \"res://core/shaders/plants.gdshaderinc\"\nvoid vertex() { VERTEX *= plant_scale(MODEL_MATRIX[3].xyz, CAMERA_POSITION_WORLD); }\nvoid fragment() { ALBEDO = vec3(1.0); }\n"
	var mat := ShaderMaterial.new()
	mat.shader = shader
	var quad := QuadMesh.new()
	quad.size = Vector2(4, 4)
	var mesh := ArrayMesh.new()
	mesh.add_surface_from_arrays(Mesh.PRIMITIVE_TRIANGLES, quad.get_mesh_arrays())
	mesh.surface_set_material(0, mat)

	var view := SubViewport.new()
	view.size = Vector2i(400, 400)
	view.render_target_update_mode = SubViewport.UPDATE_ALWAYS
	root.add_child(view)
	var camera := Camera3D.new()
	camera.fov = 20.0
	view.add_child(camera)
	var mm := MultiMesh.new()
	mm.transform_format = MultiMesh.TRANSFORM_3D
	mm.mesh = mesh
	mm.instance_count = 1
	mm.set_instance_transform(0, Transform3D())
	var node := MultiMeshInstance3D.new()
	node.multimesh = mm
	view.add_child(node)
	node.set_instance_shader_parameter("lod_range", Vector4(20, 30, 60, 80))

	var lit: Array[int] = []
	for d: float in [0.5, 10.0, 25.0, 45.0, 70.0, 90.0]:
		camera.position = Vector3(0, 0, d)
		for i in 4:
			await process_frame
		await RenderingServer.frame_post_draw
		var img := view.get_texture().get_image()
		var n := 0
		for y in range(0, 400, 2):
			for x in range(0, 400, 2):
				n += 1 if img.get_pixel(x, y).r > 0.9 else 0
		# As a share of what the unscaled quad would cover.
		var full := pow(4.0 / (2.0 * maxf(d, 0.5) * tan(deg_to_rad(10.0))) * 200.0, 2.0)
		lit.append(roundi(100.0 * n / minf(full, 40000.0)))
	print("coverage %% at 0.5, 10, 25, 45, 70, 90 m: %s (expected 0, 0, ~25, 100, ~25, 0)" % [lit])
	var ok := lit[0] == 0 and lit[1] == 0 and lit[2] > 10 and lit[2] < 45 and lit[3] > 85 and lit[4] > 10 and lit[4] < 45 and lit[5] == 0
	print("OK" if ok else "FAILED")
	quit(0 if ok else 1)
