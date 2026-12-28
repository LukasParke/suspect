#!/usr/bin/env bash
# Decides whether a native run is good, from the output of `cargo test`:
#
#   tools/native-verdict.sh LOG
#
# A test that failed only because the private OpenRouter checkout isn't there
# was not run, so it doesn't count as a failure. It is listed, so that nobody
# takes the run for complete. Everything else that failed fails the run.
set -euo pipefail
log=$1

if ! grep -q '^test result: ' "$log"; then
  echo "The tests did not finish."
  exit 1
fi

awk '
  /^test result: / { split($0, count, /[^0-9]+/); passed = count[2] }
  /^---- .* stdout ----$/ { name = $2; failed[name] = 1; next }
  /^failures:$/ { name = "" }
  name != "" && /^missing input: set OPENROUTER_WEB_ROOT=/ { absent[name] = 1 }
  /^test .* \.\.\. FAILED$/ { failed[$2] = 1 }
  END {
    for (name in failed) if (name in absent) skipped[++s] = name; else broken[++b] = name
    print passed " passed, " b + 0 " failed, " s + 0 " not run (they need the private OpenRouter checkout)"
    if (b) { print "\nFailed:"; for (i in broken) print "- `" broken[i] "`" | "sort"; close("sort") }
    if (s) { print "\nNot run:"; for (i in skipped) print "- `" skipped[i] "`" | "sort"; close("sort") }
    exit b > 0
  }
' "$log"
