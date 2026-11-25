# PR Summary view — design

Date: 2026-11-25 · Size: project · Approach: A (Summary and Changes tabs in the centre pane)

## Intent and why

The user opens a PR to review it and today lands on an empty diff area ("Select a file") while the AI review runs. They want the GitHub-style PR overview as the default view, so they can read the details while the review runs: state, title, author, branches, labels, merge status, reviews, checks, description and the activity timeline.

The reference is paradev (`github.com/paradevai/paradev`, MIT, Superset Inc.), `apps/desktop/src/renderer/routes/_authenticated/_dashboard/pull-requests/components/`. Its PR page has a **Summary** tab and a **Changes** tab. This app gets the same pair in the centre pane.

## Goals

- Opening a PR (new or cached review) shows the **Summary** in the centre pane by default, as soon as PR metadata is loaded. It does not wait for the review.
- Summary content, in this order: header (state pill, `repo #n`, large title, author with avatar, age, `head → base`, label chips); info rail (merge status, reviews, checks, comment counts); the PR description as markdown; an Activity timeline (commits, reviews, comments, existing inline review comments).
- A **Changes** tab holds the existing diff viewer, with a `+additions −deletions` stat on the tab label.
- Picking a file (file tree, Focus row, annotation jump) switches to Changes.
- Design and structure follow paradev. Components are re-implemented with this app's tokens and stack.

## Non-goals

- Merge, draft-toggle, close, or merge-queue actions. Stack views. A conversation comment composer. The existing pending-review flow in the Actions tab stays the only way to post comments.
- Live updates or polling. Data is fetched when a PR is opened or re-reviewed.
- Copying paradev's stack (lingui, `@superset/ui`, tRPC, TanStack Query). No new runtime dependencies if avoidable.

## Anti-goals

- The Summary fetch delaying or failing the AI review. The review path must not wait on it.
- A blank or broken Summary when the extra fetch fails. Basic fields from existing PR metadata must still show.
- Breaking the current flow: file click opens the diff, Focus jump, Monaco comments, tabs per PR.
- Copied code without the MIT notice.

## Constraints

- Tauri app: Rust commands in `src-tauri/src/commands`, React in `src/client`. GitHub data comes from the `gh` CLI (`run_command`), as in `fetch_pr_metadata` (`github.rs`).
- Existing PR data: `PRMetadata` has title, body, author, refs, files with +/-, reviewers, approvers, changes requesters, `existing_comments`. It has no state, draft flag, dates, avatars, labels, merge status, checks, commits or issue comments.
- Centre pane today: `App.tsx` renders `<DiffViewer />` in the middle column. `DiffViewer` shows "Select a file to view diff" when `selectedFile` is null.
- Per-tab state lives in `TabsContext` (`TabState`); actions live in `ReviewContext`. `triggerReview` sets `prData` early, then streams the review.
- Styling uses this app's CSS tokens (`text-text-*`, `bg-surface-*`, `border-border`), dark and light themes.
- MIT: keep paradev's copyright and licence text in a `THIRD_PARTY_NOTICES.md` and note the source in each adapted component's header comment.

## Approaches considered

| Option | Idea | Trade-off |
|---|---|---|
| **A. Summary / Changes tabs in the centre pane (chosen)** | Centre shows Summary by default; Changes holds the diff. Review streams in the right panel as today. | Closest to paradev and to the request. Moderate change in `App.tsx` and state. |
| B. Summary tab in the right panel | Add a Summary tab beside AI Review. | Smallest change, but the panel is narrow and the diff stays the default. |
| C. Full-page PR view with review in a drawer | Rebuild layout around the PR page. | Matches paradev most closely; needs a layout rewrite. |

The user chose **A**.

## Design

### Data
- New Rust command `fetch_pr_overview(owner, repo, number) -> PROverview`, one `gh pr view --json state,isDraft,createdAt,author,labels,mergeable,mergeStateStatus,reviewDecision,reviews,statusCheckRollup,commits,comments`. A pure function parses the JSON into the struct (unit-tested with a fixture). Fields: state (`open`/`closed`/`merged`), `isDraft`, `createdAt`, author login and avatar URL, labels (name, colour), merge status, review decision, reviews (author, state, time), checks (name, status, conclusion, link), commits (short sha, headline, author, date), issue comments (author, body, time).
- The client calls it right after `fetch_pr_metadata` returns, without awaiting it before the review starts. Same call on the cached-review path.
- Per-tab state: `overview`, `overviewLoading`, `overviewError`, and `centerView: 'summary' | 'changes'` (default `'summary'`, reset to `'summary'` when a new PR opens). A run counter per tab drops stale results (same pattern as Focus).

