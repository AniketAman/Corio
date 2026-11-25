import { useEffect, useRef, useState } from 'react';
import ReactMarkdown from 'react-markdown';
import { useReview } from '../context/ReviewContext';
import {
  tauriApi,
  type ContextEdit,
  type ContextSections,
  type EditResult,
  type ResolvedContextLink,
} from '../hooks/useTauriApi';

export interface ContextDocState {
  link: ResolvedContextLink | null;
  sections: ContextSections | null;
}

const EMPTY: ContextDocState = { link: null, sections: null };

/**
 * Resolves the PR repo's context link and parses the finished review once.
 * Runs only when loading is false and the explanation is non-empty.
 * Stale async results are dropped.
 */
export function useContextDoc(): ContextDocState {
  const { prData, explanation, loading } = useReview();
  const owner = prData?.owner;
  const repo = prData?.repo;
  const key = JSON.stringify([owner, repo, explanation]);
  const [stored, setStored] = useState<{ key: string; state: ContextDocState }>({ key: '', state: EMPTY });
  // Derived during render: state computed for other inputs is treated as empty.
  const state = !loading && stored.key === key ? stored.state : EMPTY;
  const setState = (s: ContextDocState) => setStored({ key, state: s });

  useEffect(() => {
    if (loading || !explanation || !owner || !repo) {
      return;
    }
    let cancelled = false;
    (async () => {
      try {
        const link = await tauriApi.resolveContextLink(owner, repo);
        if (cancelled) return;
        if (link.linkName === null) {
          setState(link.warnings.length > 0 ? { link, sections: null } : EMPTY);
          return;
        }
        const sections = await tauriApi.parseContextSections(explanation);
        if (!cancelled) setState({ link, sections });
      } catch {
        if (!cancelled) setState(EMPTY);
      }
    })();
    return () => {
      cancelled = true;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [loading, explanation, owner, repo]);

  return state;
}

const REASONS: Record<EditResult['status'], string> = {
  applied: 'applied',
  already_applied: 'already applied — skipped',
  not_found: 'skipped: text not found',
  ambiguous: 'skipped: text appears more than once',
  empty: 'skipped: empty edit',
};

export function ContextDocPanel({ link, sections }: ContextDocState) {
  const [checked, setChecked] = useState<boolean[]>([]);
  const [results, setResults] = useState<EditResult[] | null>(null);
  const [applying, setApplying] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const edits: ContextEdit[] = sections?.edits ?? [];
  const sectionsRef = useRef(sections);
  sectionsRef.current = sections;

  // Reset selection whenever a new set of proposed edits arrives.
  useEffect(() => {
    setChecked(edits.map(() => true));
    setResults(null);
    setError(null);
    setApplying(false);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [sections]);

  if (!link) return null;
  const warnings = link.warnings;
  const impact = sections?.impact ?? null;
  if (warnings.length === 0 && !impact && edits.length === 0) return null;

  const canEdit = link.allowUpdates && link.linkName !== null && edits.length > 0;
  const selected = edits.filter((_, i) => checked[i]);

  const apply = async () => {
    if (applying || !link.linkName || selected.length === 0) return;
    const startedWith = sections;
    setApplying(true);
    setError(null);
    try {
      // Map results back to the original edit index.
      const res = await tauriApi.applyContextEdits(link.linkName, selected);
      if (sectionsRef.current !== startedWith) return;
      setResults(res);
    } catch (e) {
      if (sectionsRef.current !== startedWith) return;
      setError(String(e));
      setApplying(false);
    }
  };

  // Results come back in the order of the checked edits sent.
  const resultByIndex = new Map<number, EditResult>();
  if (results) {
    let n = 0;
    edits.forEach((_, i) => {
      if (checked[i] && results[n]) resultByIndex.set(i, results[n++]);
    });
  }

  return (
    <div className="mb-4 rounded-[var(--radius-md)] border border-border bg-surface-elevated p-3">
      <div className="text-xs font-semibold text-text-secondary mb-2">
        Context{link.linkName ? `: ${link.linkName}` : ''}
      </div>

      {warnings.map((w, i) => (
        <div key={i} className="text-xs text-warning mb-2">{w}</div>
      ))}

      {impact && (
        <div className="mb-3">
          <div className="text-xs font-semibold text-text-muted mb-1">Context impact</div>
          <div className="prose-review">
            <ReactMarkdown>{impact}</ReactMarkdown>
          </div>
        </div>
      )}

      {canEdit && (
        <div>
          <div className="text-xs font-semibold text-text-muted mb-1">Proposed edits</div>
          <ul className="list-none p-0 m-0 flex flex-col gap-2">
            {edits.map((edit, i) => {
              const r = resultByIndex.get(i);
              return (
                <li key={i} className="text-xs border border-border-subtle rounded-[var(--radius-sm)] p-2">
                  <label className="flex items-start gap-2 cursor-pointer">
                    <input
                      type="checkbox"
                      checked={checked[i] ?? false}
                      disabled={applying}
                      onChange={() =>
                        setChecked((c) => c.map((v, j) => (j === i ? !v : v)))
                      }
                    />
                    <span className="font-mono text-accent">{edit.section}</span>
                  </label>
                  <pre className="whitespace-pre-wrap m-0 mt-1 text-text-muted">- {edit.old}</pre>
                  <pre className="whitespace-pre-wrap m-0 text-text-primary">+ {edit.new}</pre>
                  {r && (
                    <div className={r.status === 'applied' ? 'text-success mt-1' : 'text-warning mt-1'}>
                      {REASONS[r.status]}
                    </div>
                  )}
                </li>
              );
            })}
          </ul>
          <button
            onClick={apply}
            disabled={applying || selected.length === 0}
            className="mt-2 px-3 py-1 text-xs rounded-[var(--radius-sm)] border-none bg-accent text-accent-foreground cursor-pointer disabled:opacity-50 disabled:cursor-not-allowed"
          >
            Apply {selected.length} selected to the context doc
          </button>
          {error && <div className="text-xs text-danger mt-2">{error}</div>}
        </div>
      )}
    </div>
  );
}
