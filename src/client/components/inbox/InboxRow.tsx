// Structure inspired by paradev's PullRequestRow (MIT, Superset Inc.). See THIRD_PARTY_NOTICES.md.
import type { InboxPR } from '../../hooks/useTauriApi';
import { Badge } from '../ui/badge';
import { formatRelative } from '../summary/time';

/** Fixed row height (px). PRInbox uses it to count how many rows fit the screen. */
export const INBOX_ROW_HEIGHT = 52;
const MAX_LABELS = 3;

interface InboxRowProps {
  pr: InboxPR;
  /** The repo is registered, so the review runs in repo mode. */
  registered: boolean;
  onOpen: (url: string) => void;
}

export function InboxRow({ pr, registered, onOpen }: InboxRowProps) {
  const age = formatRelative(pr.updatedAt);
  return (
    <button
      type="button"
      onClick={() => onOpen(pr.url)}
      style={{ height: INBOX_ROW_HEIGHT }}
      className="flex w-full min-w-0 shrink-0 cursor-pointer flex-col justify-center gap-0.5 rounded-[var(--radius-sm)] border border-border-subtle bg-surface px-3 text-left transition-colors hover:bg-surface-hover"
    >
      <div className="flex min-w-0 items-center gap-2">
        <span className="shrink-0 text-[11px] text-text-muted">
          {pr.repo} #{pr.number}
        </span>
        <span className="min-w-0 flex-1 truncate text-[13px] font-medium text-text-primary" title={pr.title}>
          {pr.title || '(no title)'}
        </span>
        {pr.isDraft && <Badge variant="outline" className="shrink-0 px-1.5 py-0 text-[10px]">Draft</Badge>}
        {registered && (
          <span className="shrink-0 text-[12px] text-success" title="Registered repo: reviewed in repo mode" aria-label="Registered repo">
            ⌂
          </span>
        )}
      </div>
      <div className="flex min-w-0 items-center gap-1.5 text-[11px] text-text-muted">
        <span className="shrink-0">{pr.author || 'ghost'}</span>
        {age && <span className="shrink-0">· {age}</span>}
        {pr.commentsCount > 0 && <span className="shrink-0">· {pr.commentsCount} 💬</span>}
        {pr.labels.slice(0, MAX_LABELS).map((label) => (
          <span key={label} className="max-w-[120px] shrink-0 truncate rounded-full border border-border px-1.5 text-[10px]">
            {label}
          </span>
        ))}
        {pr.labels.length > MAX_LABELS && <span className="shrink-0">+{pr.labels.length - MAX_LABELS}</span>}
      </div>
    </button>
  );
}
