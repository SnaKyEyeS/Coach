#!/bin/sh
# Puts the stand-in for the coach's agent (crates/coach-chat/tests/fake) into the folder given,
# as the program the app looks for on the PATH: no model and no account.
here=$(cd "$(dirname "$0")/../../.." && pwd)
printf '#!/bin/sh\nexec python3 "%s" "$@"\n' "$here/crates/coach-chat/tests/fake/claude-agent-acp" >"$1/claude-agent-acp"
chmod 755 "$1/claude-agent-acp"
