import { useState } from 'react';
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
    if (repos.includes(value)) {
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

export function ContextDocsSettings() {
  const { contextLinks, updateContextLinks } = useSettings();
  // Incomplete (unnamed / pathless) links live only in the draft until filled in.
  const [drafts, setDrafts] = useState<ContextLink[]>(contextLinks);
  const [saveError, setSaveError] = useState<string | null>(null);

  const persist = (next: ContextLink[]) => {
    setDrafts(next);
    setSaveError(null);
    const valid = next
      .filter(isComplete)
      .map(l => ({ ...l, name: l.name.trim(), path: l.path.trim() }));
    updateContextLinks(valid).catch(err => setSaveError(String(err)));
  };

  const patchLink = (index: number, patch: Partial<ContextLink>) =>
    persist(drafts.map((l, i) => (i === index ? { ...l, ...patch } : l)));

  return (
    <div className="space-y-4 p-5">
      <div className="text-[12px] text-text-muted">
        Link a markdown file or folder as context for reviews of the listed repos. A leading ~/ is supported in the path.
      </div>

      {drafts.map((link, index) => (
        <div key={index} className="space-y-4 p-3 bg-surface-elevated rounded-[var(--radius)]">
          <div className="flex justify-between items-start gap-3">
            <div className="flex-1">
              <label className={LABEL_CLASS}>Name</label>
              <input
                value={link.name}
                onChange={e => setDrafts(drafts.map((l, i) => (i === index ? { ...l, name: e.target.value } : l)))}
                onBlur={() => persist(drafts)}
                placeholder="e.g. architecture"
                className={INPUT_CLASS}
              />
            </div>
            <button
              onClick={() => persist(drafts.filter((_, i) => i !== index))}
              className="text-[12px] text-text-muted hover:text-warning mt-6"
            >
              Remove
            </button>
          </div>

          <div>
            <label className={LABEL_CLASS}>Path</label>
            <input
              value={link.path}
              onChange={e => setDrafts(drafts.map((l, i) => (i === index ? { ...l, path: e.target.value } : l)))}
              onBlur={() => persist(drafts)}
              placeholder="~/notes/architecture.md"
              className={INPUT_CLASS}
            />
          </div>

          <RepoList repos={link.repos} onChange={repos => patchLink(index, { repos })} />

          <label className="flex items-center gap-2 text-[13px] text-text-primary cursor-pointer">
            <input
              type="checkbox"
              checked={link.allow_updates}
              onChange={e => patchLink(index, { allow_updates: e.target.checked })}
              className="accent-[var(--color-accent)]"
            />
            Allow reviewer to propose updates
          </label>

          {!isComplete(link) && (
            <div className="text-[11px] text-warning">Name and path are required before this link is saved.</div>
          )}
        </div>
      ))}

      <button
        onClick={() => setDrafts([...drafts, { name: '', path: '', repos: [], allow_updates: false }])}
        className="w-full py-2 text-[13px] font-medium border border-dashed border-border rounded-[var(--radius-sm)] text-text-secondary hover:border-accent hover:text-text-primary transition-colors"
      >
        Add context link
      </button>

      {saveError && <div className="p-3 bg-warning-muted rounded-[var(--radius)] text-[12px] text-warning">{saveError}</div>}
    </div>
  );
}
