// Adapted from paradevai/paradev PullRequestActivity (MIT, Superset Inc.). See THIRD_PARTY_NOTICES.md.
import { useMemo } from 'react';
import { useReview } from '../../context/ReviewContext';
import { Avatar } from './Avatar';
import { ClampedBody } from './ClampedBody';
import { parseFindingComment, type FindingSeverity } from './finding';
import { PRMarkdown } from './PRMarkdown';
import { Badge } from '../ui/badge';
import { formatRelative } from './time';
import { buildTimeline, type TimelineEntry } from './timeline';

function Body({ text }: { text: string }) {
  if (!text.trim()) return null;
  return (
    <div className="mt-1">
      <ClampedBody>
        <PRMarkdown body={text} size="comment" />
      </ClampedBody>
    </div>
  );
}

const SEVERITY_VARIANT: Record<FindingSeverity, 'danger' | 'warning' | 'info'> = {
  High: 'danger',
  Medium: 'warning',
  Low: 'info',
};

function Entry({ entry }: { entry: TimelineEntry }) {
  const when = formatRelative(entry.at);

  if (entry.kind === 'commits') {
    return (
      <div className="text-xs text-text-secondary">
        <div className="text-text-muted">
          {entry.commits.length} {entry.commits.length === 1 ? 'commit' : 'commits'}
          {when && ` · ${when}`}
        </div>
        <ul className="m-0 mt-1 list-none space-y-0.5 p-0">
          {entry.commits.map((c) => (
            <li key={c.sha + c.date} className="flex min-w-0 items-baseline gap-2">
              <code className="shrink-0 font-mono text-[11px] text-text-muted">{c.sha}</code>
              <span className="truncate" title={c.headline}>{c.headline}</span>
            </li>
          ))}
        </ul>
      </div>
    );
  }

  const author = entry.author || 'ghost';
  const action =
    entry.kind === 'review'
      ? `reviewed: ${entry.state.replace('_', ' ')}`
      : entry.kind === 'inline'
        ? 'commented on'
        : 'commented';

  const finding = entry.kind === 'comment' || entry.kind === 'inline' ? parseFindingComment(entry.body) : null;

  return (
    <div className="rounded-[var(--radius-sm)] border border-border bg-surface-elevated p-3">
      <div className="flex min-w-0 flex-wrap items-center gap-1.5 text-xs text-text-muted">
        <Avatar login={entry.author} />
        <span className="font-medium text-text-primary">{author}</span>
        <span>{action}</span>
        {entry.kind === 'inline' && (
          <code className="truncate font-mono text-[11px]">{entry.path}:{entry.line}</code>
        )}
        {when && <span>· {when}</span>}
      </div>
      {finding ? (
        <div className="mt-2">
          <div className="flex min-w-0 items-center gap-2">
            <Badge variant={SEVERITY_VARIANT[finding.severity]} className="shrink-0 text-[11px]">
              {finding.severity}
            </Badge>
            <span className="min-w-0 break-words text-sm font-medium text-text-primary">{finding.title}</span>
          </div>
          <Body text={finding.body} />
        </div>
      ) : (
        <Body text={entry.body} />
      )}
    </div>
  );
}

/** Commits, reviews and comments in date order. */
export function ActivityTimeline() {
  const { overview, overviewLoading } = useReview();
  const entries = useMemo(() => (overview ? buildTimeline(overview) : []), [overview]);

  return (
    <section aria-label="Activity">
      <h2 className="mb-3 text-sm font-semibold text-text-primary">Activity</h2>
      {!overview ? (
        overviewLoading ? (
          <div className="h-16 animate-pulse rounded bg-surface-hover" aria-hidden />
        ) : (
          <div className="text-xs text-text-muted">Activity is not available right now.</div>
        )
      ) : entries.length === 0 ? (
        <div className="text-xs text-text-muted">No activity yet.</div>
      ) : (
        <div className="flex flex-col gap-3">
          {entries.map((entry, i) => (
            <Entry key={`${entry.kind}-${i}`} entry={entry} />
          ))}
        </div>
      )}
      {overview && (overview.commitsTruncated || overview.commentsTruncated) && (
        <div className="mt-3 text-[11px] text-text-muted">
          Showing the latest 100 {overview.commitsTruncated ? 'commits' : ''}
          {overview.commitsTruncated && overview.commentsTruncated ? ' and ' : ''}
          {overview.commentsTruncated ? 'comments' : ''}.
        </div>
      )}
    </section>
  );
}
