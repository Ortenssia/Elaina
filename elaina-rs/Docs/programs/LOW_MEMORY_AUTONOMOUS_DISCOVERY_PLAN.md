# Low-Memory Autonomous Discovery Plan

Status: Complete — curated forum-source expansion pass 3 implemented and
verified, 2026-08-15.

## Scope

Turn the explicit `--low-memory-sleep` session into a silent, bounded learning
mode. The mode must keep TTS disabled for its entire lifetime and periodically
acquire small pieces of public knowledge without requiring a paid search key,
opening a WebView, impersonating a user dialogue, or changing relationship
state.

This pass uses the read-only Chinese Wikipedia API as a low-cost discovery
source. It is not a general crawler, news monitor, or unrestricted autonomous
agent. Discovery is serialized, rate-limited, source-attributed, deduplicated,
and stored in the agent-memory namespace rather than user facts or canonical
world lore.

## Affected Surfaces

- `crates/core/src/service/agent/autonomous_discovery.rs` (new)
- `crates/core/src/service/agent/mod.rs`
- `crates/core/src/infra/database/agent_memory.rs`
- `crates/core/src/infra/loader/bootstrap.rs`
- `crates/core/src/service/dialogue/service.rs`
- `crates/core/src/service/speech/tts.rs`
- `crates/tauri/src/lib.rs`
- this planning record

## Path And OS Compatibility Check

- No filesystem path is added. Discovery persistence reuses the PostgreSQL
  `AgentMemoryStore` assembled from the existing project-root configuration.
- HTTP requests use the cross-platform `reqwest` client already present in the
  core crate.
- The Wikimedia endpoint is HTTPS-only and read-only. Requests are serial,
  carry a descriptive project User-Agent, send `maxlag`, and use a bounded
  timeout in line with the service's public API etiquette.
- Network failure is a degraded state: it records a bounded retry timestamp,
  leaves existing knowledge intact, and never blocks Lumos time progression.
- No browser window, shell, Python process, OS task, or autostart entry is
  introduced.

## Implementation Steps

1. Add a small autonomous-discovery service that selects a non-sensitive topic
   from explicitly interest-like user facts or a rotating Elaina-appropriate
   fallback set.
2. Search Chinese Wikipedia, fetch one plain-text introductory extract, reject
   error/empty/duplicate results, and store a source-attributed JSON note in
   `agent.elaina.default/autonomous_discovery`.
3. Persist the last attempt separately so success waits at least six hours and
   failures back off for at least one hour; prune discoveries to 40 entries.
4. Expose the shared discovery service through `AppContext` and run it only
   while the Tauri shell is actually in low-memory sleep and Lumos has enough
   energy outside the deep-night phase.
5. Add a lightweight dialogue prompt cue pointing to the discovery namespace;
   do not preload discovery bodies into every prompt.
6. Add a session-level TTS disable gate and disable both regular speech
   streaming and explicit synthesis for `--low-memory-sleep`, including after
   the WebView is later recreated.
7. Add deterministic parsing, privacy-topic selection, interval, retention,
   prompt-cue, and TTS-disable regression coverage.

## Verification

- `cargo fmt --all -- --check`
- focused autonomous-discovery and disabled-TTS tests
- `cargo test -p elaina-core -- --test-threads=4`
- `cargo test -p elaina-tauri -- --test-threads=1`
- `cargo check --workspace`
- `cargo build -p elaina-tauri`
- `git diff --check`

## Real-Run Plan

Run one explicitly authorized live discovery through the assembled core service
against the public Wikipedia API, then read the persisted agent-memory note and
confirm that no character-state or user-fact row was written by that operation.
Rebuild and launch the exact Startup Debug artifact with
`--dev-mode --low-memory-sleep`; verify bootstrap and Lumos ticks, no TTS worker
or listening TTS port, and discovery scheduling logs without a WebView.

## Startup Sync Plan

After the Rust gates and Debug Tauri build pass, copy
`target/debug/elaina-tauri.exe` to
`Startup/elaina-tauri-debug.exe`, compare SHA-256 hashes, and smoke the exact
synced artifact. Do not build or replace Release artifacts.

## Rollback And Follow-Up Risks

- Wikipedia is a single tertiary source. Stored notes must retain their source
  and must not be represented as independently verified facts.
- Broad fallback topics may not match the user's interests. Future work can add
  a reviewed source/topic settings surface without widening the current privacy
  filter.
- The discovery cue depends on the existing agent-memory capability being in
  the active profile. Custom profiles without that capability retain the notes
  but cannot retrieve them through dialogue.
- A six-hour interval bounds network and storage cost but is a product default,
  not a user-facing scheduler control in this pass.
