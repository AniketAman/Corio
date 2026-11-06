use super::config::ContextLink;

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
}
