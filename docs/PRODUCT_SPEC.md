# Password Manager --- Product Requirements & Claude Build Specification

**Document type:** Product requirements, architecture, security
specification and implementation brief\
**Status:** Requirements baseline approved for implementation\
**Product scope:** Personal and family password manager (family features
are post-1.0)\
**Primary implementation stack:** Tauri 2, React, TypeScript and shared
Rust core\
**Initial deployment:** Cross-platform desktop + browser extensions +
self-hosted server\
**Security target:** Maximum practical assurance; independent security
review required before production\
**Licensing model:** Fully open source, community-driven and
non-commercial

------------------------------------------------------------------------

## 1. Instructions to Claude

You are the lead software architect and implementation engineer for this
project. Build a production-oriented, security-first password manager
from this specification.

### 1.1 How to work

1.  **Inspect the existing repository before changing anything.**
    Identify existing code, conventions, tooling, tests, licences and
    architecture. Preserve useful work.
2.  Create or update `README.md`, `ARCHITECTURE.md`, `SECURITY.md`,
    `THREAT_MODEL.md`, `CONTRIBUTING.md`, `LICENSE` files and an
    implementation roadmap as appropriate.
3.  Convert this specification into tracked milestones and small,
    reviewable implementation tasks.
4.  Implement incrementally. Do not generate a huge untested codebase in
    one pass.
5.  Establish the Rust core and cryptographic/data boundaries before
    building broad UI functionality.
6.  Keep security-critical logic in Rust. React is a presentation layer
    and must not independently implement cryptographic protocols or gain
    unrestricted access to keys.
7.  Do not invent cryptographic algorithms, key formats or protocol
    semantics. Use maintained, reviewed libraries and documented
    standards.
8.  Add tests with each feature. Include unit, integration,
    property-based, fuzz, migration, concurrency, failure-recovery and
    security tests where appropriate.
9.  Do not claim a feature is implemented, secure, audited, tested or
    production-ready unless evidence exists in the repository and test
    output.
10. Do not silently omit a requirement. If a requirement is ambiguous,
    technically incompatible, unsafe or too large for the current
    milestone, document the issue and propose a safe resolution.
11. Prefer secure defaults, explicit user consent, least privilege, data
    minimisation and reversible operations.
12. Keep a `DECISIONS.md` or architecture decision record (ADR)
    directory for material technical decisions. Record deviations from
    this specification with rationale and consequences.
13. Maintain a requirements traceability checklist mapping each
    requirement to code, tests and documentation.
14. Do not put real secrets, credentials, private keys, recovery codes
    or production data in source control, fixtures, screenshots, logs or
    example configuration.
15. Do not add telemetry, network calls, cloud dependencies or
    third-party integrations beyond the explicitly approved design.

### 1.2 Definition of done

A feature is not done merely because its UI exists. It must have: -
Defined data model and threat considerations. - Authorisation and
validation at the trusted boundary. - Correct encryption/key handling
where relevant. - Error and interruption handling. - Unit and
integration tests. - Relevant performance and resource tests. -
Accessibility and keyboard support for UI features. - Documentation and
migration implications. - No secret leakage through logs, telemetry,
crash reports, URLs, process arguments or environment variables.

### 1.3 Build order

Implement in this general order, adapting only with documented reasons:

1.  Repository audit, requirements traceability, threat model and ADRs.
2.  Rust workspace, core interfaces, data model and crypto design
    review.
3.  Local encrypted vault and SQLite storage.
4.  Key hierarchy, master-password unlock, recovery and lock lifecycle.
5.  Backup and restore.
6.  Sync protocol, operation log, snapshots and conflict resolution.
7.  Rust server/API and PostgreSQL persistence.
8.  Tauri desktop application and IPC.
9.  Browser extension and Native Messaging integration.
10. Security Centre, import/export and developer-secret features.
11. CLI and plugin ecosystem only when core stability permits; advanced
    CLI/plugin capabilities may be post-1.0.
12. Hardening, independent review, penetration testing, packaging and
    release qualification.

**Do not start by building a polished dashboard over a fake or plaintext
backend.**

------------------------------------------------------------------------

## 2. Product vision and scope

Create one coherent personal digital vault, not a collection of
disconnected applications. The product combines:

-   A conventional password manager.
-   A security and credential-health centre.
-   Secure storage for personal identities, financial details,
    documents, notes and recovery material.
-   Developer-focused secrets management.
-   Local-first operation with optional self-hosted encrypted
    synchronisation.

The vault, security engine, key hierarchy, data model and UX should be
shared across the product.

### 2.1 Users and exclusions

**In scope** - Individual/personal use. - Cross-platform desktop
users. - Browser users. - Self-hosters. - Developers managing their own
credentials and secrets. - Family use in a later release.

**Explicitly out of scope** - Teams and organisations. - Enterprise
administration, enterprise SSO and organisational policy management. -
Team-based shared vaults or commercial enterprise plans.

Family vaults are planned for a later release, not version 1.0.
Architecture should not make family membership, key distribution or
shared-vault permissions impossible to add later, but do not build the
family product in the 1.0 critical path.

### 2.2 Product principles

-   Local-first and fully usable offline.
-   Server is untrusted for vault confidentiality.
-   No vendor-controlled recovery backdoor.
-   No plaintext vault secrets on the server.
-   No silent data loss or overwrite.
-   User-controlled hosting and backup.
-   Secure by default without making ordinary use needlessly difficult.
-   No paid core features, subscriptions, advertisements or data sales.
-   No external telemetry by default.
-   Transparent security status and actionable remediation.
-   Accessibility target: WCAG 2.2 AA minimum.

------------------------------------------------------------------------

## 3. Release scope

### 3.1 Version 1.0 --- broad but controlled

Version 1.0 is intended to be a substantial, stable release. Include:

-   Encrypted local vault and offline access.
-   Windows, macOS and Linux desktop applications.
-   Browser extensions for Chrome/Chromium, Firefox and Edge.
-   Suggest-first autofill.
-   Self-hosted encrypted synchronisation.
-   Conflict detection and resolution.
-   Backup, restore and recovery.
-   Password generation.
-   Import/export.
-   Security Centre, password health and breach monitoring.
-   Core developer-secret management.
-   Device registration, trust, status and revocation.
-   Local-only and self-hosted account modes.
-   Secure onboarding and recovery setup.

Do not expand 1.0 into a family, team, mobile or plugin-platform
release.

### 3.2 Later releases

-   Android and iOS applications; architecture should anticipate them
    from day one.
-   Family vaults and organiser/adult/child membership.
-   Full passkey-provider functionality.
-   Expanded CLI automation and SSH-agent integration.
-   Plugin ecosystem and plugin SDK.
-   Certificate lifecycle automation and secret rotation.
-   CI/CD integrations.
-   Optional peer-to-peer sync/relay if justified.

### 3.3 Developer-secret features approved for 1.0

1.  API keys and access tokens.
2.  Environment variables and encrypted `.env` management.
3.  Database credentials and connection strings.
4.  AWS, Azure and GCP credentials.
5.  SSH key storage and secure export.
6.  Secure notes for technical documentation.

Defer SSH-agent integration, certificate lifecycle management, automated
secret rotation and CI/CD integrations.

------------------------------------------------------------------------

## 4. Platforms and technology architecture

### 4.1 Target platforms

-   Desktop: Windows, macOS and Linux from initial development.
-   Browser extensions: Chrome/Chromium, Firefox and Edge.
-   Self-hosted server/web administration.
-   CLI: architecture-compatible, expanded delivery after core
    stability.
-   Mobile: later release, but shared core and protocols must not block
    it.

