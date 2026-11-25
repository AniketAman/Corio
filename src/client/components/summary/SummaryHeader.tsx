// Adapted from paradevai/paradev PullRequestItemHeader (MIT, Superset Inc.). See THIRD_PARTY_NOTICES.md.
import { useReview } from '../../context/ReviewContext';
import { Avatar } from './Avatar';
import { StatePill } from './StatePill';
import { formatRelative } from './time';

/**
 * What the Summary opens with. Repo, number, title, author and branches come
 * from the PR metadata at once; state, age and labels fill in with the overview.
 */
export function SummaryHeader() {
  const { prData, overview, overviewLoading } = useReview();
  if (!prData) return null;

  const author = overview?.authorLogin || prData.author;
  const age = overview?.createdAt ? formatRelative(overview.createdAt) : '';

  return (
    <header className="pb-4">
      <div className="flex min-w-0 items-center gap-2">
        {overview ? (
          <StatePill state={overview.state} isDraft={overview.isDraft} mergeable={overview.mergeable} />
        ) : overviewLoading ? (
          <span className="h-6 w-16 animate-pulse rounded-full bg-surface-hover" aria-hidden />
        ) : null}
        <span className="truncate text-xs text-text-muted">
          {prData.repo} #{prData.number}
        </span>
      </div>
      <h1 className="mt-3 break-words text-2xl font-semibold leading-tight tracking-tight text-text-primary select-text">
        {prData.title}
      </h1>
      <div className="mt-3 flex min-w-0 flex-wrap items-center gap-x-1.5 gap-y-1 text-xs text-text-muted">
        <span className="flex items-center gap-1.5 font-medium text-text-primary">
          <Avatar login={author} />
          <span className="truncate">{author}</span>
        </span>
        {age && (
          <>
            <span aria-hidden>·</span>
            <span>{age}</span>
          </>
        )}
        <span aria-hidden>·</span>
        <span className="flex min-w-0 items-center gap-1.5 font-mono text-[11px]">
          <span className="truncate">{prData.headRef}</span>
          <span aria-hidden>→</span>
          <span className="shrink-0">{prData.baseRef}</span>
        </span>
      </div>
      {overview && overview.labels.length > 0 && (
        <ul className="mt-3 flex list-none flex-wrap gap-1.5 p-0">
          {overview.labels.map((label) => (
            <li
              key={label.name}
              className="rounded-full border border-border px-2 py-0.5 text-[11px] text-text-secondary"
              style={
                label.color
                  ? {
                      borderColor: `#${label.color}66`,
                      color: `color-mix(in srgb, #${label.color} 70%, var(--color-text-primary))`,
                    }
                  : undefined
              }
            >
              {label.name}
            </li>
          ))}
        </ul>
      )}
    </header>
  );
}
