# PR Summary View Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans (chosen by the user, inline). Steps use checkbox syntax.

**Goal:** The centre pane opens on a GitHub-style **Summary** (header, info rail, description, activity timeline) with a **Changes** tab holding the diff viewer. Summary shows while the AI review runs.

**Architecture:** New Rust command `fetch_pr_overview` (two `gh` calls, pure parse function) runs beside the review and never blocks it. Per-tab state holds `overview` and `centerView`. New components under `src/client/components/summary/` are re-implemented from paradev (MIT) with this app's tokens. A `CenterPane` replaces the bare `<DiffViewer />` in `App.tsx`.

**Tech Stack:** Rust (Tauri 2, serde_json, `gh` CLI), React 19, TypeScript, Tailwind, `react-markdown`.

**Spec:** `docs/superpowers/specs/2026-11-25-pr-summary-view-design.md`

## Global Constraints

- The overview fetch is never awaited before the review starts; a failure never fails the review.
- `PRMetadata`, `PRReviewComment` and the review cache are unchanged.
- The overview is never cached or persisted; it is fetched on every open (cached review or not) and every re-review.
- `selectedFile` has two writers in `ReviewContext` (`setSelectedFile`, `jumpToFocus`); both set `centerView: 'changes'` when the file is non-null. `triggerReview`'s reset sets `centerView: 'summary'`, `selectedFile: null`.
- Caps: 100 commits, 100 comments; show "Showing the latest 100" when a source returns 100.
- Avatars: `https://github.com/<login>.png?size=64` with an initials fallback (CSP is `null`).
- Delete `PRDescriptionPanel` and its tab. Add `THIRD_PARTY_NOTICES.md` with the paradev MIT text; each adapted component header says "Adapted from paradevai/paradev (MIT)".
- Use CONTEXT.md terms **Summary** and **Changes**.
- Checks: `cargo test` in `src-tauri`, `npm run build:client`. No frontend test runner; do not add one.
- Work on branch `feat/pr-summary-view`. Commit only when the user asks.

## Review Focus

1. PR JSON with missing or null fields (no labels, no checks, `null` author, `statusCheckRollup` null) → parse gives empty lists, never panics (Task 1 test).
2. A check that is a `StatusContext`, not a `CheckRun`, and conclusions like `TIMED_OUT`, `NEUTRAL` → normalised (Task 1 test).
3. Overview result arriving after a tab switch, a new PR, or a re-review → dropped (Task 2 run counter; manual check in Task 4).
4. Overview fetch failing (no `gh` auth, rate limit) → Summary still shows header and description, review unaffected (Task 3 and manual check).
5. File picked from Focus or tree while on Summary → switches to Changes and shows that file (Task 2; manual check).

---

### Task 1: `fetch_pr_overview` in Rust

**Files:**
- Create: `src-tauri/src/commands/pr_overview.rs`
- Modify: `src-tauri/src/commands/mod.rs` (add `pub mod pr_overview;`), `src-tauri/src/lib.rs` (register command)

**Interfaces — Produces** (serde `camelCase`, all `Serialize, Deserialize, Debug, Clone, PartialEq`):
- `struct OverviewLabel { name: String, color: String }`
- `struct OverviewReview { author: String, state: String, submitted_at: String, body: String }` (state lowercase: `approved`, `changes_requested`, `commented`, `dismissed`, `pending`)
- `struct OverviewCheck { name: String, status: String, url: String }` (status: `success|failure|pending|skipped|cancelled`)
- `struct OverviewCommit { sha: String, headline: String, author: String, date: String }` (sha = first 7)
- `struct OverviewComment { author: String, body: String, created_at: String }`
- `struct OverviewInlineComment { author: String, path: String, line: u32, body: String, created_at: String }`
- `struct PROverview { state: String, is_draft: bool, created_at: String, author_login: String, labels: Vec<OverviewLabel>, mergeable: String, merge_state_status: String, review_decision: String, reviews: Vec<OverviewReview>, checks: Vec<OverviewCheck>, commits: Vec<OverviewCommit>, commits_truncated: bool, comments: Vec<OverviewComment>, comments_truncated: bool, inline_comments: Vec<OverviewInlineComment> }`
- `pub fn parse_overview(pr: &serde_json::Value, inline_lines: &str) -> PROverview`
- `#[tauri::command] pub async fn fetch_pr_overview(owner: String, repo: String, number: u32) -> Result<PROverview, String>`

- [ ] **Step 1: Failing tests** in `pr_overview.rs`:
  - `parse_overview_reads_a_full_pr`: fixture with `state OPEN`, `isDraft false`, label `bug/d73a4a`, one APPROVED review, one `CheckRun` COMPLETED/SUCCESS, one commit (`oid` 40 chars → `sha` 7 chars, `messageHeadline`, `authors[0].login`), one comment, `mergeable MERGEABLE`, `reviewDecision APPROVED`; inline line `{"path":"a.rs","line":3,"body":"x","author":"bob","created_at":"2026-01-02T00:00:00Z"}`. Assert each field.
  - `parse_overview_survives_missing_fields`: `{}` and `{"author":null,"statusCheckRollup":null,"labels":null}` → empty lists, `state ""`, no panic.
  - `parse_overview_normalises_checks`: CheckRun `COMPLETED` with `FAILURE`, `TIMED_OUT`, `CANCELLED`, `SKIPPED`, `NEUTRAL`, `IN_PROGRESS` status; StatusContext `SUCCESS`, `ERROR`, `PENDING`. Assert `failure, failure, cancelled, skipped, skipped, pending, success, failure, pending`.
  - `parse_overview_flags_truncation_at_100`: 100 commits → `commits_truncated true`; 99 → false; same for comments.
