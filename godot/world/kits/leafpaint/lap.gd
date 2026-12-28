extends SceneTree
# godot --path . -s kits/leafpaint/lap.gd -- --world W --port P [--from m] [--speed 7] [--frames N]
# (start lapstats.py on the same port first): a ride at 30 frames a second, each frame sent as 960x540 grey bytes to 127.0.0.1:P. Default: one lap.
var opts := {"world": "holloway", "port": "47811", "from": "0", "speed": "7", "frames": "0"}
func _initialize() -> void:
	var a := OS.get_cmdline_user_args()
	for i in range(0, a.size() - 1, 2):
		opts[a[i].trim_prefix("--")] = a[i + 1]
	_run()
func _run() -> void:
	await process_frame
	var view: WorldView = load(World.root().path_join("world_view.tscn")).instantiate()
	view.render_size = Vector2i(1920, 1080)
	view.manual = true
	view.set_anchors_preset(Control.PRESET_FULL_RECT)
	root.add_child(view)
	await view.prepare(opts.world)
	var peer := StreamPeerTCP.new()
	peer.connect_to_host("127.0.0.1", int(opts.port))
	while peer.get_status() == StreamPeerTCP.STATUS_CONNECTING:
		peer.poll()
		await process_frame
	var speed := float(opts.speed)
	var frames := int(opts.frames)
	if frames <= 0:
		frames = int(view.route_length / speed * 30.0)
	print("lap ", view.route_length, " m, ", frames, " frames")
	view.silence_timeout = 0.0
	view.set_motion(speed, -1.0)
	view.settle(float(opts.from))
	for k in 10:
		await process_frame
	for i in frames:
		view.ride(1.0 / 30.0)
		await process_frame
		await RenderingServer.frame_post_draw
		var img := view.scene.get_texture().get_image()
		img.resize(960, 540, Image.INTERPOLATE_BILINEAR)
		img.convert(Image.FORMAT_L8)
		if peer.put_data(img.get_data()) != OK:
			break
	quit()
