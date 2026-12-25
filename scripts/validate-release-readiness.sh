#!/usr/bin/env sh
set -eu
. "$(dirname "$0")/release-tag.sh"

if [ "$#" -ne 1 ]; then
    echo "release readiness: usage: scripts/validate-release-readiness.sh vX.Y.Z[.G]" >&2
    exit 2
fi

tag="$1"

if ! valid_release_tag "$tag"; then
    echo "release readiness: tag must look like vX.Y.Z or vX.Y.Z.G: $tag" >&2
    exit 2
fi

if [ -e PENTEST.md ]; then
    echo "release readiness: root PENTEST.md is still present; resolve and delete it before release" >&2
    exit 1
fi

if git rev-parse -q --verify "refs/tags/$tag" >/dev/null; then
    echo "release readiness: tag already exists locally: $tag" >&2
    exit 1
fi

report="security/pentest/$tag.md"
release_notes="docs/releases/$tag-rc.md"

if [ ! -s "$report" ]; then
    echo "release readiness: missing pentest report: $report" >&2
    exit 1
fi

if [ ! -s "$release_notes" ]; then
    echo "release readiness: missing release notes: $release_notes" >&2
    exit 1
fi

if ! grep -Fxq "# Aesynx $tag Release Candidate Notes" "$release_notes"; then
    echo "release readiness: release notes must contain exact title for $tag" >&2
    exit 1
fi

case "$tag" in
    v0.37.*) sh "$(dirname "$0")/validate-protocol-models.sh" ;;
esac

if [ -f Cargo.toml ] && ! grep -q '^members = \[\]$' Cargo.toml; then
    if [ ! -s sbom/aesynx.spdx.json ]; then
        echo "release readiness: missing generated SBOM: sbom/aesynx.spdx.json" >&2
        exit 1
    fi
fi

head_commit="$(git rev-parse HEAD)"
parent_commit=""
if git rev-parse -q --verify HEAD^ >/dev/null; then
    parent_commit="$(git rev-parse HEAD^)"
fi

if ! grep -Fxq "Tag: $tag" "$report"; then
    echo "release readiness: report must contain exact tag line: Tag: $tag" >&2
    exit 1
fi

if ! grep -Fxq "Commit: $head_commit" "$report" \
    && { [ "$parent_commit" = "" ] || ! grep -Fxq "Commit: $parent_commit" "$report"; }; then
    echo "release readiness: report must target current HEAD or first parent: $head_commit" >&2
    exit 1
fi

if ! grep -q '^Status: PASS$' "$report"; then
    echo "release readiness: report must contain Status: PASS" >&2
    exit 1
fi

if ! grep -Eq '^Tester: .*[^[:space:]].*$' "$report"; then
    echo "release readiness: report must contain non-blank Tester field" >&2
    exit 1
fi

if ! grep -Eq '^Date: [0-9]{4}-[0-9]{2}-[0-9]{2}$' "$report"; then
    echo "release readiness: report must contain Date: YYYY-MM-DD" >&2
    exit 1
fi

if ! grep -Eq '^Scope: .*[^[:space:]].*$' "$report"; then
    echo "release readiness: report must contain non-blank Scope field" >&2
    exit 1
fi

if grep -qE 'TODO|TBD|Status: FAIL|Status: BLOCKED' "$report"; then
    echo "release readiness: report contains unresolved status text" >&2
    exit 1
fi

echo "release readiness: ok for $tag"
