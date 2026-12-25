#!/usr/bin/env sh
set -eu

# Keep the host-only model checker and its generated files out of the sources.
cd "$(dirname "$0")/.."
sh scripts/validate-protocol-models.sh
version=1.8.0
sha256=9b36e67cd0e1200c7c9cb7cb33ee3b23ace9df55d15e90a9a939f04a5a771ea1
jar="$PWD/target/tla2tools-$version.jar"
mkdir -p target
work="$(mktemp -d "$PWD/target/tlc.XXXXXXXX")"
trap 'rm -rf "$work"' EXIT

if [ -f "$jar" ]; then
    cp "$jar" "$work/tlc.jar"
else
    case "${AESYNX_TOOL_MIRROR:-}" in
        '') url="https://github.com/tlaplus/tlaplus/releases/download/v$version/tla2tools.jar" ;;
        https://?*) url="${AESYNX_TOOL_MIRROR%/}/tla2tools-$sha256.jar" ;;
        *) echo "protocols: AESYNX_TOOL_MIRROR must use HTTPS" >&2; exit 2 ;;
    esac
    curl -fsSL --proto '=https' --proto-redir '=https' "$url" -o "$work/tlc.jar"
fi
printf '%s  %s\n' "$sha256" "$work/tlc.jar" | sha256sum -c -
if [ ! -f "$jar" ]; then
    cp "$work/tlc.jar" "$jar"
fi

cd models/protocols
check() {
    java -XX:+UseParallelGC -Xmx384m -cp "$work/tlc.jar" tlc2.TLC \
        -workers 1 -noGenerateSpecTE -metadir "$work/$2" -config "$2" "$1" </dev/null
}

expect_violation() {
    # Distinguish a state invariant (12) from a transition property (13).
    case "${4:-invariant}" in
        invariant) category=Invariant; expected=12 ;;
        action) category='Action property'; expected=13 ;;
        *) exit 2 ;;
    esac
    status=0
    check "$1" "$2" > "$work/negative.log" 2>&1 || status=$?
    if [ "$status" -ne "$expected" ] || ! grep -Fxq "Error: $category $3 is violated." "$work/negative.log"; then
        cat "$work/negative.log" >&2
        echo "protocols: expected $2 to violate $3" >&2
        exit 1
    fi
    echo "protocols: $2 violated $3 as expected"
}

while read -r module config violation category || [ -n "$module" ]; do
    case "$module" in ''|'#'*) continue ;; esac
    if [ -n "$violation" ]; then
        expect_violation "$module" "$config" "$violation" "$category"
    else
        check "$module" "$config"
    fi
done < cases.txt