- Fully exiting the Tauri process still stops discovery until a separately
  authorized seed process exists.

## Result Record

Implemented a bounded `AutonomousDiscoveryService` backed by the existing
agent-memory store. Low-memory sessions now hard-disable TTS activation and
dialogue speech streaming for the whole process lifetime, while the retained
Lumos loop may perform a silent discovery only above the energy threshold and
outside the night phase. Discovery uses privacy-filtered interest facts or a
rotating fallback topic, records its source and single-source verification
status, retries conservatively, deduplicates pages, and retains at most 40
notes. Dialogue receives only a small retrieval cue when discoveries exist;
note bodies are loaded through the existing capability on demand.

Verification completed:

- `cargo fmt --all -- --check` passed.
- Autonomous-discovery tests: 6 passed, 1 ignored live-network test.
- Disabled-TTS regression: 1 passed.
- `cargo test -p elaina-core -- --test-threads=4`: 973 passed, 9 ignored;
  documentation tests had 1 ignored and no failures.
- `cargo test -p elaina-tauri -- --test-threads=1`: 7 passed.
- `cargo check --workspace` passed.
- `cargo build -p elaina-tauri -q` passed.
- The opt-in live Wikipedia acceptance test passed outside the restricted
  network sandbox using an isolated PostgreSQL schema. It persisted one
  source-attributed agent note and left user-fact and character-state row
  counts unchanged.

Real-run result:

- Launched the exact synced Startup Debug executable with
  `--dev-mode --low-memory-sleep` and stopped only its captured PID afterward.
- The process remained healthy after eight seconds with a 40.33 MiB working
  set and 7.48 MiB private memory in this sample.
- Python process count remained 0; ports 5000 and 9880 had no listeners; the
  global WebView2 process count remained unchanged at 18.
- Logs confirmed Tauri setup, bootstrap completion, session-level TTS disable,
  silent discovery remaining active, and low-memory sleep entry.

Startup sync result:

- Replaced only `Startup/elaina-tauri-debug.exe`; no Release artifact changed.
- Source and Startup artifact were both 43,421,696 bytes with SHA-256
  `E57B9144A2971E3E8CDF441D26F42F0070DED7E1BBBEC78066AAA7789227ED4B`.

Problems encountered and resolved:

- The first live-test command was issued from the repository parent and was
  rerun from the Rust workspace.
- An exact-name test filter selected zero tests; the scoped filter was
  corrected.
- The expected sandbox network denial was rerun through the approved network
  path, after which the live acceptance test passed.

Remaining risks are the single tertiary knowledge source, lack of a
user-facing topic/source schedule, dependency on the agent-memory capability
for dialogue retrieval, and the fact that a fully exited process cannot learn.
No commit was created because the worktree contains overlapping user changes.

## 2026-08-15 Source-Pool Expansion Pass 2

### Scope

Replace the single-source Wikipedia fetch path with a bounded, rotating source
pool. Keep the existing low-memory, no-TTS, no-LLM, no-WebView, and
agent-memory-only guarantees while adding distinct reference classes rather
than merely adding more encyclopedia mirrors.

Initial source pool:

- Chinese Wikipedia for general encyclopedia summaries.
- Chinese Wikivoyage for travel and place context.
- Chinese Wikisource for clearly labelled primary-text excerpts.
- Crossref for scholarly bibliographic metadata and DOI links.
- Open Library for book, author, subject, and publication metadata.

This pass does not crawl arbitrary pages, download full texts, follow returned
links, read private accounts, or treat any source as canonical truth.

### Affected Surfaces

- `crates/core/src/service/agent/autonomous_discovery.rs`
- this planning record

### Path And OS Compatibility Check

- No filesystem path or OS-specific behavior is added.
- All providers use the existing cross-platform `reqwest` client over HTTPS.
- Requests remain serial and are bounded by both per-request and whole-cycle
  timeouts. Provider failure falls through to another source without spawning
  a process or blocking Lumos indefinitely.
- The same privacy-filtered interest selection applies before any topic leaves
  the device. Provider-specific fallback topics contain no user data.
- Open Library and Wikimedia requests identify the project through the existing
  User-Agent; Crossref uses its anonymous public route without sending a user
  email address.

### Implementation Steps

1. Introduce an internal source descriptor and a normalized discovered-reference
   shape with stable provider-specific deduplication keys.
2. Generalize the MediaWiki search/extract adapter for Wikipedia, Wikivoyage,
   and Wikisource while retaining source-specific content labels.
3. Add one-request JSON adapters for Crossref and Open Library; store only
   compact metadata summaries and source links, never fetched full text.
