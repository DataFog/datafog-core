# Changelog

This changelog starts October 22, 2026. The changelog policy applies
to changes from this point forward; earlier changes are not backfilled.
Earlier release notes are in [docs/releases](docs/releases/).

## [Unreleased]

## [2.1.0] - 2026-12-14

### Added

- Rust, Node, WASM and the browser FogVault adapter can now save exact originals for restoration without adding future recall matches. This opt-in path upgrades saved workspaces to snapshot v5, which older readers cannot open.

### Fixed

- Prevent remembered numbers from masking fragments of decimal and grouped amounts. Standalone numbers can still match.

## [2.0.0] - 2026-12-08

### Added

- `datafog_core::errors` exposes the error catalog in Rust: `Code` with each
  code's action and default message, `Action` with its default line, and
  `REPORT_EMAIL`. `workspace::ErrorCode::code()` maps each workspace failure to
  its catalog code.
- `PrivacyErrorCode::code()` maps each scanning and transformation failure to
  its catalog code.
- `ModelError::catalog_code()` maps each model failure to its catalog code.
- `Code::report()` builds the `code`, `detail`, `action`, and `message` fields
  that bindings report for an error.
- `@datafog/wasm` and `@datafog/node` ship the error catalog as
  `errors.json`.
- `@datafog/core-fogvault-node`, `@datafog/core-fogvault-browser`,
  `@datafog/core-sqlite-browser`, and `@datafog/core-fogvault-legacy-browser`
  ship the error catalog as `errors.js`.
- The `vault.cancelled` catalog code reports vault changes the app cancelled.

### Changed

- Rust callers: workspace errors raised by Core now use `InputLimit`,
  `CapacityLimit`, `RangeLimit`, or `ArithmeticLimit` instead of
  `ErrorCode::ResourceLimit`. All four still serialize as `resource_limit`, so
  binding output is unchanged.
- Breaking: `DataFogError.code` in `@datafog/wasm` and `@datafog/node` is now a
  catalog code, such as `vault.closed`. The previous code is now `detail`,
  `action` says what resolves the error, and `message` is the catalog's default
  message.
- Binding `resource_limit` errors report `scan.input_too_large`, `vault.full`,
  `internal.invalid_request`, or `internal.unexpected`, depending on the limit.
- `BrowserWorkspaceError` from `@datafog/wasm/cnn/workspace` extends
  `DataFogError`.
- Breaking: `code` on `datafog_core` exceptions is now a catalog code, such as
  `vault.closed`. The previous code is now `detail`, `action` says what
  resolves the error, and `str(error)` is the catalog's default message.
- Binding failures that raised plain `RuntimeError`, such as result
  serialization failures, now raise `DataFogInternalError` with the
  `internal.unexpected` code.
- Breaking: `code` on `DataFogVaultError` (`@datafog/core-fogvault-node`) and
  `FogVaultWorkspaceError` (`datafog-fogvault`) is now a catalog code, such as
  `vault.closed`. The previous code is now `detail`, and `action` says what
  resolves the error.
- Breaking: both FogVault packages report the same `detail` for the same
  failure. Python storage failures use snake_case details such as `capacity`
  and `vault_conflict` instead of `Capacity` and `Conflict`; Node reports
  `foreign_plan`, `occupied_destination`, and `owner_closed` instead of
  `foreign_change`, `destination_occupied`, and `closed_owner`; and Python
  reports `reopen_required` when an owner must be reopened.
- Breaking: `code` on `WorkspaceVaultError` (`@datafog/core-fogvault-browser`
  and `@datafog/core-sqlite-browser`) and `LegacyImportError`
  (`@datafog/core-fogvault-legacy-browser`) is now a catalog code, such as
  `vault.closed`. The previous code is now `detail`, `action` says what
  resolves the error, and `message` is the catalog's default message.