### 4.2 Approved technology direction

  -----------------------------------------------------------------------
  Layer                               Direction
  ----------------------------------- -----------------------------------
  Desktop shell                       Tauri 2

  Frontend                            React + TypeScript

  Security and domain core            Shared Rust core

  Local database                      SQLite

  Server database                     PostgreSQL

  Server                              Rust, Axum, Tokio, Tower and SQLx

  API                                 Versioned REST + WebSockets

  Browser extensions                  TypeScript + WebExtensions APIs

  Extension-to-desktop bridge         Native Messaging

  React-to-Rust desktop bridge        Tauri IPC

  CLI-to-core                         Authenticated local API or
                                      OS-specific IPC

  Deployment                          Docker Compose default

  Styling                             Tailwind or equivalent coherent
                                      design system

  Icons                               Lucide

  Animation                           CSS for basic transitions; Framer
                                      Motion for complex React animation
  -----------------------------------------------------------------------

These are approved architectural directions, not permission to select
unsafe or unmaintained dependencies. Evaluate current library maturity,
platform support, licence compatibility and security posture before
adoption.

### 4.3 Shared Rust core

The Rust core owns security-critical domain operations and should expose
explicit, narrow interfaces. Modular subsystems:

1.  Crypto Engine.
2.  Vault Engine.
3.  Storage Engine.
4.  Sync Engine.
5.  Security Engine.
6.  Attachment Engine.
7.  Device Engine.
8.  Integration Engine.

Each module must be independently testable, with explicit inputs,
outputs, errors and permission checks. Avoid unrestricted cross-module
access and circular dependencies.

### 4.4 Trust boundaries and process isolation

-   **Rust core:** trusted security-critical component.
-   **Desktop UI:** untrusted presentation layer.
-   **Browser extension:** restricted credential-access boundary.
-   **Self-hosted server:** untrusted for confidentiality.
-   **Operating system:** partially trusted for hardware-backed key
    protection.
-   **Plugins:** untrusted and isolated by default.

Use least-privilege multi-process design: - Rust core owns cryptography
and vault operations. - Tauri UI communicates through narrowly scoped,
validated IPC. - Frontend cannot directly access privileged
key-management functions. - Browser extension receives only the
permissions it needs. - Plugins execute in isolated processes. - Server
administration is separated from vault storage. - Sensitive operations
require explicit authorisation and, where appropriate, reauthentication.

### 4.5 Local component communication

Approved model:

-   React ↔ Rust: Tauri IPC.
-   Browser extension ↔ desktop: Native Messaging.
-   CLI ↔ Rust core: authenticated local API or Unix domain
    sockets/named pipes.
-   Strict message schemas, validation and permission scopes.
-   Per-device authentication tokens.
-   No unauthenticated localhost endpoints.
-   Short-lived credentials with revocation.
-   Never pass secrets in process arguments or environment variables.

Do not expose a broad localhost HTTP API merely for convenience. If a
local API is used, authenticate every request, bind narrowly, validate
origin and caller identity where possible, defend against DNS
rebinding/CSRF-style abuse, and document the threat model.

------------------------------------------------------------------------

## 5. Local-first and account modes

Support two account modes:

### 5.1 Local-only account

-   No mandatory email or server registration.
-   Local encrypted vault and local recovery.
-   Secure local device pairing.
-   Offline use without a network dependency.
-   Optional migration to a self-hosted server.
-   Do not require cloud services for core functions.

### 5.2 Self-hosted account

-   Local encrypted vault on every device.
-   Self-hosted server provides encrypted synchronisation and backup
    coordination.
-   Server stores ciphertext, encrypted attachments, account/device
    metadata, sync journals/version references and operational metadata
    only.
-   Server never receives vault plaintext or vault decryption keys.
-   Server administrator cannot reset the master password and silently
    decrypt the vault.
-   Server outage must not prevent local vault access.

### 5.3 Account identity

-   Username, email or both may be used as account identity.
-   Email verification is required when email-based recovery or
    notifications are enabled.
-   Local-only accounts do not require email.
-   Unique immutable account IDs independent of display names.
-   Email changes require verification.
-   Authentication identity is separate from vault encryption keys.

------------------------------------------------------------------------

## 6. Authentication, master password and vault unlock

### 6.1 Authentication methods

Support all five: 1. Master password. 2. FIDO2/WebAuthn security keys.
3. Platform biometrics (Windows Hello, Touch ID and supported Linux
mechanisms). 4. Device-specific trusted keys. 5. Passkeys for account
authentication, distinct from passkeys stored inside the vault.

Authentication factors and vault encryption are separate concepts. A
server login success must not automatically imply that the server can
decrypt the vault.

### 6.2 MFA policy

-   Local-only accounts: optional MFA.
-   Self-hosted accounts: strongly recommended.
-   Future family organisers: mandatory.
-   Future adult family members: configurable requirements.
-   Generate MFA recovery codes during setup.
-   Step-up authentication for export, security changes, device
    revocation and future family ownership transfer.

### 6.3 Master-password policy

-   Minimum 12 characters; recommend 16 or more.
-   Support Unicode and long passphrases.
-   No arbitrary composition rules.
-   Reject common or known-compromised passwords.
-   No forced periodic changes without evidence of compromise.
-   Permit password managers and paste.
-   Generous configurable maximum.
-   Argon2id with calibrated, upgradeable parameters.
-   Changing master password re-wraps vault encryption keys; it must not
    needlessly re-encrypt every item.

### 6.4 Brute-force and suspicious-login controls

-   Progressive delays and temporary lockouts.
-   Local and server-side rate limiting.
-   Device/IP risk monitoring, with privacy minimisation.
-   Suspicious-login notifications.
-   No permanent account lockout solely due to failed attempts.
-   Recovery must remain possible through approved cryptographic
    mechanisms.
-   Avoid denial-of-service against legitimate owners.

### 6.5 Device trust states

-   **Trusted:** approved device, allowed local unlock policy.
-   **Pending:** new device awaiting approval or recovery authorisation.
-   **Revoked:** authentication and sync credentials invalidated.
-   **Expired/stale:** device requires reauthentication before syncing.

Maintain device list/history, remote revocation,
revoke-all-other-sessions, device policies, registration alerts and
audit history.

### 6.6 Vault lock policy

Adaptive inactivity timeout: - Configurable from 30 seconds to 60
minutes. - "Never" option is allowed, including production, but disables
inactivity locking only. - Mandatory lock on OS sleep, OS screen lock,
application shutdown, manual lock and security-triggered events. -
Optional lock on minimise. - Manual keyboard shortcut. - Separate
desktop, browser-extension and CLI policies. - Biometric/OS-assisted
routine unlock. - Reauthentication for high-risk actions. - Sync must
never delay locking.

### 6.7 PIN and biometric unlock

-   Device-bound PIN and biometrics may unlock locally protected vault
    keys.
-   They do not replace the master password or weaken the underlying
    encryption.
-   Use hardware-backed rate limiting and secure storage where
    available.
-   Apply progressive delays and offline guessing protections.
-   Clearly communicate platform-specific limitations.

------------------------------------------------------------------------

## 7. Cryptographic architecture

### 7.1 Approved cryptographic baseline

-   Default vault AEAD: **XChaCha20-Poly1305**.
-   AES-256-GCM may be used as a carefully validated alternative where
    compatibility or hardware acceleration justifies it.
-   Key derivation: Argon2id.
-   Key exchange: X25519.
-   Digital signatures: Ed25519.
-   Hashes: SHA-256/SHA-512 where appropriate.
-   Randomness: operating-system cryptographically secure RNG.
-   Transport: TLS 1.3.
-   No custom cryptographic algorithms.

Do not assume an algorithm name alone makes an implementation secure.
Define nonce handling, associated data, key sizes, domain separation,
key versioning, failure handling and protocol semantics. Use maintained,
reviewed libraries and obtain independent cryptographic review before
production.

### 7.2 Layered encryption and key hierarchy

