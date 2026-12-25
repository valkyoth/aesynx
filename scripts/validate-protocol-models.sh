#!/usr/bin/env sh
set -eu

required=""
for notes in docs/releases/v*-rc.md; do
    [ -f "$notes" ] || continue
    case "${notes##*/}" in
        v0.37.0.1-rc.md) required="$required Grant EdgeCreate EdgeLifecycle EdgeRecovery FabricQueue Revoke ApStartup" ;;
        v0.37.1-rc.md) required="$required Grant EdgeCreate EdgeLifecycle EdgeRecovery" ;;
        v0.37.8-rc.md) required="$required FabricQueue" ;;
        v0.37.9-rc.md) required="$required Revoke" ;;
        v0.37.11-rc.md) required="$required ApStartup" ;;
    esac
done

# The same manifest drives TLC. A module file alone is not a runnable check.
cd models/protocols
awk -v required="$required" '
    function fail(msg) {
        print "protocol gate: " msg > "/dev/stderr"
        failed = 1
    }
    /^[[:space:]]*(#|$)/ { next }
    {
        if (NF < 2 || NF > 4 || (NF == 4 && $4 != "action")) {
            fail("malformed case at line " NR)
            next
        }
        for (i = 1; i <= NF; i++)
            if ($i !~ /^[A-Za-z][A-Za-z0-9_]*$/) fail("invalid name at line " NR)
        if (seen[$2]++) fail("duplicate configuration " $2)
        if (NF == 2) positive[$1] = 1
        else negative[$1] = 1
    }
    END {
        count = split(required, modules)
        for (i = 1; i <= count; i++) {
            name = modules[i]
            if (!positive[name] || !negative[name])
                fail("missing positive or negative coverage for " name)
        }
        exit failed
    }
' cases.txt

while read -r module config rest || [ -n "$module" ]; do
    case "$module" in ''|'#'*) continue ;; esac
    for file in "$module.tla" "$config.cfg"; do
        if [ ! -s "$file" ]; then
            echo "protocol gate: missing or empty $file" >&2
            exit 1
        fi
    done
done < cases.txt