### UI (centre pane)
- Tab strip at the top of the centre pane: **Summary** and **Changes** with a `+N −M` stat from `prData.additions/deletions`.
- Summary layout: header; then two columns on wide panes (description and activity on the left, info rail on the right) and one column on narrow panes.
- Components adapted from paradev: item header, state pill, info rail, markdown body, activity timeline with commit runs and review events, checks summary, diff stat. Existing inline review comments (`prData.existingComments`) appear in the timeline.
- Loading: the header and description render from `prData` at once. The rail and timeline show a skeleton until `overview` arrives. If the fetch fails, the rail and timeline show a one-line muted note; nothing else changes.
- `DiffViewer` is shown only on the Changes tab. Setting `selectedFile` from any source sets `centerView` to `'changes'`.
- The right panel's "Description" tab becomes redundant. It is removed (my call).

### Settled after the builder check (my calls)
- **Inline comment dates:** `PRReviewComment` stays unchanged, so the review prompt and review cache are untouched. `fetch_pr_overview` makes its own second `gh api repos/{owner}/{repo}/pulls/{n}/comments --paginate` call and returns inline comments with author, path, line, body and `created_at`. This call lives inside the overview command, not on the review path.
- **Header before the overview arrives:** `PRMetadata` is not changed (it is stored in cached reviews). From `prData` the header shows `repo #n`, the title, the author login with an initials avatar, and `head → base` at once. The state pill, age, avatar image and label chips appear when the overview arrives. If the fetch fails they stay absent.
- **Overview is never cached or persisted.** It is fetched on every open, cached or not, and on every re-review. It lives only in tab state.
- **Switch to Changes:** the rule lives in the two writers of `selectedFile` in `ReviewContext`: `setSelectedFile` and `jumpToFocus`. It applies when the new file is non-null. `triggerReview`'s reset block sets `selectedFile: null` and `centerView: 'summary'`. The builder greps for any other writer of `selectedFile`.
- **Description tab:** the right panel's active tab is local state (`useState('review')`), not persisted. Delete `PRDescriptionPanel` and its tab.
- **Caps:** 100 commits and 100 comments, each per source. If a source returns exactly 100, show "Showing the latest 100". Bot or author-less entries show the login or "ghost".

### Left to the builder
- Exact component split and file names under `src/client/components/summary/`.
- How commits, reviews and comments merge into one ordered timeline, and the grouping rules for commit runs.
- A small relative-time helper (no new dependency unless needed).
- Avatar loading: `https://github.com/<login>.png?size=64` or the avatar URL from `gh`. The builder must check the Tauri CSP (`src-tauri/tauri.conf.json`) allows the image host, and use an initials fallback.
- Responsive breakpoint for one versus two columns.

## Calls I made (not agreed with the user)

- One `gh` call for all overview data, not several, to keep it fast.
- Selecting a file always switches to Changes.
- Remove the right panel's Description tab.
- No refresh button and no polling.
- No AI-review status chip in the Summary; the right panel already shows progress.

## Risks

- `gh pr view --json` field names or shapes differ by `gh` version. Mitigation: tolerant parsing, every field optional.
- Large PRs: many commits or comments make a long timeline. Cap commits and comments (builder chooses, about 100) and say when truncated.
- Avatar images blocked by CSP. Mitigation: initials fallback.

## Done criteria

- Open a PR: the Summary shows within the time of the metadata fetch, while the review is still streaming.
- Opening a cached review also shows the Summary.
- Clicking a file, a Focus row, or an annotation switches to Changes and shows the right file.
- If `fetch_pr_overview` fails, the Summary still shows header and description, and the review is unaffected.
- Two PR tabs keep independent `centerView` and overview state; a late overview result never lands on another PR.
- `THIRD_PARTY_NOTICES.md` exists with the paradev MIT notice.
- Rust unit tests for overview parsing pass (`cargo test`); `npm run build:client` passes.
