# Focus Highlights Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** After a review finishes, a Focus button runs one Haiku call that picks the most important added line ranges; Monaco highlights them in two tiers and a panel lists them.

**Architecture:** New Rust module `focus.rs` holds pure logic (diff numbering, prompt, tolerant parse, clamp) and the `run_focus` Tauri command (one-shot `claude -p`, same pattern as `convert_to_a2ui`, plus a disk cache). The React side adds per-tab Focus state next to the A2UI state, a `FocusPanel`, and a third decoration set in `DiffViewer`.

**Tech Stack:** Rust (Tauri 2, serde, std::process), React 19 + TypeScript, `@monaco-editor/react`, Tailwind.

**Spec:** `docs/superpowers/specs/2026-11-25-focus-highlights-design.md`

## Global Constraints

- Focus runs only after a review is complete (`explanation` non-empty, `loading` false). Never automatic.
- Input to the model: PR title, body, review text with **Context doc** sections stripped (`context_docs::parse_context_sections(..).rest`), numbered diff.
- Output items: `file`, `start`, `end`, `tier` (`high` | `medium`), `reason` (one line). Max 15 items after clamping.
- Highlights never leave added lines of the diff.
- Focus uses the Claude CLI only (`claude -p --model <alias> --output-format json`), like `convert_to_a2ui`. Model setting values are CLI aliases: `haiku` (default), `sonnet`, `opus`. (Call: the alias avoids a wrong Bedrock model ID; `haiku` resolves to the newest Haiku the CLI knows.)
- Cache: file in `paths::cache_dir()`, key = owner, repo, number, short head SHA, focus model, stable hash of the stripped review text.
- Use the CONTEXT.md term **Focus**. Highlight colours differ from the purple review annotation (`annotation-highlight`).
- Commit steps run only if the user has allowed commits this session. Work on a new branch `feat/focus-highlights` (current branch is `feat/context-docs`).
- Checks: `cargo test` in `src-tauri`, `npm run build:client` at the repo root. There is no frontend test runner; do not add one.

## Review Focus

