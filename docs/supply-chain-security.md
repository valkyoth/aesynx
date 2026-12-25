# Aesynx Supply-Chain Security

Status: policy

Aesynx is an operating-system project. Build tools, dependencies, CI workflows,
boot assets, generated images, and release scripts are part of the security
boundary.

## Dependency Rules

- Dependencies must come from crates.io unless explicitly reviewed.
- Git dependencies require pinned revisions.
- Build scripts and procedural macros are executable code and require review.
- `*-sys` crates and vendored native code require architecture and license
  review.
- License exceptions must be narrow and documented in `deny.toml`.
- Advisory ignores must include an exposure analysis and removal condition.
- Unknown registries and unknown git sources are denied.

## Required Checks

Baseline:

```bash
scripts/checks.sh
scripts/check-protocols.sh
cargo deny check
cargo audit
scripts/generate-sbom.sh
```

The [protocol checker](protocol-models.md) is a host-only test tool. The
script verifies the TLA+ tools JAR against its pinned SHA-256 on every run,
including cache hits. Review the upstream release and checksum together
before updating the pin. Neither Java nor TLC ships in the kernel image.

On a cache miss the default source is the upstream GitHub release. To use
a reviewed copy, publish the identical JAR as `tla2tools-<sha256>.jar` at
an HTTPS base URL. Set `AESYNX_TOOL_MIRROR` locally or as a public GitHub
Actions repository variable. Use a URL without credentials. A configured
mirror replaces the upstream source; download or checksum failure stops
the run. No mirror is required for a normal build.

Active and future release gates:

- Release-profile kernel/image build check.
- QEMU boot smoke with serial markers.
- Toolchain, Limine, xorriso, and QEMU version capture.
- SBOM for source workspace and generated release artifacts.
- Release notes with artifact checksums.
- Signed tag verification.
- Reproducible kernel/image build check.
- Crypto-agility review for signed boot capsules, package metadata, update
  metadata, entitlement receipts, and remote identity formats.

## Review Triggers

Require security review for:

- New dependencies.
- Dependency updates that add build scripts or proc macros.
- New CI actions.
- New release scripts.
- New bootloader/image-generation tools.
- New boot capsule, signing, verification, TPM measurement, or Secure Boot
  integration code.
- New WASM runtime dependencies.
- New package manager, registry, package signing, transparency-log,
  entitlement, or paid-marketplace code.
- New cryptography, random number, signature, post-quantum, or hybrid
  verification dependencies.
- New stable metadata fields that store public keys, signatures, KEM outputs,
  certificates, or algorithm identifiers.
- New AI model loading or inference dependencies.

## Non-Claims

The current repository has a QEMU smoke-tested research boot image. It does not
yet provide reproducible release artifacts, measured boot, signed images, or a
verified dependency closure. The v0.4 image manifest records Rust and host
boot-tool versions, but it is not yet a full provenance or attestation system.
