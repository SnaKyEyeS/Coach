extends RefCounted
## Example data for the FTP test's pages: `preparation.test_page` with the
## workouts a core prepared for an FTP of 190 W, and the stage's past test.


static func test_page() -> Dictionary:
	return JSON.parse_string(FileAccess.get_file_as_string("res://ui/dev/fixtures/ftp_example.json"))


## What a core says of a saved test, over a ride and a proposal of the fixtures.
static func result(ride: Dictionary, proposal: Dictionary) -> Array:
	var tested := ride.duplicate(true)
	tested.merge({"page": "ftp_test", "title": "20-minute test",
		"test_text": "Your best 20 minutes were 200 W; 95 % of it is 190 W.",
		"test_stretch": {"start_s": 900, "length_s": 1200, "from": 0.23, "to": 0.54,
			"text": "Best 20 minutes · 200 W"}}, true)
	var asked := proposal.duplicate(true)
	asked.power_zones_after = [["Recovery", "under 108 W"], ["Endurance", "108–147 W"],
		["Tempo", "148–176 W"], ["Threshold", "177–206 W"], ["VO2 max", "207–235 W"],
		["Anaerobic", "236–293 W"], ["Sprint", "over 293 W"]].map(func(one: Array) -> Dictionary:
			return {"name": one[0], "text": one[1]})
	for i in asked.power_zones_after.size():
		asked.power_zones_after[i].zone = i + 1
	return [tested, asked]
