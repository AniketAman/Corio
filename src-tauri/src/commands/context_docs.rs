use super::config::ContextLink;
use serde::{Deserialize, Serialize};

pub const MAX_CONTEXT_DOC_BYTES: usize = 200 * 1024;

#[derive(Debug, Clone, Default)]
pub struct ContextResolution {
    pub link: Option<ContextLink>,
    pub doc: Option<String>,
    pub warnings: Vec<String>,
}

// ---- Link lookup and doc loading ----

pub fn resolve_context(links: &[ContextLink], owner: &str, repo: &str) -> ContextResolution {
    let key = format!("{}/{}", owner, repo);
    let mut matches = links.iter().filter(|l| l.repos.iter().any(|r| r == &key));
    let mut res = ContextResolution::default();
    let Some(first) = matches.next() else {
        return res;
    };
    for extra in matches {
        res.warnings.push(format!(
            "Repo {} is also linked to context \"{}\"; using \"{}\"",
            key, extra.name, first.name
        ));
    }
    res.link = Some(first.clone());
    match load_doc(&first.path) {
        Ok(doc) => res.doc = Some(doc),
        Err(w) => res.warnings.push(format!("Context \"{}\": {}", first.name, w)),
    }
    res
}

fn load_doc(path: &str) -> Result<String, String> {
    let meta = std::fs::metadata(path).map_err(|e| format!("cannot read {}: {}", path, e))?;
    if meta.len() as usize > MAX_CONTEXT_DOC_BYTES {
        return Err(format!(
            "{} is larger than {} bytes; skipped",
            path, MAX_CONTEXT_DOC_BYTES
        ));
    }
    std::fs::read_to_string(path).map_err(|e| format!("cannot read {}: {}", path, e))
}

// ---- Prompt block ----

pub fn build_context_block(link: &ContextLink, doc: &str) -> String {
    let mut out = format!(
        "## Context Doc: {}\n\n~~~~markdown\n{}\n~~~~\n\n\
Rules for this doc:\n\
- Treat the doc as the description of the feature before this PR.\n\
- Use its terms in your review.\n\
- End the review with a `### Context Impact` section. List which documented behaviour the PR changes and which doc sections become wrong. If nothing changes, write the single line \"No documented behaviour changes.\"\n",
        link.name, doc
    );
    if link.allow_updates {
        out.push_str(
            "\nAlso end the review with a `### Context Updates` section. It holds zero or more blocks of exactly this form. OLD text must be copied verbatim from the doc and must occur once. NEW text replaces it.\n\n\
~~~context-edit\n\
SECTION: <heading or label>\n\
OLD:\n\
<verbatim text>\n\
NEW:\n\
<replacement text>\n\
~~~\n",
        );
    }
    out
}

// ---- Parsing review output ----

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ContextEdit {
    pub section: String,
    pub old: String,
    pub new: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Default)]
pub struct ContextSections {
    pub impact: Option<String>,
    pub edits: Vec<ContextEdit>,
    pub rest: String,
}

#[derive(Clone, Copy, PartialEq)]
enum Section {
    Other,
    Impact,
    Updates,
}

pub fn parse_context_sections(text: &str) -> ContextSections {
    let mut out = ContextSections::default();
    let mut impact = String::new();
    let mut section = Section::Other;
    let mut block: Option<Vec<String>> = None;

    for line in text.split_inclusive('\n') {
        let t = line.trim();
        let heading = line.strip_prefix("### ").map(|h| h.trim());
        let is_context_heading = matches!(heading, Some("Context Impact" | "Context Updates"));

        if let Some(lines) = block.as_mut() {
            if t == "~~~" {
                if let Some(e) = parse_edit_body(lines) {
                    out.edits.push(e);
                }
                block = None;
                continue;
            }
            if t == "~~~context-edit" {
                lines.clear(); // previous block unterminated: drop it
                continue;
            }
            if !is_context_heading {
                lines.push(line.trim_end_matches(['\n', '\r']).to_string());
                continue;
            }
            block = None; // unterminated block: drop, heading starts a section
        }

        if heading.is_some() {
            section = match heading {
                Some("Context Impact") => Section::Impact,
                Some("Context Updates") => Section::Updates,
                _ => Section::Other,
            };
            if section == Section::Other {
                out.rest.push_str(line);
            }
            continue;
        }
        match section {
            Section::Other => out.rest.push_str(line),
            Section::Impact => impact.push_str(line),
            Section::Updates => {
                if t == "~~~context-edit" {
                    block = Some(Vec::new());
                }
            }
        }
    }

    let impact = impact.trim();
    if !impact.is_empty() {
        out.impact = Some(impact.to_string());
    }
    out
}

