# Context Docs Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Link a `CONTEXT.md` to repos so reviews of those repos read it, report its impact, and offer checkbox-approved edits to it.

**Architecture:** A new Rust module `context_docs.rs` owns link lookup, doc loading, prompt block, output parsing, and edit application. `start_review` appends the prompt block when the PR's repo is linked. The frontend gets a "Context docs" settings section and one `ContextDocPanel` (shared by all presets) that calls Rust commands to parse the finished review and apply checked edits.

**Tech Stack:** Rust (Tauri 2, serde, `cargo test`), React + TypeScript (no frontend test runner exists; verify with `npx tsc --noEmit` and `npm run build:client`).

**Spec:** `docs/superpowers/specs/2026-11-06-context-docs-design.md`

## Global Constraints

- Work on branch `feat/context-docs` (repo is on `main`; do not commit to `main`).
- Reviews of repos with no link must produce a prompt byte-identical to today's.
- Nothing writes a context doc except `apply_context_edits`, only for checked edits, only when the link has `allow_updates`.
- Doc size cap: 200 KB (`MAX_CONTEXT_DOC_BYTES = 200 * 1024`). Larger docs are skipped with a warning.
- Two links listing the same repo: first link in config order wins, with a warning.
- Config JSON uses snake_case (`context_links`, `allow_updates`); Tauri command args from TS use camelCase.
- Use project terms from `CONTEXT.md` (Preset, Repo mode, Standalone mode). New terms added in Task 1.

## Review Focus

- Unlinked repo: prompt unchanged (Task 5).
- Doc missing, unreadable, or over the cap: review still runs, warning shown (Task 2).
- Edit `old` text found 0 times or more than once, or empty: edit skipped, file untouched for that edit (Task 4).
- Apply for a link with `allow_updates` off, or a name not in config: rejected, no write (Task 4).
- Model output with no edit blocks, a half-written block, or Windows line endings in the doc: no crash, no bad write (Tasks 3, 4).

---

### Task 1: Config model and vocabulary

**Files:**
- Modify: `src-tauri/src/commands/config.rs` (Config struct, Default impl, tests)
- Modify: `src/client/hooks/useTauriApi.ts` (`Config` interface)
- Modify: `CONTEXT.md` (repo root; add terms)

**Interfaces:**
- Produces (Rust, in `config.rs`): `pub struct ContextLink { pub name: String, pub path: String, pub repos: Vec<String>, #[serde(default)] pub allow_updates: bool }` (derive `Debug, Clone, Serialize, Deserialize, PartialEq`), and `Config.context_links: Vec<ContextLink>` with `#[serde(default)]`.
- Produces (TS): `export interface ContextLink { name: string; path: string; repos: string[]; allow_updates: boolean }` and `Config.context_links?: ContextLink[]`.

- [ ] **Step 1: Write failing tests** in `config.rs` tests module: `legacy_config_without_context_links_defaults_to_empty` (the existing legacy JSON parses; `config.context_links.is_empty()`), and `context_links_round_trip` (serialize a Config with one link, parse it back, assert equal fields).
- [ ] **Step 2: Run** `cd src-tauri && cargo test config::` — expect compile failure (no `context_links`).
- [ ] **Step 3: Implement** the struct and field; update `impl Default for Config` to `context_links: Vec::new()`.
- [ ] **Step 4: Run** `cargo test config::` — expect PASS.
- [ ] **Step 5: Add the TS types** to `useTauriApi.ts`. In `CONTEXT.md` add three terms in the project's existing format: **Context link** (settings entry tying one context doc to repos), **Context doc** (the linked `CONTEXT.md`), **Context edit** (one proposed exact-text change to a context doc, applied only when checked).
- [ ] **Step 6: Commit** `feat: add context link config`.

### Task 2: Link lookup, doc loading, prompt block

**Files:**
- Create: `src-tauri/src/commands/context_docs.rs`
- Modify: `src-tauri/src/commands/mod.rs` (add `pub mod context_docs;`)

