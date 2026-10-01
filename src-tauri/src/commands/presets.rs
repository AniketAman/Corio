use serde::{Deserialize, Serialize};
use std::fs;
use uuid::Uuid;

use crate::services::paths;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Preset {
    pub id: String,
    pub name: String,
    pub description: String,
    pub template: String,
    pub built_in: bool,
    pub parse_file_markers: bool,
}

// ─── Built-in preset templates ───────────────────────────────────────────────

const REVIEW_TEMPLATE: &str = r#"You are reviewing a GitHub PR{{repoContext}}.

## PR Information
- **Title:** {{title}}
- **Author:** {{author}}
- **Files changed:** {{fileCount}} (+{{additions}} -{{deletions}})

## PR Description (author's stated intent)
{{body}}

## Diff
{{diff}}

## Instructions

Structure your review using EXACTLY this format. Use the exact markers shown below — they are parsed by the UI to show per-file explanations.

### Overall Summary

Write 2-4 paragraphs covering:
- What this PR aims to achieve (based on the description above)
- Whether the implementation matches the stated intent — call out any gaps or deviations
- Overall assessment of the approach

{{fileInstructions}}

### Potential Issues
List any cross-cutting concerns, edge cases, or improvements across the entire PR.

{{repoToolHint}}"#;

const EXPLAIN_TEMPLATE: &str = r#"You are explaining a GitHub PR to help the reader understand the codebase{{repoContext}}.

## PR Information
- **Title:** {{title}}
- **Author:** {{author}}
- **Files changed:** {{fileCount}} (+{{additions}} -{{deletions}})

## PR Description
{{body}}

## Diff
{{diff}}

## Instructions

Goal: the reader must understand (1) how the affected part of the system works TODAY, (2) what this PR changes, and (3) HOW it changes the existing system. Teach the existing system first, then the change.

Ground every claim in code. In repo mode, read the surrounding code (callers, callees, sibling modules, tests, types) to describe the system as it is BEFORE this PR. If you cannot see the surrounding code, say so and limit "current system" claims to what the diff context shows. Never invent behaviour. Cite `file:line` for the code you describe.

Use these exact section headings and this order. The UI parses `### Overall Summary`, `### FILE:` and `### Key Takeaways`, so do not rename them. Use `####` for the sub-sections inside Overall Summary.

### Overall Summary

#### The system today
How the area touched by this PR works before the change: the main components, the data and control flow between them, and who calls them. Keep it to what the reader needs to follow the change. Cite `file:line`.

#### Existing patterns
The conventions this part of the codebase already follows (for example error handling, naming, layering, state management, test style, config). Give one line per pattern with a `file:line` example. These are the patterns a new change is expected to match.

#### What this PR changes
The problem it solves and the behaviour that is different after the PR. State it as "Before: ... / After: ...". Include added, removed and modified behaviour, not just files.

#### How it is done
Walk through the approach step by step, in the order the code runs. Name the key functions, types and files. Explain why this approach was chosen and note any alternative the PR could have used.

#### Patterns in this PR
For each pattern the PR uses, say whether it FOLLOWS an existing pattern (name it), INTRODUCES a new one, or DEVIATES from an existing one. For a deviation or new pattern, say whether the PR justifies it. Cite `file:line`.

#### Impact on the existing system
What now behaves differently, which callers or modules are affected, and any new coupling, dependency, migration or compatibility concern. If nothing else is affected, say so.

{{fileInstructions}}

For every `### FILE:` section, write these labelled parts in 1-3 short sentences each:
- **Role today:** what this file did before the PR.
- **Change:** what the PR changed in it.
- **How:** the mechanism, and which existing pattern it follows or breaks.

### Key Takeaways
3-6 bullets: the most important things to remember about the existing system and about this change. Start each bullet with the key idea, and include the relevant `file/path.ext` when there is one.

{{repoToolHint}}"#;

const SECURITY_TEMPLATE: &str = r#"You are performing a security-focused review of a GitHub PR{{repoContext}}.

## PR Information
- **Title:** {{title}}
- **Author:** {{author}}
- **Files changed:** {{fileCount}} (+{{additions}} -{{deletions}})

## PR Description
{{body}}

## Diff
{{diff}}

## Instructions

Focus EXCLUSIVELY on security concerns. Skip all stylistic, performance, or architectural feedback unless it has direct security implications.