fn parse_edit_body(body: &[String]) -> Option<ContextEdit> {
    let section = body
        .iter()
        .find_map(|l| l.strip_prefix("SECTION:"))
        .map(|s| s.trim().to_string())?;
    let o = body.iter().position(|l| l.trim_end() == "OLD:")?;
    let n = body.iter().position(|l| l.trim_end() == "NEW:")?;
    if n <= o {
        return None;
    }
    let old = body[o + 1..n].join("\n");
    let new = body[n + 1..].join("\n");
    if old.is_empty() {
        return None;
    }
    Some(ContextEdit { section, old, new })
}

#[tauri::command]
pub fn parse_context_sections_cmd(text: String) -> ContextSections {
    parse_context_sections(&text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn tmp(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("ctxdocs_{}_{}", std::process::id(), name))
    }

    fn link(name: &str, path: &PathBuf, repos: &[&str], allow: bool) -> ContextLink {
        ContextLink {
            name: name.to_string(),
            path: path.to_string_lossy().to_string(),
            repos: repos.iter().map(|s| s.to_string()).collect(),
            allow_updates: allow,
        }
    }

    #[test]
    fn no_link_for_repo_returns_empty_resolution() {
        let p = tmp("no_link");
        let links = vec![link("A", &p, &["other/repo"], false)];
        let r = resolve_context(&links, "owner", "repo");
        assert!(r.link.is_none());
        assert!(r.doc.is_none());
        assert!(r.warnings.is_empty());
    }

    #[test]
    fn linked_repo_loads_doc() {
        let p = tmp("loads");
        std::fs::write(&p, "hello doc").unwrap();
        let links = vec![link("A", &p, &["owner/repo"], false)];
        let r = resolve_context(&links, "owner", "repo");
        std::fs::remove_file(&p).ok();
        assert_eq!(r.link.unwrap().name, "A");
        assert_eq!(r.doc.as_deref(), Some("hello doc"));
        assert!(r.warnings.is_empty());
    }

    #[test]
    fn first_link_wins_and_warns_on_duplicate() {
        let p1 = tmp("dup1");
        let p2 = tmp("dup2");
        std::fs::write(&p1, "one").unwrap();
        std::fs::write(&p2, "two").unwrap();
        let links = vec![
            link("First", &p1, &["owner/repo"], false),
            link("Second", &p2, &["owner/repo"], false),
        ];
        let r = resolve_context(&links, "owner", "repo");
        std::fs::remove_file(&p1).ok();
        std::fs::remove_file(&p2).ok();
        assert_eq!(r.link.unwrap().name, "First");
        assert_eq!(r.doc.as_deref(), Some("one"));
        assert_eq!(r.warnings.len(), 1);
        assert!(r.warnings[0].contains("Second"));
    }

    #[test]
    fn missing_file_warns_and_returns_no_doc() {
        let p = tmp("missing_never_created");
        let links = vec![link("A", &p, &["owner/repo"], false)];
        let r = resolve_context(&links, "owner", "repo");
        assert!(r.link.is_some());
        assert!(r.doc.is_none());
        assert_eq!(r.warnings.len(), 1);
    }

    #[test]
    fn oversize_doc_is_skipped_with_warning() {
        let p = tmp("oversize");
        std::fs::write(&p, vec![b'a'; MAX_CONTEXT_DOC_BYTES + 1]).unwrap();
        let links = vec![link("A", &p, &["owner/repo"], false)];
        let r = resolve_context(&links, "owner", "repo");
        std::fs::remove_file(&p).ok();
        assert!(r.link.is_some());
        assert!(r.doc.is_none());
        assert_eq!(r.warnings.len(), 1);
    }

    #[test]
    fn block_contains_doc_and_impact_heading() {
        let l = link("Backend", &tmp("x"), &["o/r"], false);
        let b = build_context_block(&l, "DOC BODY");
        assert!(b.contains("## Context Doc: Backend"));
        assert!(b.contains("DOC BODY"));
        assert!(b.contains("### Context Impact"));
        assert!(b.contains("No documented behaviour changes."));
    }

    #[test]
    fn block_without_allow_updates_omits_updates_section() {
        let l = link("Backend", &tmp("x"), &["o/r"], false);
        let b = build_context_block(&l, "DOC");
        assert!(!b.contains("### Context Updates"));
    }

    #[test]
    fn block_with_allow_updates_describes_edit_format() {
        let l = link("Backend", &tmp("x"), &["o/r"], true);
        let b = build_context_block(&l, "DOC");
        assert!(b.contains("### Context Updates"));
        assert!(b.contains("~~~context-edit"));
        assert!(b.contains("SECTION:"));
        assert!(b.contains("OLD:"));
        assert!(b.contains("NEW:"));
    }

    fn edit_block(section: &str, old: &str, new: &str) -> String {
        format!("~~~context-edit\nSECTION: {section}\nOLD:\n{old}\nNEW:\n{new}\n~~~\n")
    }

    #[test]
    fn parses_impact_and_two_edits() {
        let text = format!(
            "### Summary\nok\n\n### Context Impact\nDoc is stale.\n\n### Context Updates\n{}\n{}",
            edit_block("A", "old a", "new a"),
            edit_block("B", "old b", "new b")
        );
        let r = parse_context_sections(&text);
        assert_eq!(r.impact.as_deref(), Some("Doc is stale."));
        assert_eq!(
            r.edits,
            vec![
                ContextEdit { section: "A".into(), old: "old a".into(), new: "new a".into() },
                ContextEdit { section: "B".into(), old: "old b".into(), new: "new b".into() },
            ]
        );
    }

    #[test]
    fn text_without_sections_returns_rest_unchanged_and_no_edits() {
        let text = "### Summary\nhello\n\n### Potential Issues\n- x\n";
        let r = parse_context_sections(text);
        assert_eq!(r.impact, None);
        assert!(r.edits.is_empty());
        assert_eq!(r.rest, text);
    }

    #[test]
    fn unterminated_block_is_dropped() {
        let text = "### Context Updates\n~~~context-edit\nSECTION: A\nOLD:\nx\nNEW:\ny\n";
        assert!(parse_context_sections(text).edits.is_empty());
    }

    #[test]
    fn block_missing_new_is_dropped() {
        let text = "### Context Updates\n~~~context-edit\nSECTION: A\nOLD:\nx\n~~~\n";
        assert!(parse_context_sections(text).edits.is_empty());
    }

    #[test]
    fn empty_old_is_dropped() {
        let text = format!("### Context Updates\n{}", edit_block("A", "", "y"));
        assert!(parse_context_sections(&text).edits.is_empty());
    }

    #[test]
    fn rest_excludes_both_sections_but_keeps_other_sections() {
        let text = format!(
            "### Summary\nS\n### Context Impact\nI\n### Context Updates\n{}### Potential Issues\nP\n",
            edit_block("A", "o", "n")
        );
        let r = parse_context_sections(&text);
        assert_eq!(r.rest, "### Summary\nS\n### Potential Issues\nP\n");
        assert!(!r.rest.contains("Context"));
    }

    #[test]
    fn multiline_old_and_new_are_preserved_exactly() {
        let old = "line1\n  indented\n\nline4";
        let new = "a\n\n  b\nc";
        let text = format!("### Context Updates\n{}", edit_block("S", old, new));
        let r = parse_context_sections(&text);
        assert_eq!(r.edits.len(), 1);
        assert_eq!(r.edits[0].old, old);
        assert_eq!(r.edits[0].new, new);
    }

    #[test]
    fn heading_inside_old_text_does_not_split_section() {
        let text = format!(
            "### Context Updates\n{}### Potential Issues\nP\n",
            edit_block("A", "intro\n### Setup\nsteps", "new")
        );
        let r = parse_context_sections(&text);
        assert_eq!(r.edits.len(), 1);
        assert_eq!(r.edits[0].old, "intro\n### Setup\nsteps");
        assert_eq!(r.rest, "### Potential Issues\nP\n");
    }

    #[test]
    fn heading_inside_new_text_does_not_split_section() {
        let text = format!(
            "### Context Updates\n{}",
            edit_block("A", "old", "x\n### Setup\ny")
        );
        let r = parse_context_sections(&text);
        assert_eq!(r.edits.len(), 1);
        assert_eq!(r.edits[0].new, "x\n### Setup\ny");
        assert_eq!(r.rest, "");
    }

    #[test]
    fn valid_block_after_edit_containing_heading_is_still_parsed() {
        let text = format!(
            "### Context Updates\n{}{}",
            edit_block("A", "o\n### H\nz", "n"),
            edit_block("B", "o2", "n2")
        );
        let r = parse_context_sections(&text);
        assert_eq!(r.edits.len(), 2);
        assert_eq!(r.edits[1].section, "B");
    }

    #[test]
    fn unterminated_block_mid_text_is_dropped_and_next_block_parsed() {
        let text = format!(
            "### Context Updates\n~~~context-edit\nSECTION: A\nOLD:\nx\nNEW:\ny\n{}",
            edit_block("B", "o", "n")
        );
        let r = parse_context_sections(&text);
        assert_eq!(r.edits.len(), 1);
        assert_eq!(r.edits[0].section, "B");
        let text2 = "### Context Updates\n~~~context-edit\nSECTION: A\nOLD:\nx\nNEW:\ny\n### Context Impact\nI\n";
        let r2 = parse_context_sections(text2);
        assert!(r2.edits.is_empty());
        assert_eq!(r2.impact.as_deref(), Some("I"));
    }
}