**Interfaces:**
- Consumes: `ContextLink`, `Config` from Task 1.
- Produces, all in `context_docs.rs`:
  - `pub const MAX_CONTEXT_DOC_BYTES: usize = 200 * 1024;`
  - `pub struct ContextResolution { pub link: Option<ContextLink>, pub doc: Option<String>, pub warnings: Vec<String> }`
  - `pub fn resolve_context(links: &[ContextLink], owner: &str, repo: &str) -> ContextResolution` — matches `"{owner}/{repo}"` against `link.repos`; first match wins; a second matching link adds a warning; reads the file; a missing/unreadable/oversize file sets `doc = None` and adds a warning (link still returned).
  - `pub fn build_context_block(link: &ContextLink, doc: &str) -> String`

- [ ] **Step 1: Write failing tests** (use `std::env::temp_dir()` files): `no_link_for_repo_returns_empty_resolution` (link None, doc None, no warnings); `linked_repo_loads_doc`; `first_link_wins_and_warns_on_duplicate`; `missing_file_warns_and_returns_no_doc`; `oversize_doc_is_skipped_with_warning` (write `MAX_CONTEXT_DOC_BYTES + 1` bytes); `block_contains_doc_and_impact_heading`; `block_without_allow_updates_omits_updates_section` (asserts the text `### Context Updates` is absent); `block_with_allow_updates_describes_edit_format` (asserts `~~~context-edit`, `SECTION:`, `OLD:`, `NEW:` present).
- [ ] **Step 2: Run** `cargo test context_docs::` — expect FAIL.
- [ ] **Step 3: Implement** as specified. Block content decisions: a heading `## Context Doc: {link.name}`, the doc in a fenced region, then rules: treat the doc as the feature description before this PR; use its terms; end the review with `### Context Impact` (what documented behaviour the PR changes, which doc sections become wrong, or the single line "No documented behaviour changes."). When `allow_updates`, also end with `### Context Updates` containing zero or more blocks of exactly this form (OLD text must be copied verbatim from the doc and occur once; NEW text replaces it):

````
~~~context-edit
SECTION: <heading or label>
OLD:
<verbatim text>
NEW:
<replacement text>
~~~
````
- [ ] **Step 4: Run** `cargo test context_docs::` — expect PASS.
- [ ] **Step 5: Commit** `feat: resolve context docs and build prompt block`.

### Task 3: Parse review output into sections and edits

**Files:**
- Modify: `src-tauri/src/commands/context_docs.rs`

**Interfaces:**
- Produces:
  - `#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)] pub struct ContextEdit { pub section: String, pub old: String, pub new: String }`
  - `#[derive(Debug, Clone, Serialize, PartialEq, Default)] pub struct ContextSections { pub impact: Option<String>, pub edits: Vec<ContextEdit>, pub rest: String }`
  - `pub fn parse_context_sections(text: &str) -> ContextSections` — `impact` is the body under `### Context Impact`; `edits` come from every complete `~~~context-edit` block anywhere under `### Context Updates`; `rest` is the input with both sections removed. An unterminated block, or a block missing `OLD:`/`NEW:`, is dropped (not an error). A block with empty `old` is dropped.
  - `#[tauri::command] pub fn parse_context_sections_cmd(text: String) -> ContextSections` registered under the name `parse_context_sections`.

- [ ] **Step 1: Write failing tests**: `parses_impact_and_two_edits`; `text_without_sections_returns_rest_unchanged_and_no_edits`; `unterminated_block_is_dropped`; `block_missing_new_is_dropped`; `empty_old_is_dropped`; `rest_excludes_both_sections_but_keeps_other_sections` (e.g. `### Potential Issues` after `### Context Updates` stays in `rest`); `multiline_old_and_new_are_preserved_exactly`.
- [ ] **Step 2: Run** `cargo test context_docs::` — expect FAIL.
- [ ] **Step 3: Implement.** A section runs from its `### ` heading to the next `### ` heading or end of text. Parse blocks line by line (no regex needed).
- [ ] **Step 4: Run** — expect PASS.
- [ ] **Step 5: Commit** `feat: parse context impact and edits from review output`.

