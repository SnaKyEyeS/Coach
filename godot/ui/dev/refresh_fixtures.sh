#!/usr/bin/env bash
# Copies the core's golden examples into the interface's fixtures and remakes the
# mock-up scenario. Run after a change of the wire format.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
repo="$here/../../.."
cp "$repo"/crates/coach-app-core/tests/golden/{states,commands,answers,failures,pages,follow,editor,link,fitness}.json "$here/fixtures/golden/"
# The coach's cards, as the chat tells them.
cp "$repo"/crates/coach-chat/tests/golden/providers.json "$here/fixtures/golden/"
python3 -I "$here/make_fixtures.py"