1. Model paths come back as `b/src/a.rs`, `./src/a.rs` or wrapped in backticks → normalised, not dropped (Task 1 test).
2. Range starts or ends on a context/removed line, or `start > end` → swapped and trimmed to added lines; a range spanning a gap splits into runs (Task 1 test).
3. Answer wrapped in prose or a ```json fence, or `[]` → parsed; `[]` shows "Nothing important found", not an error (Task 1 test, Task 4 manual check).
4. Diff has a deleted file, binary file, lockfile, rename, `\ No newline at end of file` marker, or is over the size cap → skipped files are listed and numbering of the rest stays right (Task 1 test).
5. User switches tab, opens another PR, or re-reviews while Focus runs → result dropped, no highlights on the wrong PR (Task 3 run counter, Task 5 manual check).

---

### Task 1: Pure Focus logic in Rust

**Files:**
- Create: `src-tauri/src/commands/focus.rs`
- Modify: `src-tauri/src/commands/mod.rs` (add `pub mod focus;`)
- Modify: `CONTEXT.md` (add term **Focus**, one line, avoid-list: "Highlights", "Key lines")

**Interfaces:**
- Produces (all `pub`, in `focus.rs`):
  - `enum FocusTier { High, Medium }` — serde `rename_all = "lowercase"`.
  - `struct FocusItem { file: String, start: u32, end: u32, tier: FocusTier, reason: String }` — serde `camelCase`, derives `Debug, Clone, PartialEq, Serialize, Deserialize`.
  - `struct NumberedDiff { text: String, added: HashMap<String, BTreeSet<u32>>, skipped: Vec<String> }`
  - `fn number_diff(diff: &str, max_bytes: usize) -> NumberedDiff`
  - `fn build_focus_prompt(title: &str, body: &str, review_text: &str, numbered_diff: &str) -> String`
  - `fn parse_focus_items(raw: &str) -> Option<Vec<FocusItem>>`
  - `fn clamp_items(items: Vec<FocusItem>, added: &HashMap<String, BTreeSet<u32>>, max: usize) -> Vec<FocusItem>`
  - `const MAX_DIFF_BYTES: usize = 150_000;` `const MAX_ITEMS: usize = 15;`

- [ ] **Step 1: Branch.** `git checkout -b feat/focus-highlights`.
- [ ] **Step 2: Write failing tests in `focus.rs` `#[cfg(test)]`:**
  - `number_diff_numbers_added_and_context_lines`: hunk `@@ -10,3 +10,4 @@` for `src/a.rs` with lines ` ctx`, `+added`, `-gone`, ` tail`. Assert `added["src/a.rs"] == {11}`; `text` contains `11+ added`, `10  ctx`, `12  tail`, `-  gone`.
  - `number_diff_skips_deleted_binary_lockfile_and_generated`: diff with a deleted file (`+++ /dev/null`), `Binary files differ`, `Cargo.lock`, `app.min.js`, and one normal file. Assert `skipped` holds the four names, `added` has only the normal file.
  - `number_diff_ignores_no_newline_marker`: `\ No newline at end of file` after an added line does not advance numbering.
  - `number_diff_stops_at_size_cap`: two files, `max_bytes` smaller than both together. Assert second file in `skipped`, not in `added`.
  - `parse_accepts_fence_prose_and_empty`: raw as bare array, as ```` ```json ```` fence, as prose + array, and `[]` (→ `Some(vec![])`). Garbage → `None`.
  - `clamp_normalises_paths`: items with file `b/src/a.rs`, `./src/a.rs`, `` `src/a.rs` `` all resolve to `src/a.rs`.
  - `clamp_swaps_and_trims_to_added_lines`: added `{11,12,15}`; item `start 16, end 10` → items covering exactly `11-12` and `15-15` (split into runs, same tier and reason).
  - `clamp_drops_unknown_files_and_caps_count`: unknown file dropped; 20 valid items with `max 15` → 15 returned, `High` items kept before `Medium`.
  - `prompt_contains_inputs_and_importance_rule`: prompt includes title, body, review text, numbered diff, and the sentence that small changes in error handling, auth, concurrency, money or data paths are important.
- [ ] **Step 3: Run** `cd src-tauri && cargo test focus` → FAIL (items undefined).
- [ ] **Step 4: Implement** the signatures above. Numbering format: added `"{n}+ {code}"`, context `"{n}  {code}"`, removed `"-  {code}"`, file header `"=== {path} ==="`. Parse by `diff --git`, `+++ `, `@@ -a,b +c,d @@` (same regex logic as `src/client/utils/diffHunks.ts`; a second parser is unavoidable because the prompt is built here and Rust is the only side with a test runner). Skip rules: `/dev/null` target, a `Binary files` line, basenames `package-lock.json yarn.lock pnpm-lock.yaml Cargo.lock go.sum`, suffix `.lock`, `.min.js`, `.min.css`, path containing `/dist/`. Prompt asks for ONLY a JSON array of the item shape, ranks by impact, prefers the logic over declarations, types, imports, renames and boilerplate. Sort clamp output `High` before `Medium`, stable within a tier.
- [ ] **Step 5: Run** `cargo test focus` → PASS. Add the **Focus** line to `CONTEXT.md`.
- [ ] **Step 6: Commit** `feat: add focus diff numbering, prompt, parse and clamp`.

---

### Task 2: `run_focus` command, cache, focus model config

**Files:**
- Modify: `src-tauri/src/commands/focus.rs`
- Modify: `src-tauri/src/commands/config.rs` (`ConfigDefaults.focus_model`)
- Modify: `src-tauri/src/lib.rs:49` area (register `commands::focus::run_focus`)

**Interfaces:**
- Consumes: Task 1 functions; `PRMetadata` from `commands::github`; `paths::cache_dir()`.
- Produces:
  - `struct FocusResult { items: Vec<FocusItem>, skipped_files: Vec<String> }` (serde camelCase).
  - `#[tauri::command] async fn run_focus(pr: PRMetadata, diff: String, review_text: String, focus_model: String, force: bool) -> Result<FocusResult, String>`
  - `fn focus_cache_filename(owner: &str, repo: &str, number: u32, sha: &str, model: &str, review_hash: &str) -> String`
  - `fn stable_hash(text: &str) -> String` (FNV-1a 64-bit, 16 hex chars; `DefaultHasher` is not stable across Rust versions)
  - `ConfigDefaults.focus_model: String`, serde default `"haiku"`.

