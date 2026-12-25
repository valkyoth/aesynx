#!/usr/bin/env sh
# Run after check-protocols.sh has populated the local TLC cache.
set -eu

root="$(pwd)"
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
mkdir -p "$tmp/scripts" "$tmp/models/protocols" "$tmp/bin"
cp scripts/check-protocols.sh scripts/validate-protocol-models.sh "$tmp/scripts/"
cp models/protocols/Grant.tla models/protocols/GrantHealthy.cfg "$tmp/models/protocols/"
printf 'Grant GrantHealthy\n' > "$tmp/models/protocols/cases.txt"

# Only replace transport. Run the real checksum verification and TLC.
cat > "$tmp/bin/curl" <<'EOF'
#!/usr/bin/env sh
set -eu
while [ "$#" -gt 0 ]; do
    case "$1" in
        https://*) url="$1" ;;
        -o) shift; output="$1" ;;
    esac
    shift
done
printf '%s\n' "$url" > fetched
cp "$fixture" "$output"
EOF
chmod +x "$tmp/bin/curl"
cd "$tmp"
export PATH="$tmp/bin:$PATH"
export AESYNX_TOOL_MIRROR=https://example.invalid/tools/
export fixture="$root/target/tla2tools-1.8.0.jar"
hash="$(sha256sum "$fixture" | cut -d ' ' -f 1)"

printf 'wrong bytes' > wrong.jar
if fixture=wrong.jar sh scripts/check-protocols.sh >log 2>&1; then
    echo "mirror tests: unexpected checksum acceptance" >&2
    exit 1
fi
grep -Fxq "${AESYNX_TOOL_MIRROR}tla2tools-$hash.jar" fetched
test ! -e target/tla2tools-1.8.0.jar
rm fetched
if AESYNX_TOOL_MIRROR=http://example.invalid sh scripts/check-protocols.sh >log 2>&1; then
    echo "mirror tests: accepted non-HTTPS mirror" >&2
    exit 1
fi
test ! -e fetched
sh scripts/check-protocols.sh >log
grep -Fxq "${AESYNX_TOOL_MIRROR}tla2tools-$hash.jar" fetched
grep -Fq 'No error has been found' log
rm fetched
sh scripts/check-protocols.sh >log
test ! -e fetched
rm target/tla2tools-1.8.0.jar
unset AESYNX_TOOL_MIRROR
sh scripts/check-protocols.sh >log
grep -Fxq 'https://github.com/tlaplus/tlaplus/releases/download/v1.8.0/tla2tools.jar' fetched
echo "protocol mirror tests: ok"
