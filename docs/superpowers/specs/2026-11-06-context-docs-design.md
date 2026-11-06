# Context docs for reviews — design

Date: 2026-11-06

## Intent and why

Aniket keeps a living `CONTEXT.md` per feature area. Example: `~/Alation/context_mds/lineage/CONTEXT.md` (526 lines, about 37 KB). It describes one feature that spans several repos (`go-lineage-utils`, `go-lineage-write-service`, the monolith, `alation_airflow`, and more).

The reviewer today sees only the PR diff, the PR description, and (in repo mode) the checkout. It does not know the feature as a whole. So it cannot say "this PR changes documented behaviour X", and the doc goes stale after each PR.

Goal: when a PR is in a linked repo, the reviewer reads the matching context doc, uses its vocabulary, reports which documented behaviour the PR changes, and proposes edits to the doc. Aniket approves each edit with a checkbox. Only approved edits reach the file.

## Goals

1. Link one context doc to a list of repos (`owner/repo`).
2. For a PR in a linked repo, give the full doc to the model with the review prompt.
3. Show a new "Context impact" section in the review result: what the PR changes in documented behaviour, and which doc sections become wrong.
4. Show "Proposed updates to CONTEXT.md": a list of edits, each with a checkbox (checked by default). An Apply button writes only the checked edits.
5. A per-link flag "Allow reviewer to propose updates". When off, the reviewer gets the doc as read-only context and shows no proposed updates.

## Non-goals

- No doc update without the user clicking Apply.
- No automatic commit, branch, or PR for doc changes. The tool edits the file on disk only.
- No picking of doc sections. The full doc goes into the prompt.
- No new doc creation, and no scanning for docs. The user links docs by hand.
- No support for several docs per repo in this version (see Open for the builder).

## Anti-goals (would make this a failure even if it works)

- Reviews of unlinked repos change in any way. They must behave exactly as today.
- A doc write that the user did not check. An unchecked item never touches the file.
- A silent, partial, or corrupt write. If an edit cannot be applied exactly, report it and write nothing for that item.
- Review quality drops because the 37 KB doc crowds out the diff.

## Decisions made by the user

- One context link maps to several repos.
- Updates are written only from a visual checkbox list. Unchecked items are not written.
- Repos without a link: no change in behaviour.
- UI shape was approved from a mockup: Settings has a "Context docs" list (path, repo checkboxes, "Allow updates" checkbox). The review result has a "Context impact" section and a "Proposed updates" list with an Apply button.

## Decisions made by the assistant (user can overrule)

- The full doc goes into the prompt, not selected sections.
- Proposals come from the same review run, not a second model call.
- Edits are exact text replacements (old text, new text, plus a section label), not whole-file rewrites.
- The doc is appended to the prompt by the Rust code, not through a new template placeholder. Custom presets in `~/.code-reviewer/presets/` have their own templates and would not contain the placeholder.

## Constraints from the current code

- Prompt building: `src-tauri/src/commands/review.rs` `build_review_prompt` fills `{{...}}` placeholders. `start_review` calls it. The worktree is at `/tmp/.code-reviewer/{repo}-pr-{n}`; the context doc is outside the repo and outside the worktree.
- Output is streamed markdown chunks (`NormalizedOutput::Chunk`). The frontend splits it by `### ` headings (`ReviewPresetView.tsx` `parseReviewOutput`). There is no structured JSON result.
- Settings: Rust `config.rs` (`Config { repos, defaults }`), frontend `useSettings.ts`, UI `SettingsModal.tsx`. `repos` already maps `owner/repo` to a local path.
- Presets: built-in in `presets.rs`; custom ones load from `~/.code-reviewer/presets/`.
- Project vocabulary is in the repo `CONTEXT.md` (Preset, Repo mode, Standalone mode, Session). Use these terms.

## Behaviour

### Config

Add to config a list of context links. Each link has: `name`, `path` (to the `CONTEXT.md`), `repos` (list of `owner/repo`), `allowUpdates` (bool). Stored with the other settings. The Settings UI edits this list as in the approved mockup.

### Read side

At `start_review`, find the link whose `repos` contain the PR's `owner/repo`. If none: do nothing else. If found and the file reads fine: append a block to the prompt with the doc text and short rules:
- Treat the doc as the description of the feature before this PR.
- Use its terms.
- End the review with a `### Context Impact` section.
- If `allowUpdates` is on, also end with a `### Context Updates` section in a fixed machine-readable format (fenced block per edit with `section`, `old`, `new`).

If the file is missing or unreadable: run the review without the doc and show a visible warning. Do not fail the review.

### Result side

The frontend parses `### Context Impact` (plain markdown) and `### Context Updates` (edit blocks). It shows the updates as a checkbox list with the old and new text. Apply sends the checked edits to the backend.

### Write side

A new Tauri command takes the link name and a list of edits. For each edit: re-read the file, check that `old` occurs exactly once, replace it, then write the file. If `old` is not found or occurs more than once, skip that edit and report it. The backend allows writes only to a path that is in a configured link with `allowUpdates` on. After Apply, the UI shows which edits were written and which were skipped.

## Left to the builder

- Exact format of the edit blocks and parser details.
- Where the "Context impact" UI goes inside each preset view (Review, Strict, Security, Explain). Minimum: Review and Strict.
- How to show a warning when the doc is missing, and how to handle a stale doc if it changed on disk between the review and Apply (the exact-match check already protects the file).
- Prompt wording for the block.
- Tests: unit tests for link lookup, prompt block, edit parser, and the write step (including zero matches and several matches).

## Open for the builder (assistant's calls, low risk)

- One doc per repo in this version. If two links list the same repo, use the first and show a warning.
- Doc size: no cap in this version. If a doc is over a high limit (suggest 200 KB), skip it with a warning.
