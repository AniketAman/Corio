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
    let mut matches = links.iter().filter(|l| l.repos.iter().any(|r| r.eq_ignore_ascii_case(&key)));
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

fn expand_home_with(path: &str, home: Option<&str>) -> std::path::PathBuf {
    if let Some(h) = home {
        if path == "~" {
            return std::path::PathBuf::from(h);
        }
        if let Some(rest) = path.strip_prefix("~/") {
            return std::path::Path::new(h).join(rest);
        }
    }
    std::path::PathBuf::from(path)
}

/// Expand a leading `~` or `~/` using HOME. Other paths are unchanged.
fn expand_home(path: &str) -> std::path::PathBuf {
    expand_home_with(path, std::env::var("HOME").ok().as_deref())
}

fn load_doc(path: &str) -> Result<String, String> {
    let expanded = expand_home(path);
    let path = expanded.to_string_lossy().to_string();
    let path = path.as_str();
    let meta = std::fs::metadata(path).map_err(|e| format!("cannot read {}: {}", path, e))?;
    if meta.len() as usize > MAX_CONTEXT_DOC_BYTES {
        return Err(format!(
            "{} is larger than {} bytes; skipped",
            path, MAX_CONTEXT_DOC_BYTES
        ));
    }
    std::fs::read_to_string(path).map_err(|e| format!("cannot read {}: {}", path, e))
}

// ---- Link info for the UI ----

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ContextLinkInfo {
    pub link_name: Option<String>,
    pub allow_updates: bool,
    pub warnings: Vec<String>,
}

pub fn link_info(res: &ContextResolution) -> ContextLinkInfo {
    ContextLinkInfo {
        link_name: res.link.as_ref().map(|l| l.name.clone()),
        allow_updates: res.link.as_ref().is_some_and(|l| l.allow_updates),
        warnings: res.warnings.clone(),
    }
}

#[tauri::command]
pub async fn resolve_context_link(owner: String, repo: String) -> Result<ContextLinkInfo, String> {
    let config = super::config::load_config().await?;
    Ok(link_info(&resolve_context(&config.context_links, &owner, &repo)))
}

// ---- Prompt block ----

/// Tilde fence longer than any run of `~` at the start of a doc line (min 4).
fn doc_fence(doc: &str) -> String {
    let longest = doc
        .lines()
        .map(|l| l.trim_start().bytes().take_while(|b| *b == b'~').count())
        .max()
        .unwrap_or(0);
    "~".repeat((longest + 1).max(4))
}