-   Independently encrypted vault-item payloads.
-   Encrypted local database and associated storage.
-   Hierarchical key management.
-   Hardware-backed device-key protection where available.
-   Domain-separated keys for different data categories and purposes.
-   Short-lived plaintext exposure.
-   Best-effort secure memory handling.
-   Separate authentication credentials from vault decryption keys.
-   The server must not hold decryption keys that allow it to read vault
    contents.

Define and document a formal key hierarchy before implementation.
Include vault keys, item/data keys, device wrapping keys, recovery
wrapping keys, backup keys and version metadata. Never reuse a key
across unrelated purposes.

### 7.3 Key rotation

Support: - Device-key rotation after revocation or suspected
compromise. - Independent vault-key rotation. - Master-password changes
through key re-wrapping. - Independent server authentication/signing key
rotation. - Crypto-version migration. - Historical backup
compatibility. - Key-version metadata and audit events. - Retention of
keys needed to decrypt retained backups.

### 7.4 Sensitive memory and plaintext handling

-   Minimise time secrets exist in plaintext.
-   Avoid unnecessary copies and string conversions.
-   Redact debug output and errors.
-   Never log secrets.
-   Do not claim guaranteed memory zeroisation where the
    language/runtime/OS cannot guarantee it.
-   Avoid secrets in crash dumps, telemetry, process arguments,
    environment variables, notifications, search previews and
    application previews.
-   Securely handle temporary files and clipboard contents on a
    best-effort basis.

------------------------------------------------------------------------

## 8. Local and server storage

### 8.1 SQLite local store

Use SQLite, subject to security and performance validation: - Encrypted
at rest. - Evaluate database-level encryption alongside per-item payload
encryption. - Transactions and crash recovery. - WAL compatibility
testing. - Indexed metadata without plaintext secret leakage. -
Parameterised queries. - Safe migrations and rollback. - Encrypted
backups and integrity checks. - No plaintext secrets in indexes,
journals, temporary files or diagnostic output. - Pagination and
virtualised UI for large vaults. - Test corruption, disk-full, abrupt
shutdown and concurrent access.

### 8.2 PostgreSQL server store

Server stores only: - Ciphertext vault data. - Encrypted attachments. -
Account/device metadata. - Sync journals and version references. -
Backup metadata. - Operational records that do not contain secrets.

Never store plaintext vault passwords, tokens, private keys or
decryption keys.

### 8.3 Data model principles

-   Globally unique immutable item IDs.
-   Typed item schemas with versioning.
-   Encrypted item payloads.
-   Non-secret metadata separated from encrypted payloads only when
    required for indexing/sync.
-   Schema migrations must preserve older backups and historical
    versions.
-   Avoid leaking sensitive data through titles, tags, URLs or other
    metadata; classify metadata and encrypt it where appropriate.
-   Support folders, collections, tags, favourites, custom views and
    multiple vaults.
-   Moving folders must not require re-encrypting the underlying item
    payload.

------------------------------------------------------------------------

## 9. Synchronisation architecture

### 9.1 Hybrid operation-log and snapshot model

Approved design: 1. Devices submit encrypted, versioned changes. 2.
Per-device sequence numbers prevent duplicate and out-of-order
processing. 3. Incremental sync transfers only changes since the last
successful sync. 4. Periodic encrypted snapshots reduce replay overhead.
5. Tombstones track deletions until relevant devices acknowledge them.
6. Retries are idempotent. 7. State can be rebuilt from a verified
snapshot plus subsequent changes. 8. Compaction removes obsolete logs
only when safe for offline devices and retained backups.

### 9.2 Consistency and acknowledgement

-   Local changes are recorded immediately, including offline.
-   Changes enter a durable local sync queue.
-   Server acknowledges only after durable persistence.
-   Other devices are notified and retrieve missing changes.
-   Each device tracks its own last acknowledged sequence.
-   A device is fully synchronised only when outgoing changes are
    acknowledged and incoming changes are applied.
-   Interrupted transfers resume safely.
-   Long-offline devices recover using snapshots and remaining logs.
-   The server must never acknowledge data it has not durably stored.

### 9.3 Offline device retention

-   Never discard local changes solely because a device is offline.
-   Default stale-device threshold: 180 days without sync, after which
    reauthentication is required before syncing.
-   Warn the owner before expiry.
-   Reconcile sequence numbers on reconnect.
-   Use compatible snapshots if required logs have been compacted.
-   Explicitly revoked devices cannot reconnect or submit changes.
-   Expiry does not delete the local vault.

### 9.4 Sync scheduling and performance

Adaptive hybrid scheduling: - Small changes trigger sync after a 1--2
second debounce. - Batch rapid consecutive changes. - Transfer
attachments and snapshots in background. - Prioritise security-critical
changes, device revocations and deletions. - Exponential backoff with
jitter. - Manual force-sync. - Adapt concurrency and bandwidth to
device/network conditions. - Respect battery and resource constraints,
including future mobile clients.

### 9.5 Conflict resolution

-   Detect conflicts using version IDs and revision metadata.
-   Never silently overwrite.
-   Automatically merge non-overlapping field changes when safe.
-   Require user resolution when the same field changed on multiple
    devices.
-   Show both versions and allow selection or merge.
-   Preserve both original versions until resolution.
-   Deletion conflicts require explicit resolution.
-   Never silently resurrect or permanently delete an item.

### 9.6 REST and WebSockets

-   REST for authentication, vault operations, devices, backups,
    configuration and sync.
-   WebSockets for sync notifications, device status, security alerts
    and live activity updates.
-   Polling fallback.
-   Versioned APIs, strict auth/authz, schema validation, rate limiting
    and replay protection.
-   WebSockets carry notifications and metadata, not plaintext vault
    secrets.

### 9.7 Selective synchronisation

Support three levels: 1. Entire vault. 2. Vault/category/folder level.
3. Individual item level.

Safeguards: - Explicit confirmation before excluding sensitive
categories. - Clear indicators for items unavailable on a device. -
Excluding an item locally must not delete server-side data. - Encrypted
local cache management. - Remember per-device policies across
restarts. - Permission changes trigger reauthorisation and
reconciliation.

------------------------------------------------------------------------

## 10. Backup and disaster recovery

### 10.1 Three-layer backup strategy

1.  **Local automatic backups:** encrypted snapshots, configurable
    schedule and retention, atomic creation.
2.  **Self-hosted server backups:** encrypted vault ciphertext,
    attachments, metadata and sync state; local disk or S3-compatible
    storage.
3.  **Portable encrypted backups:** user-triggered exports,
    independently restorable without the original server, protected by a
    separate backup password or recovery key.

Additional rules: - Pre-upgrade backups before major
upgrades/migrations. - Integrity checks. - Restore previews and
validation. - Never automatically overwrite a healthy vault. -
Configurable retention and storage limits. - Warn if backups are stale
or unavailable.

### 10.2 Approved schedule

  Backup type           Default
  --------------------- -------------------------------------
  Local incremental     Every 15 minutes when changes exist
  Local full snapshot   Daily
  Server backup         Daily
  Pre-upgrade backup    Before every upgrade or migration
  Portable backup       User-triggered

Adaptive behaviour: - Skip redundant backups if no data changed. -
Prioritise after significant changes where appropriate. - Pause/throttle
during intensive activity. - Resume interrupted backups safely. - Warn
when storage is insufficient or backups become stale.

### 10.3 Backup encryption

-   Independent backup encryption key, separate from the master
    password.
-   Protect backup key with a separate backup password or recovery key.
-   Argon2id for password-protected backup keys.
-   XChaCha20-Poly1305 encryption.
-   Key rotation and backup re-encryption support.
-   Recovery independent of original server.
-   No developer or server-admin ability to silently decrypt backups.

### 10.4 Backup destinations

Support: 1. User-selected local directory. 2. External drive. 3.
Self-hosted server. 4. S3-compatible storage, including MinIO and AWS
S3. 5. NAS and mounted network shares. 6. WebDAV. 7. Multiple
independent destinations.

