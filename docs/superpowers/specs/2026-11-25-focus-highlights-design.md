# Focus highlights — design

Date: 2026-11-25 · Branch: `feat/context-docs` lineage (new branch expected) · Size: project

## Intent and why

The user reviews PRs in codebases they do not know. Reading every change to find the one that has real impact is slow. Small fixes and optimisations are the hardest: the user cannot tell from the diff whether they matter.

**Focus** is a button, shown after a review is complete. It runs one extra AI call. The call reads the diff and the finished review text (which already holds the PR understanding). It picks the lines where the real implementation happens and skips declarations, interfaces, types, imports and boilerplate. Monaco highlights those lines in two tiers. A ranked list in the panel explains each one and jumps to it.

## Goals

- One click after a review gives highlighted implementation lines in the diff editor.
- Cheap: small model (Haiku by default), diff-only input, no tool access, trivial noise removed before the call.
- Precise at line level, not hunk level. A hunk that mixes a type declaration with logic highlights only the logic.
- Works in Repo mode and Standalone mode. Does not depend on the **Preset** (the review text of any preset is valid input).

## Non-goals

- Running Focus before or alongside the review. Decided: **after review only.** Without review text, Haiku has only the PR title and description, which is too weak.
- Replacing the review, the existing purple review annotations, or pending-comment decorations. Focus is additive.
- Auto-posting comments to GitHub from Focus results.
- Focus for Codex-provider-only setups beyond what the existing A2UI call already supports (see Calls).

## Anti-goals (failure even if it "works")

- Highlighting most of the diff. If more than a small share of changed lines are highlighted, Focus has no value.
- Highlighting lines that are not in the diff, or wrong lines (off-by-N) in the editor.
- Marking a risky one-line change (hot path, auth check, error handling) as unimportant because it is small.
- Stale results shown on the wrong PR, tab or commit.

## Constraints

- Desktop app: Tauri (Rust commands in `src-tauri/src/commands`, React in `src/client`).
- Precedent for a one-shot call: `convert_to_a2ui` in `src-tauri/src/commands/a2ui.rs` (spawns `claude -p --model haiku --output-format json`, tolerant JSON extraction). Reuse its process and env setup pattern.
- Monaco `DiffViewer.tsx` shows full file contents (base/head), not hunks. Decorations go on the modified editor, as the existing annotation and pending-comment decorations do.
- `parseDiffLines` (`src/client/utils/diffHunks.ts`) gives the set of changed or in-hunk new-file lines per file. Reuse it. Do not write a second diff parser unless unavoidable.
- The `haiku` entry in `useSettings.ts` maps to `claude-haiku-4-5-20251001`. Haiku 5.5 is available (`claude-haiku-5-5`) and should be the Focus default.
- Strip **Context doc** sections from the review text before sending, as `convert_to_a2ui` does (`context_docs::parse_context_sections(...).rest`).
- No frontend tests exist today. Rust has unit tests. Pure logic (numbering, parsing, clamping) must be testable by whichever side hosts it.
- Use project language from `CONTEXT.md`. Add one term: **Focus** — an after-review call that picks the most important changed line ranges, shown as highlights.

## Approaches considered

| Option | Idea | Trade-off |
|---|---|---|
| A. Hunk ranking | Split diff to hunks, drop trivial ones, model ranks hunk IDs | Cheapest, no line-number errors. Coarse: mixed hunks highlight fully. |
| **B. Numbered line ranges (chosen)** | Each added line carries its new-file line number in the prompt. Model returns `{file, start, end, tier, reason}`. Output is clamped to changed lines. | Precise. Slightly more output tokens. Needs clamping because models can be off by a few lines. |
| C. Two passes | Pick hunks, then ranges inside top hunks | Lower cost on huge PRs, but two calls and more parts. Not worth it for a personal tool. |

The user chose **B**. Reason: the pain is finding the real change inside a PR the user does not know; A blurs that.

## Design (decided with the user)

- **Trigger:** a Focus button in the review panel, enabled only when the review is complete and review text exists. No automatic run.
- **Input to the model:** PR title and body, review text (context sections stripped), and a numbered diff. Added lines show their new-file line number. Context lines show it too. Removed lines show no number but stay visible so the model sees what was deleted.
- **Pre-filter (deterministic, before the call):** drop binary files, deleted files, lockfiles and obvious generated files. Drop import-only and blank-only changes if cheaply detectable. Details are the builder's call.
- **Output:** JSON array. Each item: `file`, `start`, `end`, `tier` (`high` | `medium`), `reason` (one line). Parsing is tolerant, as in `fix_a2ui_payload`.
- **Clamp:** every range is intersected with that file's changed lines. Drop items for unknown files or ranges with no changed line. Cap the total count (about 15 items).
- **Monaco:** two decoration styles (`high`, `medium`) with a gutter marker and an overview-ruler mark. The colour must differ from the purple review annotation. The gutter hover shows the reason. A toggle turns Focus highlights on and off without a new call.
- **Panel:** a ranked list (High first). Each row: file, line range, reason. Click selects the file and scrolls the editor to the range.
- **Model:** a Focus model setting, default Haiku 5.5. The user can switch to Sonnet when Haiku misses.
- **Cache:** results are stored on disk so reopening a PR does not re-run Focus. Key includes owner, repo, PR number, head SHA, the Focus model and a short hash of the review text. A forced re-review or a new review text must not show old Focus results.

## Left to the builder

- Where the pure logic lives (Rust vs TS) for numbering and clamping. Constraint: no second diff parser, and it must be unit-testable.
- Exact prompt wording, diff size cap and truncation note, the noise-filter rules, the item cap.
- Exact colours, CSS class names, and button and list placement. Follow the pattern of `ContextDocPanel` and `A2UIView` in `ExplanationPanel.tsx`.
- Per-tab state shape. Follow the `a2uiPayload` / `a2uiLoading` / `a2uiError` pattern in `TabsContext` and `ReviewContext`.
- How the Focus glyph coexists with the existing gutter glyph click (`DiffViewer` opens the comment widget on glyph margin clicks).
- Whether Focus follows the Claude CLI only (as A2UI does) or also supports the Codex provider.

## Calls I made (not agreed with the user)

- Separate cache file instead of extending `CachedReview`.
- Item cap about 15 and two tiers only.
- Default Focus model Haiku 5.5, as a setting.
- Panel list placed with the other review panels, not in a new tab.
- Results are not persisted into the review text and are not sent to GitHub.

## Risks

- Haiku may rank a small risky change as low. Mitigations: tiers, model setting, and the prompt must say that small changes in error handling, auth, concurrency, money or data paths count as important.
- Large PRs may exceed the diff size cap. The result must say when files were skipped.
- Line numbers wrong after clamping. Verify with at least one real PR in the app.

## Done criteria

- With a finished review, clicking Focus produces highlighted lines in Monaco and a ranked list. No highlighted line is outside the diff.
- Switching file, tab, or PR never shows another PR's highlights. A Focus call that finishes after a tab switch is dropped or applied to its own tab only.
- Failure of the call or an unparsable answer shows a clear error and keeps the review intact.
- Unit tests cover numbering, parsing and clamping. `cargo test` passes and the client builds (`npm run build:client`).