### Task 4: Apply checked edits

**Files:**
- Modify: `src-tauri/src/commands/context_docs.rs`

**Interfaces:**
- Consumes: `ContextEdit`, `ContextLink`, `load_config` (from `config.rs`).
- Produces:
  - `#[derive(Debug, Clone, Serialize, PartialEq)] #[serde(rename_all = "snake_case")] pub enum EditStatus { Applied, NotFound, Ambiguous, Empty }`
  - `#[derive(Debug, Clone, Serialize)] pub struct EditResult { pub section: String, pub status: EditStatus }`
  - `pub fn apply_edits_to_text(doc: &str, edits: &[ContextEdit]) -> (String, Vec<EditResult>)` — applies edits in order to the evolving text; an edit applies only if `old` is non-empty and occurs exactly once (exact byte match, no line-ending normalisation); results are in input order.
  - `pub fn apply_edits_to_link(links: &[ContextLink], link_name: &str, edits: &[ContextEdit]) -> Result<Vec<EditResult>, String>` — errors if the link name is unknown or `allow_updates` is false; reads the file, applies, writes via temp file in the same directory then rename; writes nothing if no edit applied.
  - `#[tauri::command] pub async fn apply_context_edits(link_name: String, edits: Vec<ContextEdit>) -> Result<Vec<EditResult>, String>` — loads config, calls `apply_edits_to_link`.

- [ ] **Step 1: Write failing tests**: `applies_single_unique_edit`; `zero_matches_is_not_found_and_text_unchanged`; `multiple_matches_is_ambiguous_and_text_unchanged`; `empty_old_is_rejected`; `partial_success_applies_only_valid_edits`; `crlf_doc_with_lf_old_text_is_not_found`; `unknown_link_name_errors`; `allow_updates_false_errors_and_file_untouched` (file bytes identical after call); `file_unchanged_when_no_edit_applied` (mtime or bytes); `successful_apply_writes_file`.
- [ ] **Step 2: Run** `cargo test context_docs::` — expect FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** — expect PASS.
- [ ] **Step 5: Commit** `feat: apply checked context edits`.

### Task 5: Wire into the review prompt and register commands

**Files:**
- Modify: `src-tauri/src/commands/review.rs` (`build_review_prompt`, `start_review`, tests)
- Modify: `src-tauri/src/commands/context_docs.rs` (add resolve command)
- Modify: `src-tauri/src/lib.rs` (register commands)

**Interfaces:**
- Consumes: `resolve_context`, `build_context_block`, `load_config`.
- Produces:
  - `build_review_prompt(pr, diff, preset, repo_mode, context_block: &str) -> String` — appends `context_block` after the existing-comments section and before `reviewer_discipline()`; with `""` the output equals today's output exactly.
  - `#[derive(Serialize)] #[serde(rename_all = "camelCase")] pub struct ContextLinkInfo { pub link_name: Option<String>, pub allow_updates: bool, pub warnings: Vec<String> }`
  - `#[tauri::command] pub async fn resolve_context_link(owner: String, repo: String) -> Result<ContextLinkInfo, String>`
  - Registered commands: `resolve_context_link`, `parse_context_sections`, `apply_context_edits`.