Safeguards: - Client-side encryption before upload. -
Destination-specific least-privilege credentials. - Configurable
bandwidth and storage limits. - Destination health checks. - No
plaintext temporary backup files. - Warn if copies depend on the same
physical storage.

### 10.5 Backup retention defaults

  Category              Default retention
  --------------------- -------------------------------
  Incremental backups   7 days
  Daily snapshots       30 days
  Weekly snapshots      12 weeks
  Monthly snapshots     12 months
  Pre-upgrade backups   5 most recent
  Manual backups        Indefinite until user deletes

Retention is configurable per destination. Automatic cleanup must: -
Verify newer backups before removing older ones. - Never delete the last
known-good backup. - Respect pinned backups. - Warn before storage
limits are reached. - Retain keys required by historical backups.

### 10.6 Compression and deduplication

-   Zstandard compression before encryption.
-   Configurable compression levels.
-   Skip compression for already-compressed formats.
-   Chunk-based deduplication for large attachments and snapshots.
-   Incremental backups reference unchanged encrypted chunks.
-   Deduplication restricted to the same authorised vault.
-   Do not expose cross-user data equality through shared deduplication.
-   Avoid publicly observable plaintext content hashes.
-   Verify chunk integrity during restoration.
-   Streaming compression/encryption, bounded memory and safe
    parallelism.

### 10.7 Restore process

Staged restore: 1. Validate integrity, format, compatibility and
storage. 2. Preview backup date, content summary, attachment count and
conflicts without revealing secrets. 3. Restore to a temporary isolated
vault. 4. Verify decrypted data integrity, item counts, attachments and
database consistency. 5. Require explicit user approval before replacing
or merging active vault. 6. Preserve previous vault state until
restoration succeeds. 7. Support older backup crypto versions through
controlled migration. 8. Provide recovery steps independent of original
application/server.

### 10.8 Recovery mechanisms

Support all four: 1. Emergency recovery key. 2. Trusted-device recovery.
3. Independent encrypted-backup recovery. 4. Exportable offline recovery
kit.

No administrator, developer or support backdoor. If all valid recovery
mechanisms are lost, recovery is impossible.

### 10.9 Emergency recovery key design

-   256-bit cryptographically random value generated locally.
-   Grouped human-readable representation.
-   QR code for secure offline transfer.
-   Downloadable recovery file.
-   Optional printable recovery sheet.
-   Checksum to detect transcription errors.
-   Warn against screenshots, cloud notes and unencrypted storage.
-   Require recovery-material verification during onboarding.
-   Never automatically copy the key to clipboard.
-   Use a separate cryptographic wrapping mechanism for vault-key
    recovery.
-   Rotate without unnecessarily re-encrypting every item.
-   Invalidate previous key after successful rotation.
-   Never transmit or store plaintext recovery key on the server.

### 10.10 Recovery abuse protection

-   Strong reauthentication and an additional approved factor where
    available.
-   New-device approval before trust.
-   Notifications through configured channels.
-   Offer session invalidation.
-   Audit timestamps, device IDs and outcomes, never recovery secrets.
-   Configurable delay for suspicious recovery.
-   Existing trusted device may cancel a recovery attempt.
-   Rate limiting with no permanent lockout caused solely by attacker
    attempts.
-   Recommend key rotation after suspected exposure.

**Emergency-key-only recovery cooldown: 10 minutes.** - Recovery from
trusted device: immediate after strong reauthentication. - New device
with trusted-device approval: immediate after approval. - Emergency key
only: 10-minute cooldown. - Multiple failures: progressive delays. -
Confirmed compromised account: suspend recovery pending owner
verification. - Local-only recovery: no server dependency.

### 10.11 Post-recovery procedure

After successful recovery: - Require a new master password. - Re-wrap
existing vault keys. - Rotate emergency recovery key. - Revoke
compromised/lost device where applicable. - Invalidate sessions if
compromise is suspected. - Require fresh authentication on other
devices. - Notify owner and record recovery event. - Preserve vault data
and version history.

------------------------------------------------------------------------

## 11. Account deletion and mode migration

### 11.1 Account deletion

Two-stage process: 1. Strong reauthentication, consequences explanation
and export/backup opportunity. 2. Seven-day cancellation period. 3.
Permanent deletion after the period unless cancelled.

Permanent deletion: - Delete account identity and authentication
records. - Revoke devices and sessions. - Delete server-side encrypted
vault data and attachments. - Delete associated sync records and account
metadata. - Destroy account-specific key material where applicable. -
Handle backups under their independent retention policy.

Clearly explain that immutable backups, external storage and offline
devices may retain copies until separately deleted or expired.

### 11.2 Deletion options

1.  **Delete account and vault:** remove account, vault data, devices,
    sync records and associated server data.
2.  **Delete self-hosted account only:** remove server account and
    synchronisation data while preserving local encrypted vaults.

Both use the same seven-day cancellation period.

### 11.3 Local-only ↔ self-hosted migration

Support both directions.

**Local-only → self-hosted** - Create self-hosted account. - Encrypt and
upload existing vault. - Verify server-side integrity and sync. -
Preserve original local vault until verification succeeds.

**Self-hosted → local-only** - Download and verify complete encrypted
vault. - Include attachments, version history, settings and recovery
material. - Disable server sync. - Optionally request server account
deletion. - Preserve local vault independently.

Safeguards: - No plaintext transfer. - Interruption-safe migration. -
Explicit confirmation before removing old configuration. - Detect
concurrent changes and resolve conflicts.

------------------------------------------------------------------------

## 12. Device management

### 12.1 Multi-device capabilities

Support: - Unlimited registered devices by default. - Optional
user-configurable device limit. - Self-hosted admin-configurable
maximum. - Device-specific encryption keys. - Independent registration
and revocation. - Selective synchronisation. - Per-device sync status
and last successful sync. - Remote device lock where supported. - Remote
session and credential revocation. - Device-specific offline access
policies. - Unusual registration/sync activity detection. - No
assumption every device receives every vault item.

### 12.2 Device protection

-   Encrypted local cache.
-   Device-bound keys protected by OS secure storage where available.
-   Configurable offline access per device.
-   Immediate server credential invalidation on revocation.
-   Device integrity checks and warnings for weakened configurations.
-   Sensitive items may require online reauthentication or stronger
    local protection.
-   Clear temporary plaintext and sensitive working data on exit, as far
    as the OS permits.

### 12.3 Remote revocation

When revoked: 1. Immediately invalidate server authentication and sync
credentials. 2. Reject subsequent sync requests. 3. Notify account
owner. 4. Preserve last successfully synchronised server-side changes.
5. Identify unsubmitted local changes as potentially unrecoverable. 6.
Offer local-vault actions: lock, retain encrypted data or
cryptographically erase local keys. 7. Require fresh registration and
approval before reconnecting. 8. Record revocation without secrets.

**Local key erasure is an explicit user choice, not automatic.** Warn
about unsynchronised changes before erasure.

Remote revocation cannot guarantee deletion of plaintext already copied
or extracted from a compromised device.

### 12.4 Device registration and approval

For each new device: 1. Generate unique device identity and
cryptographic key pair locally. 2. Authenticate using an approved
method. 3. Register as Pending. 4. Approve through existing trusted
device or emergency recovery process. 5. Verify device identity and
requested permissions. 6. Issue device-specific scoped auth/sync
credentials. 7. Notify owner. 8. Record registration and approval in
audit log.

Local-only accounts use secure local pairing without a server.

### 12.5 Device limits

-   Unlimited by default.
-   User-configurable optional limit.
-   Self-hosted administrator may configure maximum.
-   Pending devices count towards limit.
-   Revoked devices do not count.
-   Limit reached requires explicit removal/revocation.
-   Never silently evict a trusted device.
-   Retain revoked-device audit history according to retention settings.