- [ ] **Step 2:** `cargo test pr_overview` → FAIL (unimplemented stubs).
- [ ] **Step 3: Implement.** Keys come from `gh pr view --json state,isDraft,createdAt,author,labels,mergeable,mergeStateStatus,reviewDecision,reviews,statusCheckRollup,commits,comments`. `CheckRun` has `name`, `status`, `conclusion`, `detailsUrl`; `StatusContext` has `context`, `state`, `targetUrl`. Command: two `run_command("gh", …)` calls inside `tauri::async_runtime::spawn_blocking`; the second is `gh api repos/{owner}/{repo}/pulls/{n}/comments --paginate --jq '.[] | {path, line: (.line // .original_line), body, author: .user.login, created_at}'`. If the first call fails, return `Err`; if the second fails, use an empty string.
- [ ] **Step 4:** `cargo test` → all PASS. Register command in `lib.rs`.

### Task 2: Client types, per-tab state, context actions

**Files:** Modify `src/client/hooks/useTauriApi.ts`, `src/client/context/TabsContext.tsx`, `src/client/context/ReviewContext.tsx`.

**Interfaces — Produces:**
- TS types mirroring Task 1 structs (`PROverview`, `OverviewLabel`, …) and `tauriApi.fetchPROverview(owner: string, repo: string, number: number): Promise<PROverview>`.
- `TabState` adds `overview: PROverview | null`, `overviewLoading: boolean`, `overviewError: string | null`, `centerView: 'summary' | 'changes'` (defaults `null, false, null, 'summary'`).
- `useReview()` adds `overview`, `overviewLoading`, `overviewError`, `centerView`, `setCenterView(view)`.

- [ ] **Step 1:** Add types, API method, state defaults.
- [ ] **Step 2:** In `ReviewContext`: add `overviewRunRef` (per-tab counter, like `focusRunRef`). A helper `loadOverview(tabId, pr)` bumps the counter, sets `overviewLoading`, calls `fetchPROverview` without `await` at the call site, applies the result only if the counter is unchanged. Call it right after `updateTab(tabId, { prData: pr })` (before the cache check, so both paths get it). The reset block sets `overview: null, overviewLoading: false, overviewError: null, centerView: 'summary'` and bumps the counter.
- [ ] **Step 3:** `setSelectedFile(file)` and `jumpToFocus` also set `centerView: 'changes'` when `file` is non-null.
- [ ] **Step 4:** `npx tsc --noEmit -p .` → no errors.

### Task 3: Summary components, CenterPane, cleanup

**Files:**
- Create: `src/client/components/summary/{StatePill,Avatar,SummaryHeader,InfoRail,ActivityTimeline,PRSummary}.tsx`, `summary/timeline.ts` (merge commits, reviews, comments, inline comments into one list sorted by ISO date; group adjacent commits into runs), `summary/time.ts` (`formatRelative(iso: string, now = Date.now()): string`), `src/client/components/CenterPane.tsx`, `THIRD_PARTY_NOTICES.md`.
- Modify: `src/client/App.tsx` (centre column renders `<CenterPane />`), `src/client/components/ReviewPanelTabs.tsx` (remove Description tab), `CONTEXT.md` (**Summary**, **Changes**).
- Delete: `src/client/components/PRDescriptionPanel.tsx`.

**Interfaces — Consumes:** Task 2 `useReview()` fields. **Produces:** `<CenterPane />`.

- [ ] **Step 1: `CenterPane`:** tab strip (Summary | Changes with `+additions −deletions` from `prData`), active tab from `centerView`. Summary → `<PRSummary />`; Changes → `<DiffViewer />` (mounted only when active).
- [ ] **Step 2: `SummaryHeader`:** from `prData` at once: `repo #n`, large title, author with `Avatar`, `head → base`. From `overview` when present: `StatePill` (open, draft, merged, closed, has conflicts), relative age, label chips (colour from `color`). Follows the paradev header layout.
- [ ] **Step 3: `InfoRail`:** Merge status (text from `state`, `isDraft`, `mergeable`, `mergeStateStatus`), Reviews (one row per reviewer with state, latest review per author), Checks (summary "N/M passing", first 6 with status icon, "View more"), Comments (counts). Skeleton while `overviewLoading`; one muted line when `overviewError`.
- [ ] **Step 4: `PRSummary`:** `SummaryHeader`, then two columns when wide (description + `ActivityTimeline` left, `InfoRail` right), one column when narrow. Description via `react-markdown` with `prose-review`; "No description provided." when empty. `ActivityTimeline` renders the merged list; truncation note when `commitsTruncated` or `commentsTruncated`.
- [ ] **Step 5:** Wire `App.tsx`, remove the Description tab and `PRDescriptionPanel`, add notice file and CONTEXT terms.
- [ ] **Step 6:** `npx tsc --noEmit -p .` and `npm run build:client` → pass.

### Task 4: Verify

- [ ] **Step 1:** `cd src-tauri && cargo test` → all pass; `npm run build:client` → pass.
- [ ] **Step 2 (manual, `npm run tauri:dev`):** open a PR: Summary shows while the review streams; state pill, labels, checks appear; click a file → Changes; click Summary → back; switch tabs mid-load → no cross-PR data; turn off network/`gh` auth → Summary still shows header and description.
