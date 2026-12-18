#!/bin/bash
# usage: record.sh <demo_dir> <out.mov> <seconds>   (records only the app window region)
D=$1; OUT=$2; SECS=$3; BIN="$(dirname "$0")/../../target/debug/clean-gitty"
pkill -9 clean-gitty; python3 "$(dirname "$0")/../make_demo.py" "$D" >/dev/null; cp "$(dirname "$0")/timeline.json" "$D/timeline.json"
(CLEAN_GITTY_DEMO=$D "$BIN" >/dev/null 2>&1 &)
sleep 9
osascript -e 'tell application "System Events" to set frontmost of first process whose name is "clean-gitty" to true'; sleep 1
screencapture -v -V $SECS -R60,60,1280,720 "$OUT" &
SC=$!; sleep 3.0; touch "$D/go"; wait $SC
pkill -9 clean-gitty; python3 "$(dirname "$0")/../make_demo.py" "$D" >/dev/null; cp "$(dirname "$0")/timeline.json" "$D/timeline.json"
