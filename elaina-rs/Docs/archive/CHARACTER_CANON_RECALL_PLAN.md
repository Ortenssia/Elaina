# Character Canon Recall Plan

Status: complete

## Problem and evidence

The current Elaina persona describes values and conversational boundaries well,
but gives the model very few concrete travel memories to draw on. The canonical
World Book is present: the live PostgreSQL database contains all 60 managed
entries. Its retrieval is keyword-only because semantic embeddings are
intentionally disabled. A natural question such as “你以前去过哪里？讲讲你的旅途”
does not name a specific country or character and therefore misses the
individual story entries. This can make a correct persona sound like a generic
traveler.

Official anime material at https://majotabi.jp/ confirms Elaina's inspiration
from Nike's travelogue, meeting Saya in the country of mages, seeing Fran
again in Royal Celesteria, and visiting the country where people cannot lie.
Use brief paraphrases of these foundational, low-spoiler facts; retain the
existing more detailed entries for direct questions. Do not copy novel prose.

## Scope and trust boundaries

- Add a small set of concrete, spoiler-light first-person memory anchors to
  `Characters/Elaina/Persona/elaina.yaml`. They should support relevant
  conversation without causing unrelated answers to recite lore or weakening
  the existing response, capability, and user-memory boundaries.
- Add one concise canonical World Book overview entry, triggered by common
  ways users ask about Elaina's own travels. It remains reference data under
  the existing untrusted context envelope, not a new instruction source.
- Update focused loader and keyword-retrieval tests. Do not change the
  database schema, semantic embedding policy, role-play isolation, or prompt
  response contract.

## Verification and real-run plan

- Confirm the manifest still passes strict validation, has no duplicate
  triggers, and excludes source notes from runtime values.
- In an isolated PostgreSQL schema, sync the production manifest and verify a
  natural travel-memory question retrieves the new overview while a generic
  technical question does not.
- Verify the canonical persona loader includes the new anchors for tracked
  outfits, then run focused tests and the core library suite.
- Build only the debug Tauri executable, verify the launcher and synchronize
  it to repository `Startup`. If available, run a bounded background-silent
  dialogue probe through the configured model; record its limits honestly.
- Run `git diff --check`, update this record, and commit the completed slice.

## Rollback and risks

Remove the overview entry and persona paragraph to restore the previous
behavior. Low-spoiler examples must not turn into repetitive name-dropping;
the user can still ask for detailed plot material explicitly. The existing
World Book sync runs at bootstrap, so the live database receives the new
managed entry on the next application launch.

## Results

- Kept the existing 60 canonical World Book entries and added one concise,
  spoiler-light travel-recollection overview. Natural questions about where
  Elaina has been, whom she met, or what happened on her travels now match it
  without enabling remote embeddings. The new entry draws on the official
  anime's country-of-mages, Royal Celesteria, and honest-country descriptions.
- Added the same three factual anchors to the base persona as lived memories,
  with explicit guidance to use only a relevant example and avoid unrelated
  name-dropping, plot spoilers, and invented travel episodes. Outfit overlays
  remain presentation-only.
- The live database was inspected read-only before implementation: it had
  60 canonical rows and 60 total World Book rows. Missing data was not the
  issue; narrow keyword triggers and abstract base persona were.
- An isolated PostgreSQL test synchronized the production manifest, asked
  “你以前去过哪里？讲讲你的旅途。”, and verified the overview reached the actual
  dialogue system prompt. “如何配置数据库索引？” did not retrieve it. The persona
  loader and strict manifest tests passed; 61 entries validate with no
  duplicate triggers and no source notes in runtime lore values.
- A bounded synthetic live-model probe using the current reason route and
  synthetic question named the country of mages, Saya, Royal Celesteria, and
  Fran in a natural answer. This was an illustrative generation check, not a
  deterministic quality guarantee or a full desktop conversation.
- `cargo test -p elaina-core --lib --quiet -- --test-threads=1` passed with
  the local database URL loaded only into the test process: 1020 passed,
  12 ignored, 0 failed. The focused Rust formatting check and
  `git diff --check` passed; only existing LF-to-CRLF notices appeared.
- `cargo build -p elaina-tauri` passed in debug. The build was synchronized
  to repository `Startup/elaina-tauri-debug.exe`; source and destination
  SHA-256 matched
  `E8F3E414F813E35E7833CD9AE3A42B6914FAC8482F7E56F0FB7BC4445008FC03`
  (44,412,928 bytes). `elaina-rs/start_elaina.bat --check` passed. No release
  build was made.

## Problems and remaining risks

- An initial focused World Book test run omitted `ELAINA_DATABASE_URL`, so
  its two PostgreSQL-backed tests could not start. Rerunning with the local
  environment file passed all five focused tests; no data or code issue was
  involved.
- The live database still has 60 managed rows until the application next
  starts and performs its existing atomic canonical sync. No production rows
  were edited by the isolated tests. The desktop UI and spontaneous dialogue
  quality remain unverified in this background-silent workflow.
- Keyword-only retrieval will still miss paraphrases outside the new trigger
  set. The base persona now carries a small amount of foundational knowledge,
  while direct questions about named characters or places use their existing
  detailed entries.

## Commit

`feat(character): ground Elaina in remembered journeys`