- [ ] **Step 1: Write failing tests** in `review.rs` tests: `prompt_with_empty_context_block_matches_previous_output` (build once with `""`, assert equal to the same call's prior expected string by constructing it with the old formula: template result + comments section + discipline); `prompt_includes_context_block_before_discipline` (assert `find(block) < find(discipline marker)`). In `context_docs.rs`: `link_info_reports_name_and_flag`.
- [ ] **Step 2: Run** `cargo test` — expect FAIL.
- [ ] **Step 3: Implement.** In `start_review`: `load_config()`, `resolve_context(&config.context_links, &pr.owner, &pr.repo)`; if both `link` and `doc` are present, build the block; otherwise `""`. Warnings are not fatal. Register the three commands in `lib.rs`.
- [ ] **Step 4: Run** `cd src-tauri && cargo test && cargo build` — expect PASS and a clean build.
- [ ] **Step 5: Commit** `feat: add context doc to review prompt`.

### Task 6: Frontend API and Settings UI

**Files:**
- Modify: `src/client/hooks/useTauriApi.ts`
- Modify: `src/client/hooks/useSettings.ts` (expose `contextLinks` and an updater; its fallback `Config` literal needs `context_links: []`)
- Modify: `src/client/components/SettingsModal.tsx`

**Interfaces:**
- Produces in `tauriApi`: `resolveContextLink(owner: string, repo: string): Promise<{ linkName: string | null; allowUpdates: boolean; warnings: string[] }>`; `parseContextSections(text: string): Promise<ContextSections>`; `applyContextEdits(linkName: string, edits: ContextEdit[]): Promise<EditResult[]>`.
- Produces types: `ContextEdit { section; old; new }`, `ContextSections { impact: string | null; edits: ContextEdit[]; rest: string }`, `EditResult { section: string; status: 'applied' | 'not_found' | 'ambiguous' | 'empty' }`.
- Produces in `useSettings`: `updateContextLinks(links: ContextLink[]): Promise<void>` and `contextLinks: ContextLink[]` on the settings context value.

- [ ] **Step 1: Add the API wrappers and types.**
- [ ] **Step 2: Extend `useSettings`**; saving a link must keep `repos` and `defaults` intact.
- [ ] **Step 3: Add a "Context docs" section to `SettingsModal`** matching the approved mockup: per link a name, path, repo list (add/remove `owner/repo` text entries; the mockup showed checkboxes, but repos are free text here — builder's call), an "Allow reviewer to propose updates" checkbox, and "Add context link" / remove buttons.
- [ ] **Step 4: Verify** `npx tsc --noEmit` passes and `npm run build:client` succeeds.
- [ ] **Step 5: Commit** `feat: context docs settings UI`.

### Task 7: Context panel in the review result

**Files:**
- Create: `src/client/components/ContextDocPanel.tsx`
- Modify: `src/client/components/ExplanationPanel.tsx`

**Interfaces:**
- Consumes: `tauriApi.resolveContextLink`, `parseContextSections`, `applyContextEdits`; `useReview()` for `explanation`, `loading`, and the PR owner/repo (builder finds the field in `ReviewContext`).
- Produces: `ContextDocPanel()` rendered in `ExplanationPanel` for every Preset. When the review is not loading and the PR's repo has a link: shows warnings, a "Context impact" block (markdown), and, if `allowUpdates` and edits exist, a checkbox list (all checked by default) showing section, old text, new text, plus an "Apply N selected to CONTEXT.md" button. After Apply, shows each edit's status (applied or skipped with reason) and disables the button. The main explanation markdown passed to preset views is `ContextSections.rest` when a link exists, so raw edit blocks do not show. Renders nothing for unlinked repos.

- [ ] **Step 1: Implement the panel and wire `rest` into `ExplanationPanel`.** Parse once when `loading` turns false and when a cached review loads.
- [ ] **Step 2: Verify** `npx tsc --noEmit` and `npm run build:client` pass.
- [ ] **Step 3: Manual check** (use the `run` skill; `npm run tauri:dev`): link `~/Alation/context_mds/lineage/CONTEXT.md` to a test repo in Settings, review a PR in that repo, confirm the panel shows, uncheck one edit, Apply, and confirm only checked edits changed the file (`git diff` on a copy). Review a PR in an unlinked repo and confirm no panel and no change.
- [ ] **Step 4: Commit** `feat: show context impact and checkbox edits in review result`.
