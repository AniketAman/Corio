# PR Inbox — design (short)

Date: 2026-11-25 · Size: small project

## Intent and why

The user reviews many PRs in repos they do not know well. Today they must find a PR URL (GitHub, Slack) and paste it into the empty tab. The **Inbox** lists the PRs waiting on them, so one click starts a review. Inspired by paradev's Pull Requests page (`PullRequestsView`, MIT; structure only, nothing copied).

## Goals

- The empty tab shows an Inbox under the URL box, with three lists: **Needs my review** (default), **Authored by me**, **Reviewed by me**.
- Each row: `repo #number`, title, author, relative age, draft marker, label chips (max 3), comment count, and a repo mark when the repo is registered (those open in repo mode).
- Click a row = the same flow as pasting its URL (`triggerReview(url)`, current preset).
- **Collapsed by default:** the list shows only as many rows as fit the visible screen (fixed row height, recomputed on resize and when results load; at least 3). A **Show more (N)** button expands to every loaded row; **Show less** collapses again. No inner scrollbar when collapsed.
- A text box filters the loaded list by title, repo, author or number. A refresh button reloads the current list.

## Non-goals

- Review decision or CI status in the list (search results do not carry them; the Summary shows them after opening).
- Pagination beyond 50 results, polling, notifications, saved filters, other lists ("Mentions me", per-repo).
- Caching. Lists load on open and on refresh.

## Anti-goals

- Blocking the URL box. Pasting a URL must work while the list loads or fails.
- Passing user text to the `gh` command line. Filtering is client-side.
- Showing another tab's or an older request's results after a refresh or list switch.

## Constraints

- `gh search prs <qualifier> --state=open --limit 50 --json number,title,repository,author,updatedAt,isDraft,url,labels,commentsCount`. Qualifier by list: `--review-requested=@me`, `--author=@me`, `--reviewed-by=@me`. The Rust command takes a list name from an allow-list, never free text.
- Verified: the first query works with the user's auth (22 results across `Alation` and `Alation-Depreciated`).
- Registered repos come from the config (`repos` keys), matched case-insensitively like `find_repo_path`.
- Use this app's tokens and the existing `Button`, `Badge`, and skeleton styles. Add CONTEXT.md term **Inbox**.

## Design

- **Rust:** `src-tauri/src/commands/inbox.rs`. `pub fn parse_inbox(json: &str) -> Vec<InboxPR>` (pure, tested: full result, missing fields, empty array, invalid JSON gives empty) and `#[tauri::command] async fn search_inbox(list: String) -> Result<Vec<InboxPR>, String>` (allow-list check, `gh` call in `spawn_blocking`). `InboxPR { owner, repo, number, title, author, updated_at, is_draft, url, labels: Vec<String>, comments_count }`, camelCase.
- **Client:** `src/client/components/inbox/PRInbox.tsx` plus `InboxRow.tsx`. Local state (not tab state): active list, results per list, loading and error per list, filter text. A request counter drops stale results. The default list loads on mount; other lists load on first select. Rendered inside `EmptyTab` under the URL box.
- **States:** loading skeleton, empty ("Nothing is waiting on you."), error with a Retry button and the message (for example `gh` not signed in).
- **Layout:** the large icon in `EmptyTab` shrinks so the list has room. Collapsed, the list fits the screen. Expanded, the empty tab scrolls.

## Left to the builder

Exact row styling, icon size, relative-time reuse (`summary/time.ts`), limit on label chips, keyboard handling in the list.

## Calls I made (not agreed)

- Filter is client-side only; counts on the chips show the loaded list size.
- 50 results per list; no "load more".
- Registered-repo mark is informational; unregistered PRs still open (diff-only review).

## Done criteria

- Open the app: "Needs my review" shows within a few seconds; pasting a URL works at once.
- Clicking a row opens a tab and starts the review.
- Switching lists, refreshing, or filtering never shows stale or mixed results.
- `gh` failure shows an error and Retry; the URL box is unaffected.
- `cargo test` (parse tests) and `npm run build:client` pass.
