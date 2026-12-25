#!/usr/bin/env sh
set -eu

root="$(pwd)"
validator="$root/scripts/validate-protocol-models.sh"
temp="$(mktemp -d)"
trap 'rm -rf "$temp"' EXIT
cd "$temp"
mkdir -p docs/releases
cp -R "$root/models" .
cases=models/protocols/cases.txt

reject() {
    if sh "$validator" >/dev/null 2>&1; then
        echo "protocol gate tests: accepted $1" >&2
        exit 1
    fi
}

check_release() {
    notes="docs/releases/$1-rc.md"
    printf '# Aesynx %s Release Candidate Notes\n' "$1" > "$notes"
    sh "$validator"
    shift
    for model in "$@"; do
        for kind in positive negative; do
            awk -v model="$model" -v kind="$kind" '
                $1 != model || (kind == "positive" ? NF > 2 : NF == 2)
            ' "$root/$cases" > "$cases"
            reject "$notes without $kind coverage for $model"
        done
        cp "$root/$cases" "$cases"
    done
    rm "$notes"
}

check_release v0.37.1 Grant EdgeCreate EdgeLifecycle EdgeRecovery
check_release v0.37.8 FabricQueue
check_release v0.37.9 Revoke
check_release v0.37.11 ApStartup
check_release v0.37.0.1 Grant EdgeCreate EdgeLifecycle EdgeRecovery FabricQueue Revoke ApStartup

for file in Grant.tla GrantHealthy.cfg GrantPremature.cfg; do
    : > "models/protocols/$file"
    reject "empty $file"
    rm "models/protocols/$file"
    reject "missing $file"
    cp "$root/models/protocols/$file" models/protocols/
done
printf 'Grant GrantHealthy\n' >> "$cases"
reject "duplicate case"
echo "protocol gate tests: ok"
