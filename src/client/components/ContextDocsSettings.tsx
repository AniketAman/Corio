import { KeyboardEvent, useEffect, useRef, useState } from 'react';
import { useSettings } from '../hooks/useSettings';
import type { ContextLink } from '../hooks/useTauriApi';

const REPO_PATTERN = /^[A-Za-z0-9_.-]+\/[A-Za-z0-9_.-]+$/;

const LABEL_CLASS = 'text-[11px] font-medium text-text-muted uppercase tracking-wider block mb-2';
const INPUT_CLASS =
  'w-full h-9 px-3 bg-surface text-text-primary border border-border rounded-[var(--radius-sm)] text-sm focus:outline-none focus:ring-2 focus:ring-accent';

function isComplete(link: ContextLink): boolean {
  return link.name.trim() !== '' && link.path.trim() !== '';
}

function RepoList({ repos, onChange }: { repos: string[]; onChange: (repos: string[]) => void }) {
  const [draft, setDraft] = useState('');
  const [error, setError] = useState<string | null>(null);

  const add = () => {
    const value = draft.trim();
    if (!value) {
      setError('Enter a repo as owner/repo');
      return;
    }
    if (!REPO_PATTERN.test(value)) {
      setError('Use the form owner/repo');
      return;
    }
    if (repos.some(r => r.toLowerCase() === value.toLowerCase())) {
      setError('Repo already added');
      return;
    }
    onChange([...repos, value]);
    setDraft('');
    setError(null);
  };

  return (
    <div>
      <label className={LABEL_CLASS}>Repos</label>
      {repos.length > 0 && (
        <div className="flex flex-wrap gap-1.5 mb-2">
          {repos.map(repo => (
            <span
              key={repo}
              className="inline-flex items-center gap-1.5 px-2 py-1 bg-surface text-[12px] text-text-secondary border border-border rounded-[var(--radius-sm)]"
            >
              {repo}
              <button
                onClick={() => onChange(repos.filter(r => r !== repo))}
                className="text-text-muted hover:text-text-primary"
                aria-label={`Remove ${repo}`}
              >
                x
              </button>
            </span>
          ))}
        </div>
      )}
      <div className="flex gap-2">
        <input
          value={draft}
          onChange={e => { setDraft(e.target.value); setError(null); }}
          onKeyDown={e => { if (e.key === 'Enter') add(); }}
          placeholder="owner/repo"
          className={INPUT_CLASS}
        />
        <button
          onClick={add}
          className="px-3 h-9 text-[12px] font-medium border border-border rounded-[var(--radius-sm)] text-text-secondary hover:border-accent hover:text-text-primary transition-colors"
        >
          Add
        </button>
      </div>
      {error && <div className="text-[11px] text-warning mt-1">{error}</div>}
    </div>
  );
}

type DraftLink = ContextLink & { id: string };

const newId = () => crypto.randomUUID();
const normName = (name: string) => name.trim().toLowerCase();
const signature = (drafts: DraftLink[]) =>
  JSON.stringify(drafts.map(({ id, ...rest }) => ({ id, ...rest })));
const strip = ({ id: _id, ...link }: DraftLink): ContextLink => link;

function isDuplicate(drafts: DraftLink[], link: DraftLink): boolean {
  const name = normName(link.name);
  return name !== '' && drafts.some(d => d.id !== link.id && normName(d.name) === name);
}

function isValid(drafts: DraftLink[], link: DraftLink): boolean {
  return isComplete(link) && !isDuplicate(drafts, link);
}

