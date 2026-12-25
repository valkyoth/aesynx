#!/usr/bin/env sh
set -eu
. "$(dirname "$0")/release-tag.sh"

candidate="$(
    awk '
        /^## Current Candidate$/ { in_current = 1; next }
        /^## / && in_current { exit }
        in_current && /^- \[/ {
            tag = substr($2, 2)
            if (index($0, "](" tag "-rc.md)") != 0) print tag
            exit
        }
    ' docs/releases/README.md
)"

if ! valid_release_tag "$candidate"; then
    echo "release candidate consistency: missing or invalid current candidate tag: $candidate" >&2
    exit 1
fi

previous_patch_candidate="$(
    printf '%s\n' "$candidate" |
        awk -F. '
            NF == 4 && $4 == 1 { print $1 "." $2 "." $3; next }
            $NF > 0 { OFS = "."; $NF--; print }
        '
)"

release_notes="docs/releases/$candidate-rc.md"
if [ ! -s "$release_notes" ]; then
    echo "release candidate consistency: missing current release notes: $release_notes" >&2
    exit 1
fi

require_contains() {
    file="$1"
    text="$2"
    if ! grep -Fq "$text" "$file"; then
        echo "release candidate consistency: $file missing: $text" >&2
        exit 1
    fi
}

require_not_contains() {
    file="$1"
    text="$2"
    # A base tag is also a prefix of its gate, e.g. v0.37.0 and v0.37.0.1.
    if [ -z "$text" ]; then
        return
    fi
    pattern="$(printf '%s' "$text" | sed 's/\./[.]/g')"
    case "$candidate" in
        "$text".*) boundary='([^0-9.]|[.]([^0-9]|$)|$)' ;;
        *) boundary='([^0-9]|$)' ;;
    esac
    if grep -Eq "$pattern$boundary" "$file"; then
        echo "release candidate consistency: $file contains stale candidate text: $text" >&2
        exit 1
    fi
}

require_contains "$release_notes" "# Aesynx $candidate Release Candidate Notes"
require_contains README.md "\`$candidate\` is the current"
if ! grep -Fxq "cargo xtask release-ready $candidate" README.md; then
    echo "release candidate consistency: wrong release-ready command for $candidate" >&2
    exit 1
fi
require_contains README.md "[$candidate Release Candidate Notes]($release_notes)"

require_contains docs/build-skeleton.md "build/qemu/aesynx-$candidate.iso"
require_contains docs/build-skeleton.md "build/qemu/aesynx-$candidate-panic.iso"
require_contains docs/build-skeleton.md "build/qemu/aesynx-$candidate-exception.iso"
require_contains docs/build-skeleton.md "build/qemu/aesynx-$candidate-timer.iso"

require_contains tools/xtask/src/image/names.rs "aesynx-$candidate.iso"
require_contains tools/xtask/src/image/names.rs "aesynx-$candidate.manifest"
require_contains tools/xtask/src/image/names.rs "aesynx-$candidate.serial.log"
require_contains tools/xtask/src/image/names.rs "aesynx-$candidate-panic.iso"
require_contains tools/xtask/src/image/names.rs "aesynx-$candidate-exception.iso"
require_contains tools/xtask/src/image/names.rs "aesynx-$candidate-timer.iso"

require_contains tools/xtask/src/image/manifest.rs "Aesynx $candidate"
require_contains tools/xtask/src/image/tests.rs "aesynx-$candidate.iso"
require_contains tools/xtask/src/image/tests.rs "Aesynx $candidate"

require_not_contains "$release_notes" "$previous_patch_candidate"
require_not_contains docs/build-skeleton.md "$previous_patch_candidate"
require_not_contains tools/xtask/src/image/names.rs "$previous_patch_candidate"
require_not_contains tools/xtask/src/image/manifest.rs "$previous_patch_candidate"
require_not_contains tools/xtask/src/image/tests.rs "$previous_patch_candidate"

echo "release candidate consistency: ok for $candidate"