### 12.6 Device naming and identification

-   Generate descriptive default name from device type and hostname.
-   Allow user renaming and custom labels, e.g. "Personal Laptop".
-   Display platform, OS version, application version and device type.
-   Show first registration, last activity and last successful sync.
-   Show trusted, pending, revoked and expired status.
-   Approximate IP-derived location only when enabled.
-   Never provide precise location tracking.

------------------------------------------------------------------------

## 13. Vault item types and organisation

### 13.1 Supported item types

All 25 types are required in the extensible typed-item model:

1.  Website/application passwords.
2.  Usernames/email accounts.
3.  Personal identities.
4.  Credit/debit cards.
5.  Addresses/personal information.
6.  Passkeys/FIDO credentials.
7.  TOTP authenticator codes.
8.  2FA recovery codes.
9.  Hardware security key records.
10. SSH keys/private keys.
11. SSL/TLS certificates.
12. API keys/access tokens.
13. Environment variables/`.env` files.
14. Database credentials/connection strings.
15. Cloud provider credentials (AWS/Azure/GCP).
16. Application secrets/service accounts.
17. Secure notes.
18. Encrypted file attachments/documents.
19. Wi-Fi credentials.
20. Software licences/product keys.
21. Bank account details.
22. Medical/emergency information and sensitive records.
23. Custom item types/user-defined fields.
24. Folders/collections/tags.
25. Password/item version history.

Use flexible typed schemas, encrypted payloads and schema versioning.
Storing passkeys is distinct from implementing a complete WebAuthn
credential provider; the latter is post-1.0.

### 13.2 Organisation model

-   Hierarchical folders.
-   Collections spanning folders.
-   Tags.
-   Favourites.
-   Saved custom views.
-   Multiple vaults.
-   Family vaults later.
-   Item-level sharing permissions later.
-   Moving folders must not require re-encrypting payloads.

### 13.3 Duplicate detection

-   Immutable globally unique IDs.
-   Detect duplicates using non-secret metadata: type, normalised URL,
    username and title.
-   Never compare plaintext passwords on server.
-   Warn during manual creation/import.
-   Offer merge, keep both or replace.
-   Preserve history on merge.
-   Never silently overwrite.
-   Explicit sync duplicate resolution.

### 13.4 Version history

-   Automatic version on every modification.
-   Manual named snapshots.
-   Default retention: 50 versions per item.
-   Configurable: 10, 25, 50, 100 or unlimited.
-   Restore without destroying newer versions.
-   Field-level comparison.
-   Change attribution and time.
-   Independently encrypted historical versions.
-   Attachment and secure-note history.
-   No secret values in ordinary activity summaries.

### 13.5 Deletion and Trash

-   Soft-delete to Trash.
-   Default Trash retention: 30 days, configurable.
-   Permanent deletion requires confirmation and reauthentication.
-   Bulk delete requires additional confirmation.
-   Tombstones for sync.
-   Permanent deletion propagates.
-   Backups have independent retention; warn that old backups may
    contain deleted data.

------------------------------------------------------------------------

## 14. Search and command palette

-   Global search and command palette.
-   Provisional shortcuts: Ctrl+K for global search; Ctrl+Shift+P for
    command palette; configurable.
-   Fuzzy matching, typo tolerance and partial matching.
-   Search names, usernames, URLs, tags, notes and permitted custom
    fields.
-   Local search while unlocked.
-   Recent searches with configurable retention and clear action.
-   Do not persist sensitive query terms by default.
-   Filters by type, folder, collection, tags and favourites.
-   Keyboard navigation and instant results.
-   Encrypted/keyed index.
-   Search respects permissions and locked-vault restrictions.
-   Passwords, private keys and tokens excluded from global search by
    default.
-   Never send search queries externally.

------------------------------------------------------------------------

## 15. Attachments and encrypted files

-   Client-side encryption before local storage or upload.
-   Chunked authenticated encryption.
-   Incremental/resumable transfers.
-   Encrypted local storage.
-   Integrity verification.
-   Default maximum 100 MB per file, configurable by user and server
    administrator.
-   Privacy-preserving deduplication only within the same authorised
    vault.
-   Secure temporary-file cleanup.
-   Backup/restore support.
-   No server-side content inspection.

------------------------------------------------------------------------

## 16. Password generation and security intelligence

### 16.1 Generation features

Support: - Secure random passwords. - Memorable passphrases. - Custom
length, character sets and policies. - Pronounceable passwords. -
Generation history. - Site-specific generation policies/presets.

### 16.2 Security intelligence

Support all: - Weak/reused password detection. - Password age
monitoring. - Duplicate credential detection. - Vault security score. -
Actionable recommendations. - Have I Been Pwned integration. -
Known-breach monitoring. - Domain/email exposure monitoring. - Offline
audits. - Compromised credential notifications. -
Phishing/suspicious-domain warnings. - URL/domain reputation. -
Automatic clipboard clearing. - Automatic vault locking. -
Session/device activity monitoring. - Security audit/export reports.

### 16.3 Privacy and interpretation

-   Never send passwords or plaintext vault data to HIBP or other
    services.
-   Use HIBP k-anonymity where applicable.
-   Support API and offline checks where technically possible.
-   Distinguish compromised, weak, reused and old credentials.
-   Distinguish domain/email exposure from password compromise.
-   Notifications configurable by severity.
-   Show source and timestamp for intelligence results.
-   Distinguish confirmed compromise from suspected risk.
-   Never imply a score proves a vault is secure.

------------------------------------------------------------------------

## 17. Clipboard, reveal and screen privacy

### 17.1 Clipboard

-   Auto-clear default: 10 seconds.
-   Configurable interval.
-   Option to disable auto-clear with warning.
-   Clear immediately on manual vault lock where possible.
-   Per-item clipboard policies.
-   Never copy without explicit user action.
-   No clipboard logging.
-   Warn if other applications prevent reliable clearing.
-   Explain that clipboard clearing cannot guarantee another application
    did not capture the content.

### 17.2 Secret visibility

-   Passwords, keys and tokens concealed by default.
-   Explicit reveal action.
-   Configurable timed re-concealment.
-   Reauthentication for high-risk secrets.
-   Screen-capture/screen-sharing protection where supported.
-   No secrets in notifications, search previews or application
    previews.

------------------------------------------------------------------------

## 18. Browser integration

### 18.1 Required browser features

-   Inline autofill suggestions.
-   Click-to-fill.
-   Automatic autofill.
-   Credential capture for new registrations and password updates.
-   TOTP autofill.
-   Passkey creation/auth integration where supported.
-   Password generation in forms.
-   Context menu.
-   Multiple-account selector.
-   Reader mode toggle.

Priority: Chrome/Chromium, Firefox and Edge.

### 18.2 Autofill policy

-   Default is suggest-first; user clicks to fill.
-   Automatic autofill is opt-in per trusted site.
-   Strict origin matching by default.
-   HTTPS preference and warnings.
-   Validate frame origin before filling.
-   Never autofill unrelated iframes.
-   Detect lookalike domains.
-   Require confirmation for ambiguous matches.
-   Log autofill events without credential values.
-   Defend against malicious pages, phishing, deceptive forms, iframe
    credential theft and extension attacks.
-   Reader mode is separate and must not receive unnecessary decrypted
    vault access.
-   Adaptive extension UI: compact popup by default, expandable advanced
    view.

### 18.3 Extension architecture

-   TypeScript and WebExtensions APIs.
-   Shared Rust core through WASM where appropriate or Native Messaging
    where required.
-   No unrestricted access by webpage scripts.
-   Minimise permissions.
-   Strict message schemas and origin checks.
-   Never expose broad vault access to content scripts.

------------------------------------------------------------------------

## 19. Desktop UX and visual system

### 19.1 Design direction

