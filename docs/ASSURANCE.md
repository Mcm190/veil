# Security assurance case

This page argues why Veil meets its security requirements, and points to the evidence. It
does not repeat the detail: follow the links.

## Requirements

What Veil promises, and what it does not, is in [TRANSPARENCY.md](TRANSPARENCY.md). In short:
only admitted members can read or change call media, names and chat; removed members lose
access to new media; helper nodes (relays, forwarders, rendezvous) never get conversation
keys; and Veil sends no telemetry and uses no default servers.

## Threat model and trust boundaries

The threat model is in [ARCHITECTURE.md §5.2](ARCHITECTURE.md#52-threat-model). The trust
boundaries are:

| Boundary | Untrusted side | Trusted side |
|---|---|---|
| Network | Every packet from the network, including from members | The local Veil process after decryption and checks |
| Helper nodes | Relays, forwarders, rendezvous nodes | Members holding the MLS group keys |
| Admission | Invite links and join requests | The host's approval and the MLS commit |
| Update | Downloaded packages | The signed release manifest checked against the built-in public key |
| Embedding host app (planned, [ADR 0006](adr/0006-shared-engine-provider-contract.md)) | Calls from another application | The engine's provider contract. It is proposed, not built: today's Android entry points only launch the app UI |

The roadmap's [data ownership and trust boundaries](ROADMAP.md#data-ownership-and-trust-boundaries)
section explains who owns which data.

## Secure design principles applied

- **Least privilege:** helper nodes see metadata only; relay-only members stay relay-only.
- **Fail closed:** frames that fail authentication or replay checks are dropped; admission
  needs host approval; an update with a bad signature is refused.
- **Economy of mechanism:** one MLS ciphersuite, and standard primitives from established
  libraries: RustCrypto, `ed25519-dalek` and `hpke`, with MLS (RFC 9420) through `openmls`.
  Veil invents no primitives. Its own constructions are built on them: the small MLS crypto
  backend, the SFrame-style frame layer, the knock and nearby discovery. Known-answer tests
  pin the frame and MLS crypto bytes.
- **Complete mediation:** every received frame is decrypted and checked before use; group
  membership changes go through MLS commits.
- **Open design:** the protocol and code are public; the known leaks are listed in
  TRANSPARENCY.md.
- **No unsafe code** outside the documented exceptions (the media FFI modules and the
  Android launcher): the workspace sets `unsafe_code = "forbid"` (TRANSPARENCY.md §5 lists
  them).

## Countering common weaknesses

| Weakness | Counter-measure | Evidence |
|---|---|---|
| Memory errors | Rust, `unsafe` forbidden by default | `Cargo.toml` workspace lints |
| Malformed input from the network | Parsers reject invalid input; fuzzing of the frame, app-message and UPnP parsers | `fuzz/`, `.github/workflows/fuzz.yml` |
| Weak or misused cryptography | MLS via openmls with one ciphersuite, `MLS_128_DHKEMX25519_CHACHA20POLY1305_SHA256_Ed25519` (128-bit security level); RustCrypto, `ed25519-dalek` and `hpke` underneath; known-answer tests | `crates/veil-group/src/provider.rs`, [TRANSPARENCY.md §4](TRANSPARENCY.md#4-dependencies-and-licences), [ARCHITECTURE.md §5.1](ARCHITECTURE.md#51-layers) |
| Vulnerable dependencies | cargo-deny advisories in CI and daily, Dependabot | `deny.toml`, `.github/workflows/audit.yml` |
| Code-level flaws | clippy with `-D warnings` and CodeQL, both required checks on `main` | `.github/workflows/ci.yml` (the `test` job), `.github/workflows/codeql.yml` |
| Code-level flaws | SonarQube Cloud analyses pull requests and `main` (not a required check) | The [`UCSLabs_veil` project](https://sonarcloud.io/summary/new_code?id=UCSLabs_veil), run by SonarSource's GitHub app rather than a workflow; its badge is in the README |
| Tampered updates or workflows | Signed release manifest, Authenticode, pinned actions, zizmor, tag-only release environment | [RELEASING.md](RELEASING.md), [CODE_SIGNING.md](CODE_SIGNING.md) |

## Known gaps

Veil has had no independent security audit. The known leaks and untested areas are in
TRANSPARENCY.md sections 2, 6 and 7. Report problems as described in
[SECURITY.md](../SECURITY.md).