- Breaking: `@datafog/core-fogvault-browser` reports FogVault vault failures as
  `WorkspaceVaultError` with the native packages' details, such as
  `vault_conflict` instead of `Conflict`. `@datafog/core-sqlite-browser`
  reports `not_found`, `vault_conflict`, and `operation_reused` instead of
  `NotFound`, `conflict`, and `request_reused`, and the legacy importer
  reports `import_cancelled` instead of `cancelled`.

### Removed

- Breaking for Rust callers: `workspace::ErrorCode::ResourceLimit`. Use
  `InputLimit`, `CapacityLimit`, `RangeLimit`, or `ArithmeticLimit`.

### Fixed

- Replace the yanked serde 1.0.229 with 1.0.230 in the Core and FogVault
  Native lockfiles.

## [1.8.1] - 2026-12-07

### Fixed

- Embedded CNN mailing addresses stop at a US postal code before a following
  labeled date or contact field, preventing address spans from conflicting with
  DATE and PHONE findings during transformation (#274).

### Security

- Update locked serde_json to 1.0.157 for RUSTSEC-2026-0649 and
  RUSTSEC-2026-0650, and replace the yanked pin-project-lite 0.2.17 with 0.2.19.

## [1.8.0] - 2026-11-18

### Changed

- Release coordinated Core SDK and companion packages at 1.8.0. Finding
  boundaries change for EMAIL; consumers pinned to `<1.8` must admit the new
  minor line to receive the mixed-script boundary fix.
- Replace the verification CLI's unmaintained Chrono timestamp dependency with
  Jiff, preserving UTC report and directory formats. Jiff is used by the
  verification CLI.

### Fixed

- Return JavaScript-owned Node byte buffers to prevent workspace and restore
  shutdown aborts during background garbage collection.
  This avoids the external-buffer shutdown race in Node 24.22.2 and 25.8.2
  without changing the public byte-array APIs.
- Report every ASCII-form EMAIL in text written without spaces (#272). Since
  1.5.0 a non-ASCII letter between two addresses was read as part of the first
  address's top-level domain, so `alice@example.comとbob@example.net` produced
  one finding and redacted to `[EMAIL]@example.net`; both addresses are now
  found. A sentence in another script in front of an address is no longer read
  as its local part, so `SSNは123-45-6789でメールはalice@example.comです`
  reports `alice@example.com` and the SSN separately. Internationalized and
  accented addresses such as `用户@例子.广告` and `jörg@müller.de` keep their
  full span. A local part that mixes another script with a trailing ASCII name
  in front of a Latin domain (`用户alice@example.com`) is now reported from the
  ASCII name. See the [email boundaries guide](docs/guides/email-boundaries.mdx).
- The same policy narrows mixed-script local parts and final domain labels:
  `δοκιμήtest@example.com` reports `test@example.com`, and
  `alice@example.coм` (Cyrillic `м`) reports `alice@example.co`. The excluded
  letters stay visible. These shapes cannot be distinguished from surrounding
  unspaced prose; complete coverage of every mixed-script address is not
  guaranteed. Both examples have shared Rust/Python/Node/WASM fixtures.

## [1.7.0] - 2026-11-17

### Changed

- Release coordinated Core SDK and companion packages at 1.7.0, including the
  EMAIL and PHONE boundary fixes and Intel macOS retirement, and update current
  SDK and companion installation examples to 1.7.0. Core 1.5.0 and 1.6.0
  contain the EMAIL boundary regression tracked in #266; version constraints
  such as `<1.7` must be updated to admit the fixed release.

### Fixed

- Restore EMAIL findings after surrounding source dots and field delimiters,
  including the four reported adjacent/prose cases missed in 1.5.0 and published
  1.6.0. Refine text values while retaining ENV/SQL mailbox punctuation and
  original-source offsets.
- Report an EMAIL that directly follows one or more dots instead of dropping
  it, in text, ENV and SQL formats, restoring 1.4.0 coverage:
  `see [1].alice@example.com`, `me...alice@example.com` and
  `KEY=".alice@example.com"` find `alice@example.com`. This replaces the 1.5.0
  malformed-local rejection: `bob..x@example.com` is reported from `x`
  (`x@example.com`), and the text before the dots is not covered by the span.
  Label, quote, field-delimiter and markup trimming are unchanged.
- Report a PHONE directly after `<digit>,` whenever it passes phone validation,
  as in 1.4.0, so CSV rows with a numeric column are found again:
  `2,+1-202-555-0143`, `row 2,202-555-0143,ok`, `1,34,2025550143`, every number
  in `2025550143,2025550144`, and `+CC.subscriber` numbers such as
  `7,+1.2025550143`. Accepted false positives: a decimal-comma value with
  exactly ten fractional digits that pass validation (`2,7182818285`), or eleven
  starting with 1; a ten-digit integer after another numeric column; and a
  signed decimal after a numeric column (`20,+86.528387`).
- After `<digit>,` an unsigned candidate with exactly one dot and no other
  separator is treated as a decimal and not reported, so float columns such as
  `6,306.2723362` stay clean. Recall cost: `2,202.5550143` and
  `2,1.2025550143`, which 1.4.0 reported, are rejected. A candidate starting
  with `+` is never treated this way; a `+` number followed by a fraction is
  reported with the fraction inside the span (`2,+442079460958.5` reports
  `+442079460958.5`). Unsigned decimals not preceded by `<digit>,`, such as
  `249.2754083` at the start of a line, are reported as before.
- Report a PHONE directly after `<digit>.` when it has `+`, parentheses or a
  separator other than a dot (`3.202-555-0143`). Unseparated and dotted runs
  after `<digit>.` stay rejected (`3.14159265358`, `7.202.555.0143`), including
  dotted phones such as `2.202.555.0143`, which 1.4.0 reported.
- Match PHONE on each line separately; the line breaks are LF, CR, VT, FF, NEL
  (U+0085), U+2028 and U+2029. A number at the end of a line is reported when
  the next line starts with a digit, as is a number on a line that follows one
  ending in `1`: every row of `1,+44 20 7946 0958\n2,+44 20 7946 0958` is
  found, where 1.5.0 and 1.6.0 dropped the first. No PHONE span contains a line
  break. A `+` number wrapped across a break is reported up to the break when
  that part has enough digits (`+44 20 7946\n0958` reports `+44 20 7946`),
  leaving the trailing digits uncovered. Digit groups separated by VT, FF, NEL,
  U+2028 or U+2029 are no longer joined into one number, a difference from
  1.6.0; groups separated by LF or CR were already not joined.
- Correct the documented Linux glibc minimum for the `datafog-fogvault` 1.6.0
  wheel to 2.38; base `datafog-core` GNU wheels retain their 2.28 minimum.

### Removed

- Remove Intel macOS from Core model, application-vault and publication CI. Future
  releases no longer ship Intel macOS Python wheels or the Node `darwin-x64`
  native package; existing published versions remain available. Source builds
  remain possible but are no longer qualified by this CI matrix.

## [1.6.0] - 2026-11-16

### Added

- Add Python `ApplicationVault` for application-scoped encrypted native Workspace
  persistence: OS credentials or explicit file/external keys, process locking,
  authenticated compare-and-save, durable activation before handoff, and refresh
  before restore. Add application-vault latency/contention benchmarks.
- Expose Python `Workspace.prepare_forget` with the existing snapshot-v4 expired
  marker semantics; Workspace contract 1 and marker formats stay unchanged.
- Add request-local literal-phrase `deny` rules to text and structured scans in
  Rust, Python, Node.js and browser WASM, with explicit case sensitivity and
  Unicode letter/number/underscore word or substring boundaries. `DENYLIST`
  findings preserve source offsets and take precedence over allowlists, entity
  filters and Workspace not-sensitive choices while the rule is supplied.
  Existing callers without rules retain their behavior. See the
  [literal-denylist contract](docs/reference/literal-denylists.mdx).

### Changed

- Require real macOS Keychain, Windows Credential Manager and Linux Secret Service
  qualification at the exact release commit before package publication.

## [1.5.0] - 2026-11-15

### Changed

- Update current SDK and companion installation examples to the coordinated 1.5.0 PyPI, crates.io and npm releases.

- Prepare Core 1.5.0 as a minor privacy-correctness release with public APIs and model/Workspace wire contracts preserved; document the masking, coverage and validation corrections in the 1.5 migration guide.

- Release the GIL for the Rust work behind the synchronous Python `transform`,
  `scan_and_transform`, `scan_structured`, `discover_fields`,
  `transform_structured`, and `scan_and_transform_structured` calls, so other
  threads keep running during a scan or transform and a Rust panic surfaces as a
  `RuntimeError`.

- Correct the dev environment docs to describe the composed devcontainer instead
  of a `.cursor/Dockerfile` build, pin the devcontainer base image by digest, and
  build with `--frozen-lockfile` so a stale feature lock fails instead of being
  rewritten.

- Text-mode email scanning trims label syntax by default: a leading
  `identifier=` prefix and a wrapping opening quote no longer belong to the
  reported span, so `email=alice@example.com` reports `alice@example.com` and
  fenced or quoted values report the address itself. Inner `=` stays in the
  local part, and digit-led or punctuation-led local parts are unchanged.
  `format: "env"` and `format: "sql"` keep their existing slice semantics. This
  adds and re-spans EMAIL findings, so it is a MINOR. See ADR 006.

### Security

- Reject cyclic or excessively nested Python configuration and synchronous async-provider callbacks without interpreter crashes or hung requests. Caught Rust panics expose a fixed error with no scanned text or stderr payload.
- Reject malformed reserved token prefixes before provider side effects; bound token-header parsing and reject unsafe caller-supplied redaction labels. Mask reveal counts always leave at least one code point masked.

### Fixed

- Validate the same bundled licence text across LF and Windows CRLF line endings, so combined Python release checks accept qualified Windows wheels while still rejecting missing or changed notices.

- Install and smoke-test s390x Python wheels in the native PyPA manylinux 2.28 image with its CPython 3.12 interpreter, so release verification does not depend on a missing Docker Python architecture.

- Redact complete IPv4-mapped IPv6 addresses, reject ambiguous short IPv6 shapes, and keep query fields, dotted keys, markup, and Unicode mailbox characters out of incorrect email spans.
- Combined scan-and-transform calls preserve intersecting detector coverage across SDKs and JSON fields; explicit transforms retain strict review requirements.
- Avoid CREDIT_CARD findings inside German IBANs or spanning phone-plus-ZIP groups and IMEI labels, scan isolated-digit card runs linearly while retaining valid bounded cards, and recognize JCB, Diners, Maestro and Luhn-valid UnionPay prefixes. Recognize ISO date prefixes before `T` timestamps; reject phone matches across lines, labelled tax IDs and decimal fractions, and ZIP fragments inside prices or hyphenated IDs.
- Recognize escaped-newline PEM and OpenPGP private-key armor, API credentials in URL userinfo, and trim trailing punctuation from embedded-model spans.
- Python findings and ranges support hashing, pickling and copying, validate reversed ranges, expose their defining module and package version, and use Python-style representations. The legacy panic test helper is deprecated and no longer panics.

- Stop tracking the 24MB `datafog_core.abi3.so` build artifact that
  `maturin develop` leaves in `bindings/python/python/datafog_core/`, and ignore
  it. It was committed by accident in 1.2.0.

- Phone detection accepts exchange codes starting with 1. The North American
  Numbering Plan forbids it, but `(555) 123-4567` and similar form and fictional
  data are everywhere, and the area-code check already carries the Unix-timestamp
  protection. This adds findings, so it is a MINOR, not a patch: 1.2.0 is
  superseded.

## [1.4.0] - 2026-11-15

Promotes the entries above. Text-mode email scanning now trims label syntax,
which adds and re-spans EMAIL findings, so this is a MINOR under
`VERSIONING.md`.

## [1.3.1] - 2026-11-14

Promotes the entries above. Verification tooling, the Python binding's GIL
release, and dev environment enforcement only: no finding, span or label
changes, so this is a PATCH under `VERSIONING.md`.

## [1.3.0] - 2026-11-14

Promotes the fix above. 1.2.0 published before it merged, so 1.2.0 is
superseded rather than yanked.

### Added

- `EmbeddedCnnDetector` in the Python binding: the pinned `statements-v1` CNN for
  prose recipient names (`PERSON`) and mailing-address blocks (`ADDRESS`),
  compiled into the extension behind `embedded-cnn`. `scan`, `scan_model`,
  `describe` and `scan_disabled` mirror the browser detector and reuse the
  65,536-byte, 8,192-token and 1,024-finding limits. Weights authenticate at
  construction; input over a limit fails rather than truncating.
- `musllinux_1_2` x86_64 and aarch64 wheels, so Alpine and other musl images
  install from a wheel instead of the sdist and a Rust toolchain.
- `s390x`, `powerpc64le` and `aarch64-pc-windows-msvc` wheels.
- `VERSIONING.md` and `docs/reference/embedded-cnn.mdx`.

### Changed


- `Development Status` is now `5 - Production/Stable`.
- `PERSON` and `ADDRESS` prose coverage no longer implies a model download or an
  external interpreter.
- Compose the development container from shared DataFog devcontainer features
  (`build-tools`, `node-pinned`, `python-tools`, `rust-pinned`, `playwright`)
  instead of the hand-rolled `.cursor` image build, pin the resolved feature
  digests in `.devcontainer/devcontainer-lock.json`, and add
  `scripts/check-devcontainer-pins.sh` so feature options cannot drift from
  `.nvmrc`, `rust-toolchain.toml`, `Cargo.lock` and the playwright pin.

- Add a state-machine reference for Core workspace, restore, conversation,
  model-session, native/browser vault owners, and host persistence lifecycles,
  including retry and concurrency invariants and regression evidence.

## [1.1.0] - 2026-11-11

Promote 1.1.0-rc.1 to stable with the same runtime scope. The additions and fixes
below remain unchanged; extension integration and acceptance are tracked separately.

## [1.1.0-rc.1] - 2026-11-04

### Added

- Bundle the statement recipient-name and mailing-address CNN in Core's browser
  WASM detector, with default-enabled extension scanning and an explicit disable
  control that preserves saved Workspace restoration.
- Add an optional SQLite3 Multiple Ciphers browser Workspace backend for
  encrypted local persistence, approved save-before-activation, and reopen/restore.

- Node/WASM `Workspace.prepareForget` and browser `FogVaultWorkspace.prepareForget` expose
  host-selected mapping expiry through the existing save-and-activate lifecycle.

- Rust `Workspace::prepare_forget` drops committed values by marker code and
  retires their codes, so old markers report `Expired` instead of restoring to
  a later value. A forget writes snapshot version 4, which Core 1.0 cannot read.

### Fixed

- Keep adjacent phone/email, card, credential URI, date, IP and ZIP values within
  their own detector spans, so delimiter-joined input can be transformed and
  reviewed without swallowing neighboring values.

- Reopen snapshots after more than 20,000 mapping retirements or retained label
  counters; the live-entry limit no longer rejects valid retirement history.

- Allow bounded PyPI replication time for missing expected wheels after upload,
  while immediately rejecting unexpected files or mismatched SHA-256 values.

- Wait up to ten minutes for accepted npm uploads to finish registry processing;
  verify the exact public archive without submitting a duplicate upload.

- Regenerate Cargo-owned `Cargo.toml.orig` when staging qualified crates for
  publication, so packages with broad include rules pass normal Cargo verification.

## [1.0.0] - 2026-10-30

### Security

- Update locked Tokio to 1.53.3 for RUSTSEC-2026-0386 (AsyncFd I/O safety);
  retain the Rust 1.88 support floor.

### Added

- Core v1 exposes a Rust-backed Workspace contract identifier in
  every SDK and checks a reviewed API/type/snapshot inventory alongside installed
  parity. Current v3 writes and v1/v2 reads keep their existing semantics.
- `cargo dfv check --core-sdk` qualifies actual packed SDK contracts and
  approved-value recall while retaining separate model accuracy measurements.

- Optional native Node and Python FogVault owners expose approved save/reopen,
  recovery, conversation and restore-stream flows through the shared Rust owner.
  `cargo dfv build --fogvault-languages` and `check --fogvault-languages` verify
  installed npm/wheel candidates and Node–Python shared-vault interoperability.
  Publication requires passing joint native/browser and native-language
  CI evidence for the exact release commit.

- An optional import-only browser reader authenticates supported v1/v2 Core
  reference backups and migrates them into fresh FogVault destinations after
  approval. It preserves source archives and uses the existing legacy crypto;
  compatibility with an unidentified shipping extension is not established.

- Optional Core-owned native Rust and browser FogVault integrations
  save exact Workspace bundles before activation, bind complete heads and record
  identity, revoke Core handles on lock, and require fresh review after uncertain
  saves. Authenticated-bundle recovery stages a fresh destination without
  overwriting existing state. The new `cargo dfv build --fogvault` and
  `cargo dfv check --fogvault` commands prepare and verify actual integration
  candidates, including the exact published Core beta.3 regression.

### Changed

- Identify the source repository in optional Core–FogVault npm package metadata
  so registry provenance resolves to the owning public project.
- Document exact Core 1.0 and FogVault 0.1 installation paths, supported package
  targets and the separate publication/extension-acceptance boundaries.

- Native FogVault Node packages use checked platform binaries and a single
  assembled archive; Python wheels include their README and MIT license. Core
  release qualification also verifies real Rust registry-style archives.

- Release aligned Core SDK and integration package versions as 1.0.0. The exact
  published beta.3 compatibility regression is retained.
- Node's public declarations omit private transport functions that were never
  exported by its public runtime; generated declarations and installed type
  tests enforce that boundary.

- Integrated FogVault owners admit one active prepared change per owner before
  cloning Core state. Discard, drop, confirmed consumption and close release the
  slot; another preparation returns `resource_limit` without changing saved state.
  Near-capacity native observations document memory costs without claiming a
  device floor or production memory SLA.

- Environment diagnosis uses the installed, pinned Playwright package and checks
  that the Chromium executable exists. Missing tools fail with local setup
  instructions rather than invoking an implicit package-download fallback.
- Verification resolves the current Core checkout before the binary's build-time
  path, preventing shared build caches from testing another worktree's inputs.
- Apply lowercase product names and brand-orange badges to the repository README.

- Update the documentation site with the Redacted line identity, self-hosted Geist
  fonts, lowercase product names, and matching light and dark themes.

### Fixed

- Retain exact base SDK publication archives and SHA-256 receipts before upload;
  npm publishes those same archives with lifecycle hooks disabled.

- Build and install the optional Python FogVault wheel with the optimized release
  profile during qualification, so the tested wheel is the publication artifact.

- Python publication rejects existing distribution files instead of silently
  accepting them on retry. Partial releases require comparing public checksums
  and selecting only missing, qualified artifacts.

## [0.5.0-beta.3] - 2026-10-29

### Added

- Native Python and Node workspace APIs expose staged review/preparation, saved-head
  activation, recall, protected choices, recovery and typed lifecycle errors through
  the shared Rust Core.
- Strict buffered and explicit opt-in progressive restoration accept UTF-8/UTF-16
  chunks across all four SDKs. Progressive failures retain prior delivery counts and
  stop incomplete; strict restoration keeps whole-response atomicity.
- Content-free operation history, exact recorded-history counts and explicit pages
  use staged v3 saves. All rows remain retained within the provisional 100,000-row
  ceiling, with 256 recovery-only slots and explicit capacity failures.
- Saved conversation intents reserve confirmation capacity before handoff. Trusted
  observed-send transactions establish scoped issuance and one-time site binding;
  unresolved intents pause that conversation's scoped restore, including streams.
- Python/Node encrypted reference hosts demonstrate authorized key lookup, complete-head
  CAS, crash/lost-acknowledgment recovery and cooperative streaming cancellation.
- `cargo dfv parity --workspace` enforces actual Rust/Python/Node/browser-WASM
  foundation, streaming, operation and conversation profiles, plus separately counted
  encrypted-host and plan-pressure proofs, with source/package/output receipts.

### Changed

- Publish coordinated `0.5.0-beta.3` packages (Python `0.5.0b3`). Legacy v1/v2
  reads and no-ops preserve bytes; an approved real save/recovery can upgrade to the
  coordinated v3 layout, which beta.1 and beta.2 cannot open. Snapshot/API permanence
  remains deferred beyond this functional prerelease.
- WASM TypeScript errors include `invalid_policy` and nullable absent finding/input
  indices, matching actual Core failures and native Node.

### Fixed

- Private snapshot encoding wipes replaced native buffers and failed serialized
  prefixes. Successful exports retain their existing caller-owned bytes.

## Previously recorded changes through 0.5.0-beta.2

### Changed

- Prepare `0.5.0-beta.2` (Python `0.5.0b2`): sources, recall, exact saved choices,
  combined protected review, scoped detector rules and stronger backup passwords.
  Old vaults retain v1 bytes until a real approved saved upgrade; beta.1 cannot
  open upgraded policy-v2 state. Native workspace bindings remain beta.3 work.

- New browser workspace backups require password reauthentication and use
  Argon2id with 256 MiB and three passes, replacing the older password wrapper.
  Legacy backups remain importable; restored new backups retain the stronger
  profile for password unlock.

- Prepare `0.5.0-beta.1` (Python `0.5.0b1`) as a developer integration
  release: persistent workspace handoff/restore and optional English browser Small
  model sessions. Pin this beta exactly and recreate disposable development vaults
  on upgrades; snapshot compatibility remains provisional.

- Toolchain versions are now pinned in repository root files (`rust-toolchain.toml`, `.nvmrc`, `Cargo.lock`, `bindings/wasm/package.json`) as the single source of truth; the Dockerfile, devcontainer, and CI read these files instead of hardcoding versions
- `cargo dfv doctor` reads version requirements from pin files and fails loudly when a pin file is missing; it no longer uses hardcoded version constants

### Added

- Detect bounded English street lines after explicit street/shipping/billing
  address labels across SDKs, retaining broader model address coverage.

- Detect explicitly account-labelled four-digit endings and bounded X/asterisk
  masks without inferring hidden digits or changing workspace literal identity.

- Labelled `ACCOUNT_NUMBER` detection for bounded contiguous numeric formats in
  Rust, Python, Node and WASM, preserving configured models’ broader account coverage.


- Workspace combined review merges scanner findings, committed-value recall and
  manual selections, preserving source metadata and original coordinates. Unresolved
  coverage/type conflicts block handoff with ranged review errors before a plan is
  created; legacy supplied-finding preparation receives the same protection.

- Core-owned workspace rules and exact remembered choices, including explicit
  protected-type false-positive corrections, with staged approval/save, recall
  enforcement and a warned, byte-preserving legacy-to-policy-v2 upgrade.

- Rust and WASM workspaces can recall committed values in new text, with source
  metadata and original byte/codepoint/UTF-16 ranges. Queries return all matches
  or an explicit limit failure and never change saved mappings or bypass approval.

- Workspace findings and preview transformations carry scanner/recall/user source
  and review metadata in Rust and WASM. Existing callers default to scanner and
  review required; these display flags never bypass approval or persistence.

- Transformations stop with `review_conflict` when overlap selection would expose
  part of another eligible finding. Resolve the conflict before retrying;
  providers are not called and no partial transformed result is returned.

- Encrypted workspace backup and restore in the synthetic browser workflow, using
  the vault password or an offline recovery code. Imports require local approval,
  reject occupied destinations, and preserve aliases under fresh workspace keys
  and a new Rust/WASM recovery commit head.
- `restoreReport` in Rust and WASM restores model output all-or-nothing and lists
  every unknown, damaged or unbracketed marker with byte and UTF-16 ranges, so a
  host can show what blocked restoration. Restoration also rejects a committed
  marker whose brackets were dropped (`PERSON_7KQ4ZM`) instead of leaving the code
  in the restored text.
- Protected follow-up text in Rust and WASM. Committed workspace pseudonyms stay
  unchanged; unknown or uncommitted markers and overlapping findings block the
  operation. The synthetic browser workflow requires local preview and approval.
- Atomic workspace batches in Rust and WASM. Inputs share pseudonyms and one saved
  snapshot; a rejected input blocks the whole batch. The synthetic browser harness
  supports explicit input removal followed by a fresh preview and approval.
- Workspace values of one type that differ only in letter case or spacing share
  one marker, so `JOHN SMITH` and `John  Smith` are one person. Restoration
  returns the first spelling seen. Whitespace-only findings are rejected.
  **Migration note:** development snapshots with case-variant duplicate entries
  will fail to decode; discard them and start fresh.
- Persistent workspace pseudonyms in Rust and WASM, with exact local restoration.
  Markers are short typed codes such as `[[PERSON_7KQ4ZM]]`, unique within the
  workspace. A synthetic browser harness verifies approval, encrypted mapping
  storage, and reuse after browser restart. The workspace API and snapshot format
  are provisional.
- `.devcontainer/devcontainer.json` for VS Code, Cursor, and GitHub Codespaces dev environments
- Dev environment setup documentation in CONTRIBUTING.md covering devcontainer and local install paths, verification steps, and troubleshooting
- `scripts/pin.sh` helper to read pinned tool versions from repository files
- Optional browser Small model sessions return canonical findings for the scan/transform flow, with Core-owned entity routing and score evidence.
- Experimental browser entity extraction using pinned GLiNER2.5 Small ONNX assets, configurable labels, and explicit Unicode ranges (#116)
- Agent-friendly verification CLI (`cargo dfv`) with `doctor`, `build`, `check`, `parity`, `eval`, `bench`, and `smoke` commands for cross-SDK testing (#108, #109)
- Per-entity precision/recall/F1 evaluation with tiered accuracy gating: first-party engines fail on F1 drops >1pt, community engines warn only (#109)
- Provisional baselines for DataFog and GLiNER2 models; regressions against provisional baselines warn but do not block PRs (#109, #112)
- `ROADMAP.md` documenting current and planned work, engine maintenance policy, and process for proposing new engines (#110)
- Cursor Cloud Agent environment with Dockerfile, install script, and verification skill for `cargo dfv` workflows (#111)
- Documentation for GLiNER2 model integration in `docs/gliner2-model.md` (#112)

- Native model sessions accept an explicit DataFog or GLiNER2 engine selector, with shared validation across Rust, Python and Node and compatibility for existing configurations.
- Model sessions expose a Core-owned description of their configured backend, model identity, label mapping and raw-score scale across Rust, Python, Node and browser SDKs.

### Fixed

- Native SSN findings retain their type when a semantic PERSON finding covers
  exactly the same span, after entity selection and allowlists are applied.

- Live SDK parity now fails on missing bindings, failed scans, malformed responses, invalid offsets, or missing fixtures; reports identify the failed SDK and validate JavaScript UTF-16 ranges.

- WASM workspace activation drops retained plans whose parent head is stale,
  releasing their previews and capacity. No-op and failed activations preserve
  valid current-head plans; explicitly discard unused live plans as before.

- Workspace preparation rejects damaged, unknown and unbracketed committed source
  markers before approval, with content-free byte, codepoint and UTF-16 ranges.
  The browser harness highlights blocked input and supports editing and retry.

- Development containers build with the pinned tool versions and mount the repository at the configured workspace path.
- GLiNER2 entity-count gating now floors predictions at 1, preventing valid spans from being skipped when the count classifier selects 0 (#112)