Hybrid of: - Modern minimal. - Cybersecurity workstation. - Developer
tool. - Premium consumer application.

Aesthetic: balanced cyberpunk, professional rather than arcade: - Deep
charcoal, midnight blue and graphite. - Subtle transparency. - Electric
cyan primary accent. - Violet/magenta secondary. - Emerald/amber/red
status colours. - Fine borders and restrained glow/gradients. -
Geometric sans-serif with monospace technical data. - Mostly sharp
geometry with selective rounded controls.

Dark and light themes have equal priority. Light mode must be a coherent
design, not an afterthought.

### 19.2 Colour semantics

-   Blue/cyan: navigation, actions and information.
-   Emerald: secure, healthy and success.
-   Amber: warning and expiry.
-   Red: critical and compromised.
-   Violet: developer tools, API and integrations.
-   Grey: secondary, borders and disabled.

Maintain contrast in both themes. Never communicate status by colour
alone.

### 19.3 Iconography and motion

-   Lucide primary icon system.
-   Consistent stroke, size and alignment.
-   Category/security/device/integration/action icons.
-   Contextual colour.
-   Tooltips for icon-only controls.
-   Meaningful animation only.

Approved motion includes hover/focus/active states, navigation
highlight, button press, card lift, status transitions, dropdowns,
notifications, toggles, copy-to-check, page transitions,
sync/encryption/backup progress, skeletons and folder expand/collapse.

Respect reduced-motion preferences. Animation must never delay locking
or reveal secrets.

### 19.4 Workspace layout

-   Sidebar + top bar + main workspace.
-   Collapsible sidebar.
-   Top toolbar: global search, command palette, sync status,
    notifications, profile/device.
-   Tabbed workspace.
-   Optional resizable right information panel.
-   Compact/comfortable density.
-   Remember layout.
-   Advanced customisation later.

### 19.5 Navigation structure

Suggested structure: - **Overview:** Dashboard, Security Centre,
Activity & Devices. - **Your Vault:** Passwords, Passkeys & 2FA,
Identities, Cards & Banking, Secure Documents & Notes, Collections &
Folders. - **Developer Vault:** API Keys & Secrets, Environment
Variables, Database & Cloud Credentials, SSH Keys & Certificates. -
**Settings.**

Support favourites/pinning and configurable categories.

### 19.6 Dashboard

-   Dashboard is default after unlock; user may choose to open directly
    into Vault.
-   Remember preference.
-   No sensitive previews.
-   Components: security posture/score, alerts, quick actions, category
    counts, recent activity, sync/device status and developer shortcuts
    without secret values.
-   Rearrangeable and hideable.

### 19.7 Vault browser and item detail

-   List and grid views; list default.
-   Remember chosen view.
-   Sorting, filtering, multi-select and density.
-   Grid cards use category icons and safe metadata.
-   Virtualise large lists; do not decrypt/load all records
    unnecessarily.

Hybrid credential detail: - Side drawer: preview, reveal/copy/launch and
basic metadata. - Workspace tab: full editing, attachments, custom
fields, history and security. - Multiple tabs. - Preserve vault view. -
Unsaved-change indicators.

### 19.8 Item editor

-   Flexible typed fields.
-   Custom labels and types.
-   Reorderable sections.
-   Optional/required fields.
-   Reusable templates.
-   Encrypted draft autosave.
-   Duplicate item.
-   Version history.
-   Validation.
-   Background sync.

### 19.9 Password generator UI

-   Quick popup and dedicated workspace.
-   Access from toolbar, command palette and item editor.
-   Password, passphrase and pronounceable modes.
-   Presets, strength/entropy indication and copy-clear.
-   Dedicated controls for custom length, charset and policies.
-   Developer secrets/API token generation.
-   Generation history and site policies.

### 19.10 Security Centre

-   Overview score and risk distribution.
-   Actionable remediation.
-   Credential health.
-   Breach timeline/accounts.
-   Domain reputation/phishing.
-   Reports/history/comparison/export.
-   Severity filters and drill-down.
-   Remediation tracking.
-   Compare scans.
-   No plaintext export by default.
-   Distinguish confirmed compromise from suspected risk.
-   Display source and timestamp.
-   Dismiss/accept actions are auditable.

------------------------------------------------------------------------

## 20. Import and export

### 20.1 Import sources

Support: - Bitwarden. - 1Password. - KeePass/KeePassXC. - Dashlane. -
LastPass. - Chrome, Firefox and Edge exports. - CSV and JSON. - Native
encrypted format.

### 20.2 Import requirements

-   Field mapping and type detection.
-   Duplicate handling.
-   Preserve attachments/metadata where possible.
-   Preview before committing.
-   Validation and error report.
-   Never silently overwrite.
-   Report unsupported data; never silently discard.
-   Preserve source until import is verified.
-   Rollback failed import.
-   Secure temporary-file cleanup.
-   Explain that some source formats cannot preserve every attachment or
    history field.

### 20.3 Export formats

-   Encrypted native backup.
-   Encrypted portable archive.
-   CSV/JSON.
-   Selective or full export.
-   Integrity verification.

Warn clearly before plaintext export. Never expose secrets in logs. Make
cleanup of temporary export files best-effort and explain limitations.

------------------------------------------------------------------------

## 21. Audit logs and activity

Privacy-preserving events: - Login, unlock and lockout. - Device
registration. - Item create/update/delete/restore. -
Reveal/copy/export/sharing. - Backup/recovery/sync. - Security setting
and permission changes.

Record timestamps, device IDs and outcomes. Never log passwords, secret
values, keys or clipboard contents.

-   Encrypted logs.
-   Configurable retention.
-   Tamper-evident where practical.
-   Default retention: 90 days.
-   Options: 30 days, 90 days, 1 year or indefinite.
-   Local and server retention separate.
-   Automatic expiry.
-   Encrypted export.
-   No secret values in summaries.

------------------------------------------------------------------------

## 22. Notifications and integrations

### 22.1 Notification channels

-   In-app.
-   Native desktop.
-   Optional email.
-   Optional webhooks: Slack, Discord, n8n or custom endpoints.

External notifications disabled by default.

### 22.2 Severity defaults

-   Critical: confirmed compromise, suspicious access.
-   High: configuration changes, untrusted device.
-   Medium: weak/reused credentials, sync conflict.
-   Low: backup completion, update availability.

Support configurable severity/category, quiet hours,
deduplication/grouping, states/history/retention and retry.

Never include secrets in notifications. Webhooks require authentication
and encrypted transport.

### 22.3 Plugin ecosystem --- later release

Design for: - Built-in integrations. - REST API and webhooks. -
Third-party plugins with granular permissions and sandboxing. - SDK and
public APIs. - Isolated execution. - Scoped/revocable credentials. -
Signed packages. - Compatibility/version management and rollback. -
Audit/install/disable/update/uninstall.

No access by default. Require item-specific explicit authorisation.
Never expose master/root keys. Restrict network access by permission.
Use a separate plugin-host process.

------------------------------------------------------------------------

## 23. CLI and automation

CLI is an advanced developer-focused interface using the shared Rust
core. Expanded automation may ship after the core is stable.

Planned capabilities: - CRUD/search/generation/security. - Environment
variables, API secrets and certificates. - SSH-agent integration
(later). - Temporary secret exposure. - CI/CD integration (later). -
JSON output. - Scoped non-interactive authentication. - Backup/sync.

Security: - Never put secrets in command-line arguments or shell
history. - Use secure prompts, file descriptors/stdin or protected
mechanisms. - Scoped, revocable automation identities. - Separate human
and machine authentication. - Do not place long-lived master keys in
CI/CD variables. - Audit actions without secret values. - Temporary
exposure and cleanup. - Advanced automation modular and disableable.

------------------------------------------------------------------------

## 24. Self-hosted server and administration

### 24.1 Admin experience

