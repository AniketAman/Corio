// Idea from paradev's Pull Requests page (MIT, Superset Inc.). See THIRD_PARTY_NOTICES.md.
import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react';
import { useReview } from '../../context/ReviewContext';
import { tauriApi, type InboxList, type InboxPR } from '../../hooks/useTauriApi';
import { cn } from '../../lib/utils';
import { InboxRow, INBOX_ROW_HEIGHT } from './InboxRow';

const LISTS: Array<{ id: InboxList; label: string }> = [
  { id: 'review-requested', label: 'Needs my review' },
  { id: 'authored', label: 'Authored by me' },
  { id: 'reviewed-by-me', label: 'Reviewed by me' },
];

const ROW_GAP = 4;
/** Space kept below the list: status bar, "Show more" button, padding. */
const RESERVED_BELOW = 110;
const MIN_VISIBLE = 3;

function matches(pr: InboxPR, query: string): boolean {
  const q = query.trim().toLowerCase();
  if (!q) return true;
  return [pr.title, `${pr.owner}/${pr.repo}`, pr.author, String(pr.number)].some((v) => v.toLowerCase().includes(q));
}

/** PRs waiting on the user, shown on the empty tab. One click starts a review. */
export function PRInbox() {
  const { triggerReview } = useReview();
  const [active, setActive] = useState<InboxList>('review-requested');
  const [results, setResults] = useState<Partial<Record<InboxList, InboxPR[]>>>({});
  const [loading, setLoading] = useState<Partial<Record<InboxList, boolean>>>({});
  const [errors, setErrors] = useState<Partial<Record<InboxList, string>>>({});
  const [filter, setFilter] = useState('');
  const [expanded, setExpanded] = useState(false);
  const [fit, setFit] = useState(MIN_VISIBLE);
  const [registered, setRegistered] = useState<Set<string>>(new Set());

  const runRef = useRef<Record<string, number>>({});
  const listRef = useRef<HTMLDivElement>(null);

  const load = useCallback((list: InboxList) => {
    const run = (runRef.current[list] ?? 0) + 1;
    runRef.current[list] = run;
    setLoading((l) => ({ ...l, [list]: true }));
    setErrors((e) => ({ ...e, [list]: undefined }));
    tauriApi.searchInbox(list)
      .then((prs) => {
        if (runRef.current[list] !== run) return;
        setResults((r) => ({ ...r, [list]: prs }));
        setLoading((l) => ({ ...l, [list]: false }));
      })
      .catch((err) => {
        if (runRef.current[list] !== run) return;
        setErrors((e) => ({ ...e, [list]: String(err) }));
        setLoading((l) => ({ ...l, [list]: false }));
      });
  }, []);

  // Default list on open; others on first select.
  useEffect(() => {
    if (results[active] === undefined && !loading[active] && !errors[active]) load(active);
  }, [active, results, loading, errors, load]);

  useEffect(() => {
    tauriApi.loadConfig()
      .then((config) => setRegistered(new Set(Object.keys(config.repos).map((k) => k.toLowerCase()))))
      .catch(() => {});
  }, []);

  const rows = useMemo(() => (results[active] ?? []).filter((pr) => matches(pr, filter)), [results, active, filter]);

  // How many rows fit between the top of the list and the bottom of the window.
  useLayoutEffect(() => {
    const measure = () => {
      const top = listRef.current?.getBoundingClientRect().top;
      if (top === undefined) return;
      const available = window.innerHeight - top - RESERVED_BELOW;
      setFit(Math.max(MIN_VISIBLE, Math.floor((available + ROW_GAP) / (INBOX_ROW_HEIGHT + ROW_GAP))));
    };
    measure();
    window.addEventListener('resize', measure);
    return () => window.removeEventListener('resize', measure);
  }, [active, results, loading, errors]);

  const isLoading = loading[active] === true;
  const error = errors[active];
  const visible = expanded ? rows : rows.slice(0, fit);
  const hidden = rows.length - visible.length;
  const canCollapse = expanded && rows.length > fit;

  return (
    <section className="mt-8" aria-label="Pull request inbox">
      <div className="mb-3 flex flex-wrap items-center gap-1.5">
        {LISTS.map((list) => (
          <button
            key={list.id}
            type="button"
            onClick={() => {
              setActive(list.id);
              setExpanded(false);
            }}
            aria-pressed={active === list.id}
            className={cn(
              'inline-flex h-7 cursor-pointer items-center gap-1.5 rounded-full border px-3 text-xs transition-colors',
              active === list.id
                ? 'border-accent/40 bg-accent-muted text-accent'
                : 'border-border bg-transparent text-text-secondary hover:bg-surface-hover',
            )}
          >
            {list.label}
            {results[list.id] !== undefined && <span className="text-text-muted">{results[list.id]!.length}</span>}
          </button>
        ))}
        <button
          type="button"
          onClick={() => load(active)}
          disabled={isLoading}
          aria-label="Refresh list"
          title="Refresh"
          className="ml-auto inline-flex size-7 cursor-pointer items-center justify-center rounded-full border border-border bg-transparent text-text-secondary hover:bg-surface-hover disabled:cursor-default disabled:opacity-50"
        >
          <span className={cn(isLoading && 'animate-spin')}>⟳</span>
        </button>
      </div>

      <input
        type="text"
        value={filter}
        onChange={(e) => setFilter(e.target.value)}
        placeholder="Filter by title, repo, author or number"
        className="mb-3 h-8 w-full rounded-[var(--radius-sm)] border border-border bg-surface-elevated px-3 text-xs text-text-primary placeholder:text-text-muted focus:outline-none focus:ring-2 focus:ring-ring"
      />

      <div ref={listRef} className="flex flex-col" style={{ gap: ROW_GAP }}>
        {isLoading && results[active] === undefined ? (
          [0, 1, 2].map((i) => (
            <div key={i} className="animate-pulse rounded-[var(--radius-sm)] bg-surface-hover" style={{ height: INBOX_ROW_HEIGHT }} aria-hidden />
          ))
        ) : error ? (
          <div className="flex items-center gap-3 text-xs text-warning">
            <span className="min-w-0 break-words">Could not load PRs: {error}</span>
            <button
              type="button"
              onClick={() => load(active)}
              className="shrink-0 cursor-pointer rounded-[var(--radius-sm)] border border-accent/30 bg-transparent px-3 py-1 text-xs text-accent hover:text-accent-hover"
            >
              Retry
            </button>
          </div>
        ) : rows.length === 0 ? (
          <div className="text-xs text-text-muted">
            {filter.trim() ? 'No PRs match this filter.' : active === 'review-requested' ? 'Nothing is waiting on you.' : 'No PRs here.'}
          </div>
        ) : (
          visible.map((pr) => (
            <InboxRow
              key={pr.url}
              pr={pr}
              registered={registered.has(`${pr.owner}/${pr.repo}`.toLowerCase())}
              onOpen={triggerReview}
            />
          ))
        )}
      </div>

      {(hidden > 0 || canCollapse) && (
        <button
          type="button"
          onClick={() => setExpanded((v) => !v)}
          aria-expanded={expanded}
          className="mt-2 cursor-pointer border-none bg-transparent p-0 text-xs text-accent hover:text-accent-hover"
        >
          {expanded ? 'Show less' : `Show more (${hidden})`}
        </button>
      )}
    </section>
  );
}
