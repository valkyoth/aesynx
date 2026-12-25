#!/usr/bin/env sh
set -eu

# Keep the host-only model checker and its generated files out of the sources.
cd "$(dirname "$0")/.."
version=1.8.0
sha256=9b36e67cd0e1200c7c9cb7cb33ee3b23ace9df55d15e90a9a939f04a5a771ea1
jar="$PWD/target/tla2tools-$version.jar"
mkdir -p target
work="$(mktemp -d "$PWD/target/tlc.XXXXXXXX")"
trap 'rm -rf "$work"' EXIT

if [ -f "$jar" ]; then
    cp "$jar" "$work/tlc.jar"
else
    curl -fsSL "https://github.com/tlaplus/tlaplus/releases/download/v$version/tla2tools.jar" -o "$work/tlc.jar"
fi
printf '%s  %s\n' "$sha256" "$work/tlc.jar" | sha256sum -c -
if [ ! -f "$jar" ]; then
    cp "$work/tlc.jar" "$jar"
fi

cd models/protocols
check() {
    java -XX:+UseParallelGC -Xmx384m -cp "$work/tlc.jar" tlc2.TLC \
        -workers 1 -noGenerateSpecTE -metadir "$work/$2" -config "$2" "$1"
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

check Grant GrantHealthy
check Grant Grant
expect_violation Grant GrantPremature CommitBeforeUse

check FabricQueue FabricQueue
expect_violation FabricQueue QueueEarlyRead PublicationBeforeRead
expect_violation FabricQueue QueueEarlyScrub AckBeforeScrub
expect_violation FabricQueue QueueDirtyCancel CancelClearsDraft
expect_violation FabricQueue QueueStaleGeneration SlotIntegrity

check Revoke RevokeHealthy
check Revoke Revoke
expect_violation Revoke RevokeCachedProof NoLateStart action
expect_violation Revoke RevokeFreezeOnly StrongDrained
expect_violation Revoke RevokeTimeout TimeoutIsFailure
expect_violation Revoke RevokeForget StableDecision action
# The stronger guarantee must not hold for a prospective return.
expect_violation Revoke RevokeProspective ProspectiveOverclaim action

check EdgeCreate EdgeHealthy
check EdgeCreate EdgeCreate
expect_violation EdgeCreate EdgeSecondParent SingleParent
expect_violation EdgeCreate EdgeStaleCertificate NoOrphan
expect_violation EdgeCreate EdgeRecoverPermit CommitRequiresPermit action

check EdgeLifecycle EdgePromotion
check EdgeLifecycle EdgeLifecycle
expect_violation EdgeLifecycle EdgeWiden NoAmplification
expect_violation EdgeLifecycle EdgeIgnoreFreeze NoEscape action
expect_violation EdgeLifecycle EdgeFollowOrigin IndependentRoot
expect_violation EdgeLifecycle EdgeSkipChild CompleteCascade

check EdgeRecovery EdgeRecovery
check EdgeRecovery EdgeCleanup
expect_violation EdgeRecovery EdgeTimeoutLoss LossRequiresFences
expect_violation EdgeRecovery EdgeReplay NoReplay
expect_violation EdgeRecovery EdgeEarlyReuse SafeReuse

check ApStartup ApHealthy
check ApStartup ApAfterTimeout
check ApStartup ApStartup
expect_violation ApStartup ApDuplicate UniqueHardware
expect_violation ApStartup ApLate Permanent action
expect_violation ApStartup ApRetry Permanent action
expect_violation ApStartup ApUnfenced ReuseFenced
expect_violation ApStartup ApStale BoundArrival
expect_violation ApStartup ApSnapshot BoundArrival
expect_violation ApStartup ApDescriptor BoundArrival
expect_violation ApStartup ApWritable Sealed
expect_violation ApStartup ApReplay CurrentRoute