- [ ] **Step 1: Failing tests:** `focus_cache_filename_includes_all_key_parts` (assert exact string `focus-acme-widget-42-abcdef1-haiku-<hash>.json`); `stable_hash_is_deterministic_and_differs_by_input`; in `config.rs`: `legacy_config_defaults_focus_model_to_haiku` (legacy JSON without `focus_model` → `"haiku"`).
- [ ] **Step 2: Run** `cargo test focus config` → FAIL.
- [ ] **Step 3: Implement.** `run_focus`: strip **Context doc** sections from `review_text`; look up cache unless `force`; `number_diff(&diff, MAX_DIFF_BYTES)`; build prompt; spawn `claude -p --model <focus_model> --output-format json` with the same PATH and env passthrough as `convert_to_a2ui` (`src-tauri/src/commands/a2ui.rs:54-78`); run it inside `tauri::async_runtime::spawn_blocking` so the UI thread is not blocked; extract the `result` string like A2UI does; `parse_focus_items` → `None` returns `Err("Focus answer could not be parsed")`; `clamp_items(.., MAX_ITEMS)`; write cache; return `FocusResult`. Reject `focus_model` not in `haiku|sonnet|opus` with an error (value goes to a CLI arg).
- [ ] **Step 4: Run** `cargo test` (whole crate) → PASS. `cargo build` compiles with the command registered.
- [ ] **Step 5: Commit** `feat: add run_focus command, cache and focus model setting`.

---

### Task 3: Client API, per-tab state, context actions, setting

**Files:**
- Modify: `src/client/hooks/useTauriApi.ts` (types `FocusItem`, `FocusResult`; `tauriApi.runFocus`; `Config.defaults.focus_model`)
- Modify: `src/client/hooks/useSettings.ts` (`Settings.focusModel`, `configToSettings`, `updateSettings`)
- Modify: `src/client/context/TabsContext.tsx:24-48,63-91`
- Modify: `src/client/context/ReviewContext.tsx` (type at 12-56, reset block at 207-223)

**Interfaces:**
- Consumes: Task 2 `run_focus`.
- Produces:
  - `type FocusItem = { file: string; start: number; end: number; tier: 'high' | 'medium'; reason: string }`
  - `type FocusResult = { items: FocusItem[]; skippedFiles: string[] }`
  - `tauriApi.runFocus(pr: PRMetadata, diff: string, reviewText: string, focusModel: string, force: boolean): Promise<FocusResult>`
  - `Settings.focusModel: 'haiku' | 'sonnet' | 'opus'`
  - `TabState` adds: `focusItems: FocusItem[] | null`, `focusSkipped: string[]`, `focusLoading: boolean`, `focusError: string | null`, `focusVisible: boolean`, `focusTarget: { file: string; start: number } | null` (defaults `null`, `[]`, `false`, `null`, `true`, `null`).
  - `useReview()` adds: `focusItems`, `focusSkipped`, `focusLoading`, `focusError`, `focusVisible`, `focusTarget`, `triggerFocus(force?: boolean): void`, `toggleFocusVisible(): void`, `jumpToFocus(item: FocusItem): void` (sets `selectedFile` and `focusTarget`), `consumeFocusTarget(): void`.