Hybrid embedded basic admin + full web console.

Embedded basics: - Server connection/health. - Sync status. - Device
registration/revocation. - Backups. - Account basics. - Storage.

Full web console: - Accounts. - Devices/sessions. - Health/resources. -
Storage/backup policies. - Authentication. - Audit. -
API/integrations. - Plugins when available. - Configuration. -
Maintenance/updates.

### 24.2 Admin security boundary

-   Admin cannot read vault contents.
-   Admin cannot reset master password to decrypt vault.
-   Separate administrative permissions from vault decryption
    permissions.
-   Admin actions authenticated, authorised and audited.
-   Server stores ciphertext only.

### 24.3 Deployment

-   Guided installer.
-   Optional one-command Docker Compose deployment.
-   Initial configuration: deployment mode, hostname/network, TLS,
    database, admin, storage, backup, first device, connectivity and
    encryption verification.
-   Advanced configuration: external PostgreSQL, reverse proxy,
    ports/network, S3, resource limits and environment configuration.
-   Validate configuration.
-   Generate server secrets securely.
-   No default administrator credentials.
-   Roll back where possible.
-   Health diagnostics and migration checks.
-   No destructive update without verified backup.

Docker Compose is the default initial deployment. Bare-metal/custom
deployment and Kubernetes may be supported for advanced users later.

------------------------------------------------------------------------

## 25. Family architecture --- later release only

Do not implement family features in 1.0, but preserve architectural
extensibility.

### 25.1 Family model

-   One family organiser creates family vault.
-   Members retain separate private vaults.
-   Shared credentials live in a separate family vault.
-   Organiser manages invitations and membership.
-   Different permissions.
-   Organiser cannot automatically decrypt members' private vaults.

### 25.2 Roles

-   Organiser: membership, invitations, ownership and shared-vault
    settings.
-   Adult member: private vault and permitted shared access.
-   Child member: restricted access to approved shared resources.

Configurable permissions within roles; least-privilege defaults.

### 25.3 Family safeguards

-   Organiser approval.
-   Age-appropriate UI.
-   Restricted credential sharing.
-   Organiser-controlled permissions.
-   No access to adult private vaults.
-   Organiser visibility into shared-vault operations, not private
    contents.
-   Transition child to adult role when appropriate.

Default maximum family membership: 6 including organiser, configurable.

### 25.4 Family recovery and membership changes

-   Organiser can independently use their own emergency recovery key.
-   Member changes own master password after authenticating.
-   Account recovery uses member's own emergency recovery key.
-   Authorised member may update a shared credential.
-   Organiser cannot change another member's master password or silently
    decrypt their private vault.
-   Member removal immediately revokes future shared access and
    rotates/re-encrypts shared-vault access keys.
-   Preserve shared vault for remaining members.
-   Warn that previously viewed/copied secrets cannot be remotely
    erased.
-   Ownership transfer to another existing member requires explicit
    confirmation, strong reauthentication, secure key handling, atomic
    permission transfer and audit event.
-   Previous organiser retains only remaining permitted access.

------------------------------------------------------------------------

## 26. Privacy, telemetry and updates

### 26.1 Privacy and telemetry

Hybrid privacy model: - Strict privacy by default. - No external
telemetry by default. - Optional sanitised crash reports. - Optional
privacy-preserving analytics with explicit consent. - Self-hosted
operational telemetry. - Local performance diagnostics. - Configurable
log retention/redaction. - Never collect vault content, passwords, keys,
tokens or search queries. - Sanitise identifiers, paths, hostnames, URLs
and sensitive metadata. - No data sales or advertising.

### 26.2 Update policy

Hybrid update model: - Auto-check/download as configured. - User
controls installation. - Critical security updates are prominent. -
Stable, Beta and Nightly channels. - Verify signed releases. - Check
client/server compatibility. - Verify backup and migration readiness
before upgrade. - Never interrupt vault operations. - Rollback where
safe. - Server updates independent of desktop updates. - Never perform
destructive migration without a verified backup.

------------------------------------------------------------------------

## 27. Accessibility

Minimum WCAG 2.2 AA.

Include: - Configurable font, typography and scaling. - High contrast. -
Colour-blind-friendly semantics. - Reduced motion. - Visible keyboard
focus. - Full keyboard navigation. - Screen-reader support. - Density
settings. - Custom accents, themes and visual profiles. - Preserve
contrast and status semantics in all themes.

------------------------------------------------------------------------

## 28. Formal threat model

Threat model must cover all seven categories:

1.  Remote attackers: account takeover, server exploitation and network
    interception.
2.  Malicious websites: phishing, deceptive forms, iframe abuse and
    extension attacks.
3.  Compromised devices: malware, keyloggers, local privilege escalation
    and memory inspection.
4.  Malicious self-hosted server administrators.
5.  Supply-chain, build, update and plugin attacks.
6.  Physical theft and offline database extraction.
7.  Family-level access abuse and post-removal access (future family
    release).

Explicit limitation: malware controlling an unlocked device can capture
plaintext. Minimise exposure; never claim to eliminate this risk.

Document assets, trust boundaries, attacker capabilities, attack paths,
mitigations, residual risk and assumptions. Revisit after major
architecture changes.

------------------------------------------------------------------------

## 29. Security assurance, testing and release gates

Maximum security assurance is required.

### 29.1 Assurance activities

-   Threat modelling before implementation and after major changes.
-   Independent cryptographic protocol/key hierarchy review.
-   Fuzzing and property-based testing for parsers, importers and crypto
    boundaries.
-   Software Bill of Materials (SBOM).
-   Dependency pinning and vulnerability scanning.
-   Signed releases.
-   Reproducible build infrastructure where practical.
-   External penetration test before production.
-   Security advisories and vulnerability disclosure policy.
-   No unresolved critical security defects in production.

### 29.2 Test coverage

-   Rust core unit/property/fuzz tests.
-   Crypto known-answer, interoperability and protocol validation.
-   Database transactions, corruption and migration tests.
-   Sync concurrency, offline, conflict and retry tests.
-   Desktop UI automation, startup/shutdown and resource tests.
-   Extension autofill, origin and browser compatibility tests.
-   API authentication/authorisation integration tests.
-   CLI functionality and secret-exposure tests.
-   SAST, dependency scan, DAST and penetration testing.
-   Performance: memory, CPU, storage, latency and startup.

### 29.3 Non-negotiable quality gates

-   No plaintext secrets in logs, telemetry or crash reports.
-   No unauthorised decryption.
-   No silent credential loss.
-   Verified backup restoration.
-   Signed application/plugin packages.
-   No critical unresolved vulnerabilities.
-   Independent cryptographic protocol review before production.
-   No claim of absolute security.

------------------------------------------------------------------------

## 30. Performance and resource requirements

Performance is a core product requirement, not a late optimisation.

Optimise: - Application startup and shutdown. - Vault open/close and
unlock. - Database reads/writes and transactions. -
Encryption/decryption throughput. - Sync latency and throughput. -
Backup creation/restoration. - Attachment streaming. - Memory and
storage footprint. - CPU and battery use. - Large-vault search and
rendering.

Implementation guidance: - Avoid loading/decrypting the entire vault
when unnecessary. - Use pagination and virtualised lists. - Use indexed,
privacy-safe metadata. - Use streaming/chunked encryption and
transfer. - Bound concurrency and memory. - Batch writes and sync
operations. - Avoid unnecessary re-encryption. - Profile before
optimising. - Establish measurable performance budgets and regression
benchmarks during implementation; do not invent benchmark claims.

------------------------------------------------------------------------

## 31. Licensing and project sustainability

Fully open source with a community-driven, non-commercial model.

Approved licensing direction: - Server and admin console: **AGPLv3**. -
Desktop, shared Rust core, browser extensions, CLI and plugin SDK/public
APIs: **Apache-2.0**. - Documentation: **CC BY 4.0**.