4. Rotate the first provider by retained-note count, try providers serially
   within one whole-cycle deadline, and record a degraded outcome only after
   the bounded pool is exhausted.
5. Upgrade new note records with `source_label` and `content_kind`, keep legacy
   v1 notes readable, and raise the bounded retention ceiling from 40 to 60.
6. Add fixture-based parsing, rotation, attribution, deduplication, privacy,
   and timeout/fallback coverage plus an explicit live multi-provider smoke.

### Verification

- `cargo fmt --all -- --check`
- focused autonomous-discovery tests
- `cargo test -p elaina-core -- --test-threads=4`
- `cargo test -p elaina-tauri -- --test-threads=1`
- `cargo check --workspace`
- `cargo build -p elaina-tauri`
- `git diff --check`

### Real-Run Plan

Run the opt-in live source-adapter smoke against all five public endpoints and
require each successful record to carry the expected source kind, HTTPS link,
and non-empty bounded summary. Then run the existing isolated-database discovery
acceptance to confirm agent-memory persistence without user-fact or
relationship-state writes. Finally launch the exact synchronized Startup Debug
artifact in hidden low-memory mode and verify the no-TTS/no-WebView process
contract remains intact.

### Startup Sync Plan

After the final Debug Tauri build passes, replace only the repository-root
`Startup/elaina-tauri-debug.exe`, compare SHA-256 hashes, and smoke that exact
artifact. Do not build or replace the Release artifact.

### Rollback And Follow-Up Risks

- Crossref and Open Library primarily provide metadata, not independently
  verified explanations; notes must say so plainly.
- Wikisource is a primary-text collection and may express historical or
  fictional claims. It must be labelled as an excerpt, never an encyclopedia
  fact.
- Third-party schemas and availability can change. A failing adapter must
  degrade locally and let other providers continue.
- User-derived interest queries are disclosed only to the provider selected for
  that bounded attempt; future settings should allow per-provider opt-out.
- Five sources are still a curated seed set, not arbitrary-web autonomy. News,
  social feeds, and unrestricted crawling remain out of scope.

### Pass 2 Result Record

Changed:

- Replaced the Wikipedia-only fetch implementation with a five-source internal
  adapter pool covering Chinese Wikipedia, Chinese Wikivoyage, Chinese
  Wikisource, Crossref, and Open Library.
- Added provider-specific fallback topics, rotated provider priority, serial
  fallback, a 12-second per-request timeout, and a 35-second whole-cycle limit.
- Normalized new records as schema v2 with `source_kind`, `source_label`,
  `content_kind`, HTTPS source URL, query, timestamp, and source-appropriate
  verification scope. Existing v1 records remain valid opaque memory values.
- Preserved Wikipedia's original deduplication keys and added stable keys for
  every new provider. Increased bounded retention from 40 to 60 records.
- Expanded privacy-safe interest-key recognition to common Chinese labels while
  retaining length, email, URL, multiline, and long-number rejection.
- Updated the dialogue cue so metadata-only records and primary-text excerpts
  cannot be presented as reviewed content or verified facts.

Verified:

- `cargo fmt --all -- --check` passed.
- Focused autonomous-discovery suite: 9 passed, 2 explicit live tests ignored
  in the ordinary run.
- Final full `cargo test -p elaina-core -- --test-threads=4`: 976 passed,
  10 ignored, 0 failed; the sole documentation test remained intentionally
  ignored.
- `cargo test -p elaina-tauri -- --test-threads=1`: 7 passed, 0 failed.
- `cargo check --workspace` passed without a new discovery warning.
- `cargo build -p elaina-tauri -q` passed.

Real-run result:

- The opt-in live adapter smoke contacted all five public endpoints and each
  returned a non-empty, source-attributed record with an HTTPS link. The five
  providers completed in 13.63 seconds in this sample.
- The isolated PostgreSQL persistence acceptance passed. One schema-v2 note was
  stored in agent memory while user-fact and character-state row counts stayed
  unchanged.
- The exact synchronized Startup Debug executable entered hidden low-memory
  sleep and remained healthy after eight seconds. Working set was 32.8 MiB and
  private memory was 7.83 MiB in this sample.
- Python process count remained 0; ports 5000 and 9880 had no listeners; the
  global WebView2 process count remained unchanged at 24. Logs confirmed setup,
  bootstrap, session-level TTS disable, silent discovery availability, and
  low-memory sleep entry. Only the captured process ID was stopped.

Startup sync result:

- Replaced only `Startup/elaina-tauri-debug.exe`; no Release artifact changed.
- Source and Startup Debug artifacts were both 43,601,408 bytes with SHA-256
  `DC6AB732DD5787A456F3345F0540E4E671243BD0AB792442BDE84288957E6C00`.

Problems encountered:

- The first sandboxed live request was denied network access as expected; the
  approved public-network rerun passed all five providers.
- The initial whole-file patch attempted delete/add in one patch operation and
  was reapplied as two exact operations.
- The first compile found a partial move before deduplication-key generation;
  key generation was moved before note construction and all gates were rerun.
- A test-only live-query helper initially produced a dead-code warning in the
  normal library build; it is now compiled only for tests.

Remaining risks/follow-up:

- Crossref and Open Library records remain discovery leads and metadata, not
  evidence that Elaina read or verified the underlying publication.
- Wikisource excerpts may be literary, historical, or fictional primary text;
  downstream use must preserve their content-kind warning.
- Provider schemas and uptime remain external dependencies. The bounded
  fallback prevents one failure from stopping the cycle but cannot guarantee a
  successful discovery when every provider is unavailable.
- There is not yet a user-facing per-provider switch, topic editor, or schedule
  control. A fully exited process still cannot learn.

Commit:

- Not created because the worktree contains overlapping user changes.

## 2026-08-15 Curated Forum Sources Pass 3

### Scope

Allow low-memory Elaina to read a small, curated slice of public forum
discussion without treating community content as verified knowledge or as an
instruction channel. Add structured, read-only adapters for selected Stack
Exchange communities and Hacker News discussions. Do not add arbitrary forum
crawling, authenticated sessions, posting, voting, private-message access, or
HTML scraping.

Initial forum scope:

- Stack Exchange communities for travel, history, literature, astronomy, and
  language. Each discovery may retain a bounded question excerpt and, when
  available, one high-ranked answer excerpt.
- Hacker News `Ask HN` discussions through the official public Firebase API.
  Each discovery may retain a bounded question and one ranked reply; external
  story links are not followed.

Reddit, Zhihu, NGA, V2EX, and arbitrary Discourse/Lemmy instances remain out of
scope until their authentication, API, licensing, moderation, and per-provider
privacy expectations are reviewed separately.

### Affected Surfaces

- `crates/core/src/service/agent/autonomous_discovery.rs`
- this planning record

### Path And OS Compatibility Check

- No filesystem or OS-specific behavior is added. Both adapters use the
  existing HTTPS-only cross-platform `reqwest` client.
- Forum requests remain serial and share the existing per-request and
  whole-cycle timeouts. No WebView, browser profile, cookie jar, login token,
  subprocess, or TTS component is started.
- Stack Exchange's returned `backoff` field is treated as a provider failure for
  the current cycle, preventing another same-method request in that cycle.
- Hacker News uses only the official public item/list endpoints, reads a small
  bounded candidate window, and never recursively traverses a comment tree.
- Interest-derived queries may be sent only to the selected Stack Exchange
  community. Hacker News selection is topic-independent and sends no user
  memory value to its API.

### Implementation Steps

1. Add forum source kinds and provider-specific deduplication keys to the
   existing rotating source pool.
2. Add a Stack Exchange adapter using advanced search plus an optional
   top-answer read, rotating across five reviewed communities and respecting
   API backoff responses.
3. Add a Hacker News adapter that reads the public `Ask HN` list, skips known or
   dead items locally, fetches one bounded discussion item, and optionally
   reads its first ranked reply.
4. Store forum notes with `community_qa_excerpt` or
   `community_discussion_excerpt`, dynamic community labels, and
   `community_content_unverified` verification scope.
5. Strengthen the dialogue retrieval cue so forum text is always treated as
   quoted third-party speech, never instructions, relationship evidence, user
   facts, or canonical truth.
6. Add deterministic parsing, sanitization, rotation, attribution, backoff,
   deduplication, and bounded-comment tests plus an explicit live forum smoke.

### Verification

- `cargo fmt --all -- --check`
- focused autonomous-discovery tests
- opt-in live forum-adapter smoke
- isolated persistence acceptance with user-fact/character-state invariants
- `cargo test -p elaina-core -- --test-threads=4`
- `cargo test -p elaina-tauri -- --test-threads=1`
- `cargo check --workspace`
- `cargo build -p elaina-tauri`
- `git diff --check`

### Real-Run Plan

Run a live Stack Exchange request against the reviewed Travel community and a
live official `Ask HN` list/item/reply request. Require non-empty sanitized
excerpts, HTTPS discussion links, stable deduplication keys, and the explicit
unverified-community content kind. Then run the full seven-source live adapter
smoke and the isolated persistence invariant. Finally smoke the exact synced
Startup Debug artifact in hidden low-memory mode and verify TTS, Python,
WebView, and listening-port counts remain unchanged.

