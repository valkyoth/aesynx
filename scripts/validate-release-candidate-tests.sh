#!/usr/bin/env sh
set -eu

validate="$(pwd)/scripts/validate-release-candidate-consistency.sh"
tmpdir="$(mktemp -d)"
trap 'rm -rf "$tmpdir"' EXIT
cd "$tmpdir"
mkdir -p docs/releases tools/xtask/src/image

fixture() {
    tag="$1"
    printf '## Current Candidate\n\n- [%s - Test](%s-rc.md)\n' "$tag" "$tag" > docs/releases/README.md
    printf '# Aesynx %s Release Candidate Notes\n' "$tag" > "docs/releases/$tag-rc.md"
    {
        printf '`%s` is the current candidate\n' "$tag"
        printf 'cargo xtask release-ready %s\n' "$tag"
        printf '[%s Release Candidate Notes](docs/releases/%s-rc.md)\n' "$tag" "$tag"
    } > README.md
    for suffix in .iso -panic.iso -exception.iso -timer.iso .manifest .serial.log; do
        printf 'build/qemu/aesynx-%s%s\n' "$tag" "$suffix"
    done > docs/build-skeleton.md
    cp docs/build-skeleton.md tools/xtask/src/image/names.rs
    printf 'Aesynx %s\n' "$tag" > tools/xtask/src/image/manifest.rs
    printf 'Aesynx %s aesynx-%s.iso\n' "$tag" "$tag" > tools/xtask/src/image/tests.rs
}

expect_rejection() {
    if "$validate" >/dev/null 2>&1; then
        echo "release candidate tests: accepted $1" >&2
        exit 1
    fi
}

check_candidate() {
    fixture "$1"
    "$validate" >/dev/null
    printf 'aesynx-%s.iso\n' "$2" >> tools/xtask/src/image/names.rs
    expect_rejection "stale artifact $2 for $1"
}

check_candidate v0.37.1 v0.37.0
check_candidate v0.37.1 v0.37.0.1
check_candidate v0.37.0.1 v0.37.0
check_candidate v0.37.8.2 v0.37.8.1
fixture v0.37.0.1
printf '## Current Candidate\n- [v0.37.0.1 - Test](v0.37.0-rc.md)\n' > docs/releases/README.md
expect_rejection "truncated release notes link"
fixture v0.37.0.1.1
expect_rejection "five-part candidate"
echo "release candidate tests: ok"