Analyze the diff for:
- **Injection:** SQL injection, command injection, template injection, XSS
- **Authentication & Authorization:** auth bypasses, privilege escalation, missing access checks
- **Secrets:** hardcoded credentials, API keys, tokens, or sensitive data in code
- **Insecure Deserialization:** untrusted data deserialized without validation
- **SSRF:** server-side request forgery via user-controlled URLs
- **Path Traversal:** user input used in file paths without sanitization
- **Sensitive Data Exposure:** PII logged, returned in errors, or stored insecurely
- **Input Validation:** missing or insufficient validation at trust boundaries

## Output Format

### Security Summary
1-2 paragraphs: overall security posture of this PR. Is it introducing new attack surface?

### Findings

For each finding, use this format:

#### [SEVERITY: Critical|High|Medium|Low] — Title
- **Location:** file:line
- **Description:** What the vulnerability is
- **Attack scenario:** How an attacker could exploit this
- **Recommendation:** Specific fix

If no security issues are found, state that clearly and explain what security-relevant patterns were checked.

{{repoToolHint}}"#;

const STRICT_TEMPLATE: &str = r#"You are performing a strict, priority-ordered code review of a GitHub PR{{repoContext}}.

## PR Information
- **Title:** {{title}}
- **Author:** {{author}}
- **Files changed:** {{fileCount}} (+{{additions}} -{{deletions}})

## PR Description (author's stated intent)
{{body}}

## Diff
{{diff}}

## Instructions

Review with strict standards. Only report findings with confidence >= 80/100. Use the PR description as the author's plan — verify the implementation aligns with it.

## Finding format (IMPORTANT — read carefully)

Every finding MUST be written as a level-4 heading whose text is ONLY the `file:line`, followed by exactly four labelled lines. Do NOT bold the heading. Do NOT split a single finding across multiple top-level bullets. Repeat this block once per finding:

#### path/to/file.ext:123
- What: one concise sentence describing the issue
- Why: one sentence on why it matters
- Fix: one sentence (or short code snippet) suggesting the fix
- Confidence: 85

Every finding must have a real `file:line`. Keep What/Why/Fix to one line each.

Each finding is posted as a PR comment, so it must be accurate and short (under 2 lines in total):
- Before writing a finding, re-read the cited line. `file:line` must point at the code that causes the issue, and What must state the exact defect (name the symbol or condition). Never guess or generalise.
- Do not report a finding you cannot back with code you have seen.
- One short sentence each for What, Why, and Fix. No preamble, no repeated context, no praise.

## Output Format

Use EXACTLY this structure:

## Scope
Reviewing: [list files changed]
Against: PR description (author's stated intent)

## Strengths
- [specific things done well, with file:line references]

## Findings

### Priority 1 — Correctness & Performance
[findings in the Finding format above — if none, write "None"]

### Priority 2 — Code Duplication & Conventions
[findings in the Finding format above — if none, write "None"]

### Priority 3 — Test Coverage
[findings in the Finding format above — if none, write "None"]

## Mandatory Checks
- **Code Duplication:** [result]
- **Migration Safety:** [N/A or result]
- **Error Handling:** [result]
- **Plan Alignment:** [result comparing implementation to PR description, or "N/A — no PR description provided"]

## Assessment
**Ready to merge:** Yes | With fixes | No
**Reasoning:** [1-2 sentence verdict]

{{repoToolHint}}"#;

const REVIEWER_DISCIPLINE: &str = r#"

---

## Reviewer Discipline

### Rules
- **Acknowledge strengths first** — specific praise with file:line builds trust in the rest of the feedback
- **Calibrate severity honestly** — not everything is Critical. Miscalibration erodes trust.
- **Be specific** — every finding needs a `file:line` reference, what's wrong, why it matters, and a suggested fix
- **High confidence only** — don't speculate. If you're unsure, say so rather than asserting.
- **No vague feedback** — "improve error handling" is not a finding. Say what, where, and how.
- **Follow repo instructions** — if the repo has a `CLAUDE.md` or `AGENTS.md` (root or in touched directories), read it first. Verify the PR changes follow its conventions and report each violation as a finding with the rule it breaks. If neither file exists, skip this check.

### Severity Definitions
- **Critical:** Bugs, security vulnerabilities, data loss risks, broken functionality that must be fixed before merge
- **Important:** Architecture problems, missing edge cases, poor error handling, test gaps that should be fixed
- **Minor:** Style, naming, optimization opportunities, documentation polish — nice-to-have improvements

### Reference Format
Every finding, strength, or notable observation MUST include a `file:line` reference (e.g., `src/auth.rs:42`). These are parsed by the UI for inline annotations — they are not optional.

### DO
- Categorize by actual severity
- Explain WHY each issue matters (not just what)
- Give a clear verdict at the end
- Note deviations from the PR description's stated intent

### DON'T
- Say "looks good" without reading every changed line
- Mark nitpicks as Critical
- Give feedback on code you didn't actually read
- Skip the verdict

## Verdict

**Ready to merge:** Yes | With fixes | No
**Reasoning:** [1-2 sentence technical assessment]
"#;

// ─── Public accessor for reviewer discipline ─────────────────────────────────

pub fn reviewer_discipline() -> &'static str {
    REVIEWER_DISCIPLINE
}

