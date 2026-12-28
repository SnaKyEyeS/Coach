extends Node
## Whether the machine can be trusted with a frame's length, over the very time
## that is measured. Not the load average: it is a minute's mean, it counts the
## test's own threads, and a frame is long well before 0.6 of it a core. Two
## things are sampled twice a second instead (Linux only):
##
##   others' work  cores busy with anything but this process, from /proc/stat
##                 less /proc/self/stat; the worst half second counts
##   the clock     the fastest core's frequency as a share of its limit; with
##                 our main loop spinning a sound machine boosts one core
##
## Both limits are judgement, not measured against frame times.

const OTHERS_MOST := 2.0  ## cores; this laptop has six fast ones
const CLOCK_LEAST := 0.5  ## of the limit; it has been held at 0.09 (400 MHz)
const EVERY_US := 500000

var _from := {}
var _others := 0.0
var _clocks: Array[float] = []


func begin() -> void:
	_others = 0.0
	_clocks.clear()
	_from = _read()


## Ends the watch. "" if the time since begin() may be judged, else why not.
func end() -> String:
	_sample()
	_from = {}
	if _others < 0.0 or _clocks.is_empty():
		return "the machine cannot be read"
	if _others > OTHERS_MOST:
		return "other work held %.1f cores" % _others
	_clocks.sort()
	var clock := _clocks[_clocks.size() / 2]
	if clock < CLOCK_LEAST:
		return "the processor ran at %.0f %% of its clock" % (clock * 100.0)
	return ""


func _process(_delta: float) -> void:
	if not _from.is_empty() and Time.get_ticks_usec() - _from.at >= EVERY_US:
		_sample()
		_from = _read()


func _sample() -> void:
	if _from.is_empty() or _others < 0.0:
		return
	var now := _read()
	if now.is_empty():
		_others = -1.0
		return
	var seconds: float = (now.at - _from.at) / 1e6
	# Below a fifth of a second a few ticks either way would be a core.
	if seconds >= 0.2:
		# /proc counts in hundredths of a second.
		_others = maxf(_others, ((now.all - _from.all) - (now.own - _from.own)) / 100.0 / seconds)
	var fastest := 0.0
	for k in OS.get_processor_count():
		var dir := "/sys/devices/system/cpu/cpu%d/cpufreq/" % k
		var limit := _line(dir + "cpuinfo_max_freq").to_float()
		if limit > 0.0:
			fastest = maxf(fastest, _line(dir + "scaling_cur_freq").to_float() / limit)
	if fastest > 0.0:
		_clocks.append(fastest)


## Ticks of work done: by every process, and by this one.
func _read() -> Dictionary:
	var all := _line("/proc/stat").split(" ", false)
	var own := _line("/proc/self/stat")
	own = own.substr(own.rfind(")") + 2)  # past the name, which may hold spaces
	var fields := own.split(" ", false)
	if all.size() < 9 or fields.size() < 13:
		return {}
	# user, nice, system, irq, softirq, steal; then utime and stime.
	return {"at": Time.get_ticks_usec(),
		"all": all[1].to_float() + all[2].to_float() + all[3].to_float() + all[6].to_float()
			+ all[7].to_float() + all[8].to_float(),
		"own": fields[11].to_float() + fields[12].to_float()}


func _line(path: String) -> String:
	var f := FileAccess.open(path, FileAccess.READ)
	return f.get_line() if f else ""
