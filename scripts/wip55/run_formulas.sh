#!/usr/bin/env bash
# Run the dev build on formula publications named in args into $T, with the picture trace.
cd /Users/alexb/Documents/Rust/okra
one() { OKRA_TRACE_PICTURES=1 target-dev/release/okra process "tests/corpus/formulas/$1.pdf" --text txt,md -o "$T/$1.pdf" </dev/null >/dev/null 2>"$T/$1.err"; }
export -f one; export T
printf '%s\n' "$@" | xargs -P 4 -n 1 bash -c 'one "$0"'