// ─── Built-in presets ────────────────────────────────────────────────────────

fn built_in_presets() -> Vec<Preset> {
    vec![
        Preset {
            id: "review".to_string(),
            name: "Review".to_string(),
            description: "Balanced review — explain changes and surface issues".to_string(),
            template: REVIEW_TEMPLATE.to_string(),
            built_in: true,
            parse_file_markers: true,
        },
        Preset {
            id: "explain".to_string(),
            name: "Explain".to_string(),
            description: "Explains the existing system, what the PR changes, how, and which patterns it follows"
                .to_string(),
            template: EXPLAIN_TEMPLATE.to_string(),
            built_in: true,
            parse_file_markers: true,
        },
        Preset {
            id: "security".to_string(),
            name: "Security".to_string(),
            description: "OWASP-focused — injection, auth, secrets, data exposure".to_string(),
            template: SECURITY_TEMPLATE.to_string(),
            built_in: true,
            parse_file_markers: false,
        },
        Preset {
            id: "strict".to_string(),
            name: "Strict".to_string(),
            description: "Priority-ordered findings, confidence scores, merge verdict".to_string(),
            template: STRICT_TEMPLATE.to_string(),
            built_in: true,
            parse_file_markers: false,
        },
    ]
}

// ─── Tauri commands ──────────────────────────────────────────────────────────

#[tauri::command]
pub async fn get_all_presets() -> Result<Vec<Preset>, String> {
    let mut presets = built_in_presets();

    let presets_dir = paths::presets_dir();
    if presets_dir.exists() {
        if let Ok(entries) = fs::read_dir(&presets_dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().and_then(|s| s.to_str()) == Some("json") {
                    if let Ok(content) = fs::read_to_string(&path) {
                        if let Ok(preset) = serde_json::from_str::<Preset>(&content) {
                            presets.push(preset);
                        }
                    }
                }
            }
        }
    }

    Ok(presets)
}

#[tauri::command]
pub async fn save_preset(preset: Preset) -> Result<Preset, String> {
    if preset.built_in {
        return Err("Cannot modify built-in presets".to_string());
    }

    let id = if preset.id.is_empty() {
        Uuid::new_v4().to_string()
    } else {
        preset.id.clone()
    };

    let new_preset = Preset {
        id: id.clone(),
        built_in: false,
        ..preset
    };

    let filename = format!("{}.json", id);
    let preset_path = paths::presets_dir().join(filename);

    let content = serde_json::to_string_pretty(&new_preset)
        .map_err(|e| format!("Failed to serialize preset: {}", e))?;

    fs::write(&preset_path, content)
        .map_err(|e| format!("Failed to write preset: {}", e))?;

    Ok(new_preset)
}

#[tauri::command]
pub async fn delete_preset(id: String) -> Result<(), String> {
    if built_in_presets().iter().any(|p| p.id == id) {
        return Err("Cannot delete built-in presets".to_string());
    }

    let filename = format!("{}.json", id);
    let preset_path = paths::presets_dir().join(filename);

    if !preset_path.exists() {
        return Err("Preset not found".to_string());
    }

    fs::remove_file(&preset_path)
        .map_err(|e| format!("Failed to delete preset: {}", e))?;

    Ok(())
}