export function ContextDocsSettings() {
  const { contextLinks, updateContextLinks } = useSettings();
  const [drafts, setDrafts] = useState<DraftLink[]>(() => contextLinks.map(l => ({ ...l, id: newId() })));
  const [saveError, setSaveError] = useState<string | null>(null);

  const draftsRef = useRef(drafts);
  draftsRef.current = drafts;
  // Last version written per draft id; kept on disk while the draft is invalid.
  const savedRef = useRef(new Map<string, ContextLink>(drafts.map(d => [d.id, strip(d)])));
  const persistedSig = useRef(signature(drafts));
  const updateRef = useRef(updateContextLinks);
  updateRef.current = updateContextLinks;

  // Writes to disk only; no React state, so it is safe from the unmount cleanup.
  const save = (next: DraftLink[]): Promise<void> => {
    persistedSig.current = signature(next);
    const effective = new Map<string, ContextLink | null>();
    const used = new Set<string>();
    for (const d of next) {
      if (isValid(next, d)) continue;
      const kept = savedRef.current.get(d.id) ?? null;
      effective.set(d.id, kept);
      if (kept) used.add(normName(kept.name));
    }
    for (const d of next) {
      if (!isValid(next, d)) continue;
      const link: ContextLink = { ...strip(d), name: d.name.trim(), path: d.path.trim() };
      if (!used.has(normName(link.name))) {
        used.add(normName(link.name));
        effective.set(d.id, link);
      } else {
        const kept = savedRef.current.get(d.id) ?? null;
        effective.set(d.id, kept && !used.has(normName(kept.name)) ? kept : null);
      }
    }
    const toSave: ContextLink[] = [];
    const newSaved = new Map<string, ContextLink>();
    for (const d of next) {
      const e = effective.get(d.id);
      if (e) {
        toSave.push(e);
        newSaved.set(d.id, e);
      }
    }
    savedRef.current = newSaved;
    return updateRef.current(toSave);
  };

  const persist = (next: DraftLink[]) => {
    setDrafts(next);
    setSaveError(null);
    save(next).catch(err => setSaveError(String(err)));
  };

  const persistIfChanged = () => {
    if (signature(draftsRef.current) !== persistedSig.current) persist(draftsRef.current);
  };

  // Flush pending name/path edits when the modal closes without a blur (e.g. Escape).
  useEffect(() => () => {
    if (signature(draftsRef.current) !== persistedSig.current) {
      save(draftsRef.current).catch(err => console.error('Failed to save context links', err));
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const patchLink = (id: string, patch: Partial<ContextLink>) =>
    persist(drafts.map(l => (l.id === id ? { ...l, ...patch } : l)));

  const editText = (id: string, patch: Partial<ContextLink>) =>
    setDrafts(drafts.map(l => (l.id === id ? { ...l, ...patch } : l)));

  const onEnter = (e: KeyboardEvent<HTMLInputElement>) => {
    if (e.key === 'Enter') persistIfChanged();
  };

  return (
    <div className="space-y-4 p-5">
      <div className="text-[12px] text-text-muted">
        Link a markdown file as context for reviews of the listed repos. A leading ~/ is supported in the path.
      </div>

      {drafts.map(link => (
        <div key={link.id} className="space-y-4 p-3 bg-surface-elevated rounded-[var(--radius)]">
          <div className="flex justify-between items-start gap-3">
            <div className="flex-1">
              <label className={LABEL_CLASS}>Name</label>
              <input
                value={link.name}
                onChange={e => editText(link.id, { name: e.target.value })}
                onBlur={persistIfChanged}
                onKeyDown={onEnter}
                placeholder="e.g. architecture"
                className={INPUT_CLASS}
              />
              {isDuplicate(drafts, link) && (
                <div className="text-[11px] text-warning mt-1">Name already used by another link</div>
              )}
            </div>
            <button
              onClick={() => persist(drafts.filter(l => l.id !== link.id))}
              className="text-[12px] text-text-muted hover:text-warning mt-6"
            >
              Remove
            </button>
          </div>

          <div>
            <label className={LABEL_CLASS}>Path</label>
            <input
              value={link.path}
              onChange={e => editText(link.id, { path: e.target.value })}
              onBlur={persistIfChanged}
              onKeyDown={onEnter}
              placeholder="~/notes/architecture.md"
              className={INPUT_CLASS}
            />
          </div>

          <RepoList key={link.id} repos={link.repos} onChange={repos => patchLink(link.id, { repos })} />

          <label className="flex items-center gap-2 text-[13px] text-text-primary cursor-pointer">
            <input
              type="checkbox"
              checked={link.allow_updates}
              onChange={e => patchLink(link.id, { allow_updates: e.target.checked })}
              className="accent-[var(--color-accent)]"
            />
            Allow reviewer to propose updates
          </label>

          {!isValid(drafts, link) && (
            <div className="text-[11px] text-warning">
              Not saved until name and path are filled in and the name is unique; the last saved version is kept.
            </div>
          )}
        </div>
      ))}

      <button
        onClick={() => setDrafts([...drafts, { id: newId(), name: '', path: '', repos: [], allow_updates: false }])}
        className="w-full py-2 text-[13px] font-medium border border-dashed border-border rounded-[var(--radius-sm)] text-text-secondary hover:border-accent hover:text-text-primary transition-colors"
      >
        Add context link
      </button>

      {saveError && <div className="p-3 bg-warning-muted rounded-[var(--radius)] text-[12px] text-warning">{saveError}</div>}
    </div>
  );
}