Before finalising: - Perform dependency and licence compatibility
audit. - Review boundaries between Apache-2.0 clients and AGPL server. -
Include third-party notices and attribution. - Ensure generated assets
and fonts have compatible licences.

Sustainability: - Donations and community contributions. - GitHub
Sponsors/Open Collective. - Grants. - No paid core features,
subscriptions, advertisements or data sales. - Recognise funding risk
and establish a reliable security-maintenance process.

------------------------------------------------------------------------

## 32. Onboarding

Adaptive onboarding: - Guided flow for new users. - Streamlined flow for
experienced users. - Advanced configuration optional. -
Security-critical steps cannot be silently skipped. - Explain recovery
before users store credentials. - Require recovery material
verification. - Support local-only and self-hosted modes. - Allow users
to revisit guidance.

------------------------------------------------------------------------

## 33. Suggested repository structure

Claude should adapt this to the existing repository rather than blindly
replacing it.

``` text
/
├── apps/
│   ├── desktop/              # Tauri + React desktop application
│   ├── web-admin/            # Self-hosted administration UI
│   ├── browser-extension/    # WebExtensions
│   └── cli/                  # CLI (delivery may follow core)
├── crates/
│   ├── core/                 # Shared domain facade
│   ├── crypto/               # Key hierarchy and AEAD interfaces
│   ├── vault/                # Item and vault operations
│   ├── storage/              # SQLite and storage abstractions
│   ├── sync/                 # Operation log, snapshots, conflicts
│   ├── security/             # Health and security intelligence
│   ├── attachments/          # Chunked encrypted attachments
│   ├── devices/              # Device identity and trust
│   ├── integrations/         # Controlled integration interfaces
│   └── protocol/             # Shared validated protocol types
├── server/
│   ├── api/                  # Axum REST/WebSocket API
│   ├── persistence/          # PostgreSQL/SQLx
│   ├── auth/                 # Account authentication
│   └── admin/                # Server administration
├── shared/
│   ├── schemas/
│   ├── design-system/
│   └── generated-types/
├── docs/
│   ├── ARCHITECTURE.md
│   ├── THREAT_MODEL.md
│   ├── SECURITY.md
│   ├── CRYPTOGRAPHY.md
│   ├── SYNC_PROTOCOL.md
│   ├── BACKUP_RECOVERY.md
│   ├── ADR/
│   └── REQUIREMENTS_TRACEABILITY.md
├── deploy/
│   ├── docker-compose/
│   └── examples/
├── scripts/
└── tests/
    ├── integration/
    ├── interoperability/
    ├── fuzz/
    └── performance/
```

------------------------------------------------------------------------

## 34. Initial implementation milestones

### Milestone 0 --- Repository and design validation

-   Inspect repository and preserve existing assets.
-   Establish workspace/build tooling.
-   Requirements traceability.
-   Threat model and trust boundaries.
-   Crypto/key hierarchy design document.
-   Sync protocol and backup format design.
-   ADRs for major dependencies.

**Exit:** Architecture and security-critical designs reviewed before
implementation.

### Milestone 1 --- Rust core and local vault

-   Core module interfaces.
-   Versioned item model.
-   Crypto abstraction using approved primitives.
-   Key hierarchy and Argon2id integration.
-   SQLite storage and migrations.
-   Local-only vault create/unlock/lock.
-   Encrypted item CRUD.
-   Unit/property tests and initial fuzzing.

**Exit:** Local vault works offline; no plaintext persistence; tests
verify encryption boundaries.

### Milestone 2 --- Recovery and backup

-   Emergency recovery key and recovery kit.
-   Backup key hierarchy.
-   Local incremental and full backups.
-   Portable encrypted backup.
-   Restore staging, validation and rollback.
-   Retention and integrity checks.

**Exit:** Independently verified backup can restore a vault without
original server.

### Milestone 3 --- Sync engine

-   Durable local operation queue.
-   Sequence numbers and idempotency.
-   Encrypted operation log.
-   Snapshots and tombstones.
-   Conflict detection/resolution.
-   Offline and long-offline reconciliation.
-   Sync performance tests.

**Exit:** Concurrent offline edits do not silently overwrite or lose
data.

### Milestone 4 --- Self-hosted server

-   Axum API and PostgreSQL schema.
-   Authentication separated from vault decryption.
-   REST and WebSocket notifications.
-   Device registration/revocation.
-   Docker Compose deployment.
-   Admin console with no vault decryption capability.

**Exit:** Server stores ciphertext only and cannot decrypt test vaults.

### Milestone 5 --- Desktop application

-   Tauri IPC with strict schemas.
-   Onboarding and account modes.
-   Unlock/lock lifecycle.
-   Vault browser and item editor.
-   Search and generator.
-   Dashboard and settings.
-   Accessible dark/light UI.

**Exit:** Cross-platform desktop can safely operate local-only and
self-hosted.

### Milestone 6 --- Browser extensions

-   WebExtensions baseline.
-   Native Messaging bridge.
-   Origin/frame validation.
-   Suggest-first autofill.
-   Click-to-fill and opt-in site automation.
-   Credential capture, TOTP and generation.
-   Reader mode.
-   Browser compatibility/security tests.

**Exit:** No credential fill on unrelated origins/frames; extension
permissions minimised.

### Milestone 7 --- Security Centre and import/export

-   Credential health and breach checks.
-   Domain reputation warnings.
-   Security reporting.
-   Importers and encrypted/plaintext export warnings.
-   Developer-secret item types and secure export.

**Exit:** Results are accurate, sourced, privacy-preserving and
auditable.

### Milestone 8 --- Release hardening

-   External cryptographic review.
-   Penetration test.
-   SBOM and dependency audit.
-   Signed/reproducible release process where practical.
-   Backup/restore drills.
-   Upgrade and rollback tests.
-   Cross-platform packaging.
-   Security disclosure process.

**Exit:** No unresolved critical vulnerabilities; all production gates
satisfied.

------------------------------------------------------------------------

## 35. Open implementation decisions and required engineering review

The product requirements are approved, but engineering details still
require validation. Do not interpret the specification as having already
selected every low-level implementation detail.

Before implementing security-critical protocols, document and review: -
Exact key hierarchy and wrapping format. - AEAD nonce generation/storage
strategy. - Associated-data schema and canonical encoding. - Device key
enrolment and proof-of-possession. - Account authentication protocol and
session/token lifecycle. - Recovery-key cryptographic construction. -
Backup key derivation and portable format. - Sync operation format,
ordering, replay protection and compaction safety. - Snapshot format and
integrity/authenticity model. - Tombstone retention and offline-device
edge cases. - Local database encryption approach and WAL/journal
handling. - Browser Native Messaging authentication and origin trust. -
Memory-handling guarantees and platform-specific limitations. - Server
account deletion and backup expiry semantics. - Cryptographic version
migration and backward compatibility.

For every unresolved detail: 1. Explain the options. 2. Identify
security and performance trade-offs. 3. Recommend a design. 4. Record
the decision in an ADR. 5. Add tests and migration implications. 6.
Obtain review before locking a protocol or file format.

------------------------------------------------------------------------

## 36. Final instruction to Claude

Treat this document as the approved product baseline. Start with
repository inspection and Milestone 0. Then present:

1.  Existing repository assessment.
2.  Proposed implementation plan and dependency graph.
3.  Security-critical unknowns requiring ADRs.
4.  Initial file/folder changes.
5.  Tests and validation commands.

After that, implement one milestone at a time. Keep the project
buildable and tested after each meaningful change. Do not substitute
mock functionality for real security controls, do not leave cryptography
as TODOs in code presented as complete, and do not claim production
readiness before independent review.

**The priority order is correctness and confidentiality first,
recoverability and data integrity second, usability third, and
performance optimisation throughout.**
