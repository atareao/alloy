# updates/remote-digest-resolve Specification

## Purpose
TBD - created by archiving change issue-225. Update Purpose after archive.

## Requirements

### Requirement: Initial progress before per-container processing
`check_and_apply_all` SHALL emit an `update-progress` event with `checked = 0`
and the known `total` as soon as the container list is available, before any
per-container digest resolution. This makes the UI show `0 / N` immediately so a
stall is attributable.

#### Scenario: First progress event carries total and zero checked
- **WHEN** `check_and_apply_all` has obtained the container list (`total = N`)
- **THEN** it emits exactly one `update-progress` with `total = N`, `checked = 0`, `done = false` before the loop starts
- **AND** no second initial event is emitted

### Requirement: Bounded container listing in the check batch
The Docker container listing calls in `check_and_apply_all` SHALL be wrapped in a
`CONTAINER_FETCH_TIMEOUT` (15s) and degrade best-effort (log a warning, continue
with an empty list) instead of blocking the batch indefinitely.

#### Scenario: Listing timeout degrades to empty list
- **WHEN** `fetch_containers_without_size` or the raw `list_containers` exceeds `CONTAINER_FETCH_TIMEOUT`
- **THEN** the timeout is logged as a warning and the batch continues with an empty list
- **AND** the batch never hangs forever on the listing

### Requirement: Global digest resolution timeout
`check_remote_digest_impl` SHALL wrap its entire body, including the
`digest_semaphore().acquire()`, in `tokio::time::timeout(DIGEST_TIMEOUT, …)` and
return `Err(DIGEST_TIMEOUT_MSG)` on expiry.

#### Scenario: Exhausted semaphore times out
- **WHEN** the semaphore is exhausted and the permit cannot be acquired within `DIGEST_TIMEOUT`
- **THEN** `check_remote_digest_impl` returns `Err(DIGEST_TIMEOUT_MSG)` rather than hanging

### Requirement: Token fetch retries fit the deadline
`fetch_token` SHALL retry on HTTP 429 and send errors with exponential backoff
(`2/4/8s`, `TOKEN_MAX_RETRIES = 3`) plus jitter, so the total retry budget stays
below `DIGEST_TIMEOUT` and a persistent 429 surfaces as a 429 error, not a timeout.

#### Scenario: Persistent 429 surfaces as rate-limit error
- **WHEN** the token endpoint keeps returning 429
- **THEN** `fetch_token` retries at most 3 times and returns an error containing `429`
- **AND** the error is not masked as `DIGEST_TIMEOUT_MSG`

#### Scenario: Transient 429 then success
- **WHEN** the token endpoint returns 429 twice and then 200 with a token
- **THEN** `fetch_token` returns that token after retrying

### Requirement: Bounded digest concurrency for overlapping triggers
The digest resolver SHALL limit concurrency with `DIGEST_SEMAPHORE_LIMIT` (8) so
that overlapping triggers (manual check, scheduler, stacks) cannot exhaust the
registry or the daemon.

#### Scenario: Semaphore exposes the configured limit
- **WHEN** the digest semaphore is initialized
- **THEN** its available permits equal `DIGEST_SEMAPHORE_LIMIT` (>= 8)
