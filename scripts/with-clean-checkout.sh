#!/bin/bash
set -euo pipefail
if (( $# == 0 )); then
    echo "Usage: $0 command [args...]" >&2
    exit 2
fi

cd "$(dirname "$0")/.."
work=$(mktemp -d "${TMPDIR:-/tmp}/halfgrain-ci.XXXXXX")
trap 'rm -rf -- "$work"' EXIT
git archive HEAD | tar -x -C "$work"
(
    cd "$work"
    export CARGO_TARGET_DIR="$PWD/target"
    "$@"
)