pub fn build_context_block(link: &ContextLink, doc: &str) -> String {
    let fence = doc_fence(doc);
    let mut out = format!(
        "## Context Doc: {}\n\n{}markdown\n{}\n{}\n\n\
Rules for this doc:\n\
- Treat the doc as the description of the feature before this PR.\n\
- Use its terms in your review.\n\
- Add a `### Context Impact` section just before the final verdict or summary section, if you write one; otherwise at the end. List which documented behaviour the PR changes and which doc sections become wrong. If nothing changes, write the single line \"No documented behaviour changes.\"\n",
        link.name, fence, doc, fence
    );
    if link.allow_updates {
        out.push_str(
            "\nAlso add a `### Context Updates` section right after the Context Impact section, before the final verdict or summary section. It holds zero or more blocks of exactly this form. OLD text must be copied verbatim from the doc and must occur once. NEW text replaces it.\n\n\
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

fn is_level_1_to_3_heading(line: &str) -> bool {
    let hashes = line.bytes().take_while(|b| *b == b'#').count();
    (1..=3).contains(&hashes) && line.as_bytes().get(hashes) == Some(&b' ')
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
        // A level 1-3 heading or a horizontal rule ends a context section.
        if section != Section::Other && (is_level_1_to_3_heading(line) || t == "---") {
            section = Section::Other;
            out.rest.push_str(line);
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

// ---- Applying edits ----

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum EditStatus {
    Applied,
    AlreadyApplied,
    NotFound,
    Ambiguous,
    Empty,
}

#[derive(Debug, Clone, Serialize)]
pub struct EditResult {
    pub section: String,
    pub status: EditStatus,
}

/// Apply edits in order to the evolving text. An edit applies only when `old`
/// is non-empty and occurs exactly once (exact bytes, no normalisation).
pub fn apply_edits_to_text(doc: &str, edits: &[ContextEdit]) -> (String, Vec<EditResult>) {
    let mut text = doc.to_string();
    let mut results = Vec::with_capacity(edits.len());
    for e in edits {
        let status = if e.old.is_empty() {
            EditStatus::Empty
        } else if e.new.contains(e.old.as_str()) && text.contains(e.new.as_str()) {
            EditStatus::AlreadyApplied
        } else {
            match text.find(e.old.as_str()) {
                None => EditStatus::NotFound,
                Some(idx) => {
                    // Count overlapping occurrences: search again from the next char boundary.
                    let step = text[idx..].chars().next().map_or(1, |c| c.len_utf8());
                    if text[idx + step..].contains(e.old.as_str()) {
                        EditStatus::Ambiguous
                    } else {
                        text.replace_range(idx..idx + e.old.len(), &e.new);
                        EditStatus::Applied
                    }
                }
            }
        };
        results.push(EditResult { section: e.section.clone(), status });
    }
    (text, results)
}

/// Write `content` to `target` via a temp file in the same directory, keeping
/// the original permissions, then rename over `target`. Temp file removed on failure.
fn atomic_write(target: &std::path::Path, content: &str) -> Result<(), String> {
    use std::io::Write;
    let dir = target.parent().ok_or("doc path has no parent directory")?;
    let fname = target
        .file_name()
        .ok_or("doc path has no file name")?
        .to_string_lossy()
        .to_string();
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let tmp = dir.join(format!(".{}.{}.{}.tmp", fname, std::process::id(), nanos));

    let result = (|| -> Result<(), String> {
        let perms = std::fs::metadata(target)
            .map_err(|e| format!("cannot stat doc: {}", e))?
            .permissions();
        let mut opts = std::fs::OpenOptions::new();
        opts.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
            opts.mode(perms.mode());
        }
        let mut f = opts
            .open(&tmp)
            .map_err(|e| format!("cannot create temp file: {}", e))?;
        f.write_all(content.as_bytes())
            .map_err(|e| format!("cannot write temp file: {}", e))?;
        f.sync_all().map_err(|e| format!("cannot sync temp file: {}", e))?;
        drop(f);
        std::fs::set_permissions(&tmp, perms)
            .map_err(|e| format!("cannot set permissions: {}", e))?;
        std::fs::rename(&tmp, target).map_err(|e| format!("cannot replace doc: {}", e))
    })();

    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result
}

/// Apply edits to the doc of the link named `link_name`. The only path ever
/// written is that link's configured path, and only when `allow_updates` is set.
pub fn apply_edits_to_link(
    links: &[ContextLink],
    link_name: &str,
    edits: &[ContextEdit],
) -> Result<Vec<EditResult>, String> {
    let link = links
        .iter()
        .find(|l| l.name == link_name)
        .ok_or_else(|| format!("Unknown context link \"{}\"", link_name))?;
    if !link.allow_updates {
        return Err(format!("Context \"{}\" does not allow updates", link.name));
    }
    // Resolve symlinks so rename replaces the real file, not the link.
    let real = std::fs::canonicalize(expand_home(&link.path))
        .map_err(|e| format!("cannot resolve {}: {}", link.path, e))?;
    let real_str = real.to_string_lossy().to_string();
    let doc = load_doc(&real_str)?;
    let (new_text, results) = apply_edits_to_text(&doc, edits);
    if results.iter().any(|r| r.status == EditStatus::Applied) {
        atomic_write(&real, &new_text)?;
    }
    Ok(results)
}

#[tauri::command]
pub async fn apply_context_edits(
    link_name: String,
    edits: Vec<ContextEdit>,
) -> Result<Vec<EditResult>, String> {
    let config = super::config::load_config().await?;
    apply_edits_to_link(&config.context_links, &link_name, &edits)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn tmp(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("ctxdocs_{}_{}", std::process::id(), name))
    }

    #[test]
    fn link_info_reports_name_and_flag() {
        let p = tmp("info_missing.md");
        let res = resolve_context(&[link("Docs", &p, &["o/r"], true)], "o", "r");
        let info = link_info(&res);
        assert_eq!(info.link_name.as_deref(), Some("Docs"));
        assert!(info.allow_updates);
        assert!(!info.warnings.is_empty());
        let none = link_info(&resolve_context(&[], "o", "r"));
        assert_eq!(none.link_name, None);
        assert!(!none.allow_updates);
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

    // ---- apply edits ----

    fn edit(old: &str, new: &str) -> ContextEdit {
        ContextEdit { section: "S".into(), old: old.into(), new: new.into() }
    }

    #[test]
    fn applies_single_unique_edit() {
        let (out, res) = apply_edits_to_text("a foo b", &[edit("foo", "bar")]);
        assert_eq!(out, "a bar b");
        assert_eq!(res[0].status, EditStatus::Applied);
    }

    #[test]
    fn zero_matches_is_not_found_and_text_unchanged() {
        let (out, res) = apply_edits_to_text("a foo b", &[edit("zzz", "bar")]);
        assert_eq!(out, "a foo b");
        assert_eq!(res[0].status, EditStatus::NotFound);
    }

    #[test]
    fn multiple_matches_is_ambiguous_and_text_unchanged() {
        let (out, res) = apply_edits_to_text("foo foo", &[edit("foo", "bar")]);
        assert_eq!(out, "foo foo");
        assert_eq!(res[0].status, EditStatus::Ambiguous);
    }

    #[test]
    fn empty_old_is_rejected() {
        let (out, res) = apply_edits_to_text("abc", &[edit("", "x")]);
        assert_eq!(out, "abc");
        assert_eq!(res[0].status, EditStatus::Empty);
    }

    #[test]
    fn partial_success_applies_only_valid_edits() {
        let edits = [edit("one", "1"), edit("missing", "x"), edit("two", "2")];
        let (out, res) = apply_edits_to_text("one two", &edits);
        assert_eq!(out, "1 2");
        let st: Vec<_> = res.iter().map(|r| r.status.clone()).collect();
        assert_eq!(st, vec![EditStatus::Applied, EditStatus::NotFound, EditStatus::Applied]);
    }

    #[test]
    fn crlf_doc_with_lf_old_text_is_not_found() {
        let (out, res) = apply_edits_to_text("a\r\nb\r\n", &[edit("a\nb", "x")]);
        assert_eq!(out, "a\r\nb\r\n");
        assert_eq!(res[0].status, EditStatus::NotFound);
    }

    #[test]
    fn unknown_link_name_errors() {
        let p = tmp("unknown_link");
        std::fs::write(&p, "foo").unwrap();
        let links = vec![link("A", &p, &[], true)];
        let r = apply_edits_to_link(&links, "B", &[edit("foo", "bar")]);
        assert!(r.is_err());
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "foo");
        std::fs::remove_file(&p).ok();
    }

    #[test]
    fn allow_updates_false_errors_and_file_untouched() {
        let p = tmp("no_updates");
        std::fs::write(&p, "foo").unwrap();
        let links = vec![link("A", &p, &[], false)];
        let r = apply_edits_to_link(&links, "A", &[edit("foo", "bar")]);
        assert!(r.is_err());
        assert_eq!(std::fs::read(&p).unwrap(), b"foo");
        std::fs::remove_file(&p).ok();
    }

    #[test]
    fn file_unchanged_when_no_edit_applied() {
        let p = tmp("no_apply");
        std::fs::write(&p, "foo").unwrap();
        let before = std::fs::metadata(&p).unwrap().modified().unwrap();
        let links = vec![link("A", &p, &[], true)];
        let r = apply_edits_to_link(&links, "A", &[edit("zzz", "bar")]).unwrap();
        assert_eq!(r[0].status, EditStatus::NotFound);
        assert_eq!(std::fs::read(&p).unwrap(), b"foo");
        assert_eq!(std::fs::metadata(&p).unwrap().modified().unwrap(), before);
        std::fs::remove_file(&p).ok();
    }

    #[test]
    fn successful_apply_writes_file() {
        let p = tmp("success");
        std::fs::write(&p, "foo").unwrap();
        let links = vec![link("A", &p, &[], true)];
        let r = apply_edits_to_link(&links, "A", &[edit("foo", "bar")]).unwrap();
        assert_eq!(r[0].status, EditStatus::Applied);
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "bar");
        // no temp files left behind
        let dir = p.parent().unwrap();
        let stem = p.file_name().unwrap().to_string_lossy().to_string();
        let leftovers = std::fs::read_dir(dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| {
                let n = e.file_name().to_string_lossy().to_string();
                n.starts_with(&format!(".{}", stem)) && n.ends_with(".tmp")
            })
            .count();
        assert_eq!(leftovers, 0);
        std::fs::remove_file(&p).ok();
    }

    #[test]
    fn duplicate_link_names_use_first() {
        let p1 = tmp("apply_dup1");
        let p2 = tmp("apply_dup2");
        std::fs::write(&p1, "foo").unwrap();
        std::fs::write(&p2, "foo").unwrap();
        let links = vec![link("A", &p1, &[], true), link("A", &p2, &[], true)];
        apply_edits_to_link(&links, "A", &[edit("foo", "bar")]).unwrap();
        assert_eq!(std::fs::read_to_string(&p1).unwrap(), "bar");
        assert_eq!(std::fs::read_to_string(&p2).unwrap(), "foo");
        std::fs::remove_file(&p1).ok();
        std::fs::remove_file(&p2).ok();
    }

    #[test]
    fn overlapping_match_is_ambiguous() {
        let (out, res) = apply_edits_to_text("aaa", &[edit("aa", "b")]);
        assert_eq!(out, "aaa");
        assert_eq!(res[0].status, EditStatus::Ambiguous);
    }

    #[test]
    fn overlapping_match_multibyte_is_ambiguous() {
        let (out, res) = apply_edits_to_text("ééé", &[edit("éé", "b")]);
        assert_eq!(out, "ééé");
        assert_eq!(res[0].status, EditStatus::Ambiguous);
        let (out2, res2) = apply_edits_to_text("éé", &[edit("éé", "b")]);
        assert_eq!(out2, "b");
        assert_eq!(res2[0].status, EditStatus::Applied);
    }

    #[test]
    fn expand_home_replaces_leading_tilde() {
        assert_eq!(expand_home_with("~/a/b.md", Some("/h")), PathBuf::from("/h/a/b.md"));
        assert_eq!(expand_home_with("~", Some("/h")), PathBuf::from("/h"));
    }

    #[test]
    fn expand_home_leaves_other_paths_unchanged() {
        assert_eq!(expand_home_with("/x/~/y", Some("/h")), PathBuf::from("/x/~/y"));
        assert_eq!(expand_home_with("~user/y", Some("/h")), PathBuf::from("~user/y"));
        assert_eq!(expand_home_with("~/a", None), PathBuf::from("~/a"));
    }

    #[test]
    fn resolve_context_loads_doc_through_tilde_path() {
        // Uses real HOME read-only: place doc under HOME-relative path.
        let Some(home) = std::env::var_os("HOME") else { return };
        let dir = PathBuf::from(&home).join(format!(".ctxdocs_tilde_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("d.md"), "tilde doc").unwrap();
        let tilde = format!("~/.ctxdocs_tilde_{}/d.md", std::process::id());
        let links = vec![ContextLink {
            name: "T".into(),
            path: tilde,
            repos: vec!["o/r".into()],
            allow_updates: false,
        }];
        let r = resolve_context(&links, "o", "r");
        std::fs::remove_dir_all(&dir).ok();
        assert_eq!(r.doc.as_deref(), Some("tilde doc"));
    }

    // ---- final-fix tests ----

    #[test]
    fn verdict_after_context_updates_is_kept_in_rest() {
        let text = format!(
            "### Context Updates\n{}## Verdict\nok\n",
            edit_block("S", "a", "b")
        );
        let r = parse_context_sections(&text);
        assert_eq!(r.edits.len(), 1);
        assert!(r.rest.contains("## Verdict"));
        assert!(r.rest.contains("ok"));
    }

    #[test]
    fn verdict_after_context_impact_is_kept_in_rest() {
        let r = parse_context_sections("### Context Impact\nchanges X\n## Verdict\nok\n");
        assert_eq!(r.impact.as_deref(), Some("changes X"));
        assert!(r.rest.contains("## Verdict"));
        assert!(r.rest.contains("ok"));
        assert!(!r.rest.contains("changes X"));
    }

    #[test]
    fn horizontal_rule_ends_context_section() {
        let r = parse_context_sections("### Context Impact\nchanges X\n---\nafter\n");
        assert_eq!(r.impact.as_deref(), Some("changes X"));
        assert!(r.rest.contains("---"));
        assert!(r.rest.contains("after"));
    }

    #[test]
    fn level4_heading_stays_inside_impact() {
        let r = parse_context_sections("### Context Impact\n#### Detail\nmore\n");
        assert_eq!(r.impact.as_deref(), Some("#### Detail\nmore"));
        assert!(r.rest.is_empty());
    }

    #[test]
    fn text_without_context_headings_is_idempotent() {
        let text = "## A\nx\n### B\ny\n---\n#### C\n";
        let r = parse_context_sections(text);
        assert_eq!(r.rest, text);
        assert_eq!(parse_context_sections(&r.rest).rest, text);
    }

    #[test]
    fn additive_edit_applied_twice_is_already_applied_second_time() {
        let e = edit("X", "X\nnew line");
        let (once, r1) = apply_edits_to_text("X", &[e.clone()]);
        assert_eq!(r1[0].status, EditStatus::Applied);
        assert_eq!(once, "X\nnew line");
        let (twice, r2) = apply_edits_to_text(&once, &[e]);
        assert_eq!(r2[0].status, EditStatus::AlreadyApplied);
        assert_eq!(twice, once);
    }

    #[test]
    fn replacement_edit_second_time_is_not_found() {
        let e = edit("foo", "bar");
        let (once, _) = apply_edits_to_text("a foo b", &[e.clone()]);
        let (twice, r) = apply_edits_to_text(&once, &[e]);
        assert_eq!(r[0].status, EditStatus::NotFound);
        assert_eq!(twice, once);
    }

    #[test]
    fn already_applied_alone_writes_nothing() {
        let p = tmp("already_applied.md");
        std::fs::write(&p, "X\nnew line").unwrap();
        let before = std::fs::metadata(&p).unwrap().modified().unwrap();
        let links = vec![link("A", &p, &["o/r"], true)];
        let res = apply_edits_to_link(&links, "A", &[edit("X", "X\nnew line")]).unwrap();
        let meta = std::fs::metadata(&p).unwrap();
        let content = std::fs::read_to_string(&p).unwrap();
        std::fs::remove_file(&p).ok();
        assert_eq!(res[0].status, EditStatus::AlreadyApplied);
        assert_eq!(content, "X\nnew line");
        assert_eq!(meta.modified().unwrap(), before);
    }

    #[test]
    fn repo_match_is_case_insensitive() {
        let p = tmp("case.md");
        std::fs::write(&p, "d").unwrap();
        let links = vec![link("A", &p, &["Owner/Repo"], false)];
        let r = resolve_context(&links, "owner", "REPO");
        std::fs::remove_file(&p).ok();
        assert!(r.link.is_some());
    }

    #[test]
    fn repo_match_still_requires_exact_name_otherwise() {
        let p = tmp("case2.md");
        let links = vec![link("A", &p, &["owner/repo"], false)];
        let r = resolve_context(&links, "owner", "repo2");
        assert!(r.link.is_none());
    }

    #[test]
    fn doc_with_long_tilde_run_gets_longer_fence() {
        let l = link("A", &tmp("x"), &["o/r"], false);
        let b = build_context_block(&l, "text\n~~~~~~ x\nmore");
        assert!(b.contains("~~~~~~~markdown\n"));
        assert!(b.contains("\n~~~~~~~\n\nRules"));
        let short = build_context_block(&l, "plain");
        assert!(short.contains("~~~~markdown\n"));
    }
}