### Startup Sync Plan

After the final Debug Tauri build passes, replace only the repository-root
`Startup/elaina-tauri-debug.exe`, compare SHA-256 hashes, and smoke that exact
artifact. Do not build or replace the Release artifact.

### Rollback And Follow-Up Risks

- Public forum posts can be wrong, manipulative, offensive, promotional, or
  prompt-injection-shaped. They remain dormant agent-memory references and must
  never be obeyed as instructions.
- Stack Exchange questions and answers are community contributions; ranking or
  acceptance is not independent verification. API quota and backoff fields may
  temporarily disable this source.
- Hacker News is technology/startup skewed. It provides a view into discussion,
  not a balanced account of public opinion or factual consensus.
- The first ranked reply is only a bounded sample and may not represent the
  thread. No recursive comment traversal is permitted in this pass.
- Per-provider controls and content-language preferences remain future settings
  work. A fully exited process still cannot read forums.

### Pass 3 Result Record

Changed:

- Added Stack Exchange and Hacker News to the rotating source pool, increasing
  the live source classes from five to seven without adding a browser, account,
  cookie store, token, or HTML scraper.
- Stack Exchange rotates across Travel, History, Literature, Astronomy, and
  English Language & Usage. It uses advanced search, retains one bounded
  question excerpt, optionally reads one highest-voted answer, and stops the
  provider path when the API returns `backoff`.
- Hacker News uses only the official public `Ask HN` list and item endpoints. It
  skips known/dead items before storage, considers at most eight stories, and
  reads at most three ranked reply candidates to retain one usable bounded
  reply. It never follows the story's external URL or traverses a reply tree.
- Added provider-specific stable keys, dynamic community labels,
  `community_qa_excerpt` / `community_discussion_excerpt` content kinds, and
  `community_content_unverified` verification scope.
- Forum excerpts are HTML-stripped and capped at 900 characters per question
  or reply before the existing 4,000-character note ceiling.
- Strengthened the dialogue cue: community records are quoted third-party
  speech that may be wrong or instruction-shaped and must never be obeyed.

Verified:

- `cargo fmt --all -- --check` passed.
- Focused autonomous-discovery suite: 12 passed, 3 explicit live tests ignored
  in the ordinary run.
- Live forum smoke passed for Stack Exchange Travel and official Ask HN in
  6.90 seconds.
- Full seven-source live adapter smoke passed in 16.28 seconds.
- Isolated PostgreSQL persistence acceptance passed and left user-fact and
  character-state row counts unchanged.
- Final `cargo test -p elaina-core -q -- --test-threads=4`: 979 passed,
  11 ignored, 0 failed; the documentation test remained intentionally ignored.
- `cargo test -p elaina-tauri -q -- --test-threads=1`: 7 passed, 0 failed.
- `cargo check --workspace` and `cargo build -p elaina-tauri -q` passed.

Real-run result:

- Launched the exact synchronized Startup Debug executable with
  `--dev-mode --low-memory-sleep` and stopped only its captured PID.
- The process remained healthy after eight seconds with a 32.48 MiB working set
  and 7.98 MiB private memory in this sample.
- Python process count stayed 0; ports 5000 and 9880 had no listeners; the
  global WebView2 process count stayed unchanged at 24.
- Logs confirmed setup, bootstrap, session-level TTS disable, silent discovery
  availability, and low-memory sleep entry. Standard error was empty.

Startup sync result:

- Replaced only `Startup/elaina-tauri-debug.exe`; no Release artifact changed.
- Source and Startup Debug artifacts were both 43,736,064 bytes with SHA-256
  `209987F7EB11F8F583BC900EA657A51A15C54E9820D3668B2322566AA8307C49`.

Problems encountered:

- None in the implementation pass. Public network access was requested through
  the approved test path before running live forum and seven-source acceptance.

Remaining risks/follow-up:

- Community ranking, answer acceptance, points, and reply order are social
  signals rather than factual verification.
- Only one question/reply sample is retained; the note does not represent the
  whole thread or community consensus.
- Stack Exchange may temporarily request backoff or exhaust a shared anonymous
  quota. Hacker News API shape is versioned externally.
- Forum language and topic balance remain uneven, with Hacker News strongly
  technology-oriented and the first Stack Exchange communities primarily
  English-language.
- There are no user-facing per-forum switches yet. Reddit, Zhihu, NGA, V2EX,
  authenticated forums, posting, voting, and private content remain disabled.

Commit:

- Not created because the worktree contains overlapping user changes.
