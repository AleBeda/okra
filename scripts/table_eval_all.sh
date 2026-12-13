#!/usr/bin/env bash
# Tables against the EPO's XML for every EP B publication in tests/corpus/espacenet that has
# its XML (scripts/table_eval.py), from okra's Markdown in a run directory (default: the
# regression's current outputs). Usage: scripts/table_eval_all.sh [RUN_DIR]
set -euo pipefail
cd "$(dirname "$0")/.."
RUN=${1:-tests/derived/regress/current}
args=()
for x in tests/corpus/espacenet/*/EP*NW[AB][0-9].xml; do
  key=$(printf '%s' "${x%.xml}" | sed 's#^tests/corpus/##' | tr '/ ' '__')
  [[ -f $RUN/$key.md ]] && args+=("$x" "$RUN/$key.md")
done
python3 -I scripts/table_eval.py "${args[@]}"
