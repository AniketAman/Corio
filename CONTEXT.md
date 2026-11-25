# Code Reviewer

A personal CLI-launched web app that reviews GitHub PRs using Claude Code, presenting diffs and AI analysis in a three-column interface.

## Language

**Preset**:
A named prompt template that controls what Claude focuses on during a review (e.g., finding bugs vs. explaining code).
_Avoid_: Mode, profile, config

**Review (preset)**:
The default preset — balanced analysis that explains changes and surfaces issues, edge cases, and improvements.
_Avoid_: Default mode

**Explain (preset)**:
Teaching-focused preset — why an approach was chosen, how it fits the larger system, key abstractions.
_Avoid_: Learn mode, understand mode

**Security (preset)**:
Narrowly scoped preset focused on OWASP-style concerns: injection, auth bypasses, secrets exposure.
_Avoid_: Audit mode

**Strict (preset)**:
Priority-ordered review with confidence scoring (>=80 threshold), mandatory checks (duplication, migration safety, error handling, plan alignment), and an explicit merge verdict.
_Avoid_: Chirag mode, formal review

**Repo mode**:
Operating mode when CWD is a git repo whose remote matches the PR's repo. Claude gets `Read`, `Glob`, `Grep` tool access for deeper context.
_Avoid_: Local mode, full mode

**Standalone mode**:
Operating mode when CWD does not match the PR's repo. Claude reviews based solely on the diff and PR metadata.
_Avoid_: Remote mode, lite mode

**Session**:
A Claude CLI conversation created by `--resume`. Each review creates one session; chat follow-ups resume it. A new review creates a new session (old one is abandoned).
_Avoid_: Conversation, thread

**Context link**:
A settings entry tying one context doc to the repos it applies to.
_Avoid_: Doc mapping, doc binding

**Context doc**:
The linked `CONTEXT.md` file that gives Claude project language and decisions during a review.
_Avoid_: Knowledge file, notes

**Context edit**:
One proposed exact-text change to a context doc, applied only when checked.
_Avoid_: Doc patch, suggestion

**Focus**:
An after-review call that picks the most important added line ranges of a PR (the real implementation, not declarations or boilerplate) and shows them as highlights in the diff.
_Avoid_: Highlights, key lines

**Summary**:
The default centre view of a PR: header, info rail (merge status, reviews, checks), description and activity timeline. Shown while the AI review runs.
_Avoid_: Overview page, description tab

**Changes**:
The centre view that holds the diff viewer. Picking a file switches to it.
_Avoid_: Diff tab, code tab

**Inbox**:
The list on the empty tab of PRs that wait on the user (needs my review, authored by me, reviewed by me). One click starts a review.
_Avoid_: Queue, dashboard, PR list

## Relationships

- A **Preset** produces exactly one prompt for Claude per review
- A review operates in exactly one mode: **Repo mode** or **Standalone mode**
- A **Session** is created per review and reused for chat follow-ups within that review
- Built-in **Presets** are hardcoded; custom **Presets** are stored in `~/.code-reviewer/settings.json`

## Example dialogue

> **Dev:** "I want to switch from Review to Strict — do I need to re-review?"
> **Domain expert:** "Switching the preset only affects the next review. Click Review again to re-run with Strict."

> **Dev:** "What happens to my chat when I re-review?"
> **Domain expert:** "The session is abandoned. Chat history clears — it's a fresh slate."

## Flagged ambiguities

- "mode" could mean Repo/Standalone mode OR the preset type — resolved: "mode" refers exclusively to repo/standalone detection. The prompt style is a "preset."