- [ ] **Step 1: Add types, API method, settings field, tab state defaults.**
- [ ] **Step 2: Implement `triggerFocus`.** Keep `focusRunRef = useRef<Record<string, number>>({})`. `triggerFocus` captures `tabId`, bumps the counter, sets `focusLoading: true, focusError: null`, calls `runFocus(prData, activeTab.diff, activeTab.explanation, settings.focusModel, force)`, and applies the result only if the counter is unchanged. `triggerReview` also bumps the counter for its tab and resets all focus fields in the existing reset block. Tab close needs no extra code (`updateTab` on a missing id is a no-op).
- [ ] **Step 3: Verify** `npm run build:client` → no type errors.
- [ ] **Step 4: Commit** `feat: add focus client state and API`.

---

### Task 4: Monaco decorations, FocusPanel, settings selector

**Files:**
- Modify: `src/client/components/DiffViewer.tsx` (new effects after the pending-comment effect at ~241)
- Create: `src/client/components/FocusPanel.tsx`
- Modify: `src/client/components/ExplanationPanel.tsx` (render `<FocusPanel />` after the A2UI block, before `<ContextDocPanel>`)
- Modify: `src/client/components/SettingsModal.tsx` (`GeneralTab`: "Focus Model (Claude CLI)" selector, Haiku / Sonnet / Opus, same button style as Review Model)
- Modify: `src/client/styles/globals.css` (next to `.annotation-highlight` at 157)

**Interfaces:**
- Consumes: Task 3 `useReview()` additions.
- Produces: CSS classes `focus-high`, `focus-medium`, `focus-glyph-high`, `focus-glyph-medium`.

- [ ] **Step 1: DiffViewer decorations.** When `focusVisible` and `focusItems` are set, add one whole-line decoration per line of each item for `selectedFile` in a `focusDecorationsRef` collection (clear on change). Options: `className` by tier, `glyphMarginClassName` by tier, `glyphMarginHoverMessage: { value: '**High** — <reason>' }`, `overviewRuler` colour by tier (amber `#f59e0b` high, sky `#38bdf8` medium). Colours must not be purple.
- [ ] **Step 2: Reveal.** Effect on `[focusTarget, modified, selectedFile]`: when `focusTarget.file === selectedFile` and `modified` is non-empty, call `modifiedEditor.revealLineInCenter(focusTarget.start)` then `consumeFocusTarget()`.
- [ ] **Step 3: `FocusPanel`.** Hidden unless `explanation` non-empty and not `loading`. States: idle → "Focus" button; loading → pulse text; error → message + "Retry"; items → ranked list (High first), each row `file:start-end` + reason, click calls `jumpToFocus`; empty items → "Nothing important found"; `focusSkipped` non-empty → one muted line "Skipped: …"; "Show highlights" toggle (`toggleFocusVisible`); "Re-run" calls `triggerFocus(true)`. Follow `ContextDocPanel` styling.
- [ ] **Step 4: Settings selector** bound to `settings.focusModel`.
- [ ] **Step 5: Verify** `npm run build:client` → no type errors.
- [ ] **Step 6: Commit** `feat: show focus highlights and panel`.

---

### Task 5: End-to-end check in the app

**Files:** none (fixes go in the file that owns the bug).

- [ ] **Step 1:** `npm run tauri:dev`. Review a real PR with the Review preset. Click Focus. Expect: list appears, amber and sky highlights on added lines only, none on removed or unchanged lines, hover shows the reason, row click opens the file and centres the line.
- [ ] **Step 2 (Review Focus 5):** Click Focus, switch tab at once, open another PR in the first tab or click Review again. Expect: no highlights from the old PR appear.
- [ ] **Step 3 (Review Focus 3):** Run Focus on a trivial PR (docs only). Expect "Nothing important found" or a short list, never a crash.
- [ ] **Step 4:** Close and reopen the same PR (cached review). Click Focus. Expect an instant result from cache. Click Re-run. Expect a fresh call.
- [ ] **Step 5:** `cd src-tauri && cargo test` and `npm run build:client` → both pass.
- [ ] **Step 6: Commit** any fixes: `fix: focus end-to-end issues`.
