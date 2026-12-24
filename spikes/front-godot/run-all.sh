#!/usr/bin/env bash
# All benchmarks, about 18 minutes; a window covers part of the screen.
cd "$(dirname "$0")"
m(){ python3 -I measure.py "$@" >/dev/null; sleep 3; }
for h in 1080 1200; do
  m home-idle-$h 1920 $h -- --ui-screen home --ui-bench 120
  m home-chat-$h 1920 $h -- --ui-screen home --ui-chat-loop --ui-bench 120
  m ride-$h 1920 $h -- --ui-screen ride --ui-zoom 1.3333 --ui-bench 120
done
m home-idle-sleep33-1080 1920 1080 -- --ui-screen home --ui-sleep 33000 --ui-bench 40
m home-idle-nolowproc-1080 1920 1080 -- --ui-screen home --ui-no-lowproc --ui-bench 30
m ride-world-1080 1920 1080 -- --ui-screen ride --ui-zoom 1.3333 --ui-scenery vendor --quality igpu --ui-bench 60
m ride-nvidia-1080 1920 1080 --gpu 1 -- --ui-screen ride --ui-zoom 1.3333 --ui-bench 45
m home-idle-nvidia-1080 1920 1080 --gpu 1 -- --ui-screen home --ui-bench 40
echo done
