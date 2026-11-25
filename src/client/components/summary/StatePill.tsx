// Adapted from paradevai/paradev PullRequestStatePill (MIT, Superset Inc.). See THIRD_PARTY_NOTICES.md.
import { cn } from '../../lib/utils';

interface StatePillProps {
  state: string;
  isDraft: boolean;
  mergeable: string;
}

/** The PR state word in its own colour over a tint of that colour. */
export function StatePill({ state, isDraft, mergeable }: StatePillProps) {
  const conflicting = state === 'open' && !isDraft && mergeable === 'CONFLICTING';
  const [label, tone] = conflicting
    ? ['Has conflicts', 'bg-warning-muted text-warning']
    : state === 'merged'
      ? ['Merged', 'bg-accent-muted text-accent']
      : state === 'closed'
        ? ['Closed', 'bg-danger-muted text-danger']
        : isDraft
          ? ['Draft', 'bg-surface-hover text-text-secondary']
          : ['Open', 'bg-success-muted text-success'];
  return (
    <span
      className={cn(
        'inline-flex h-6 shrink-0 items-center gap-1.5 rounded-full px-2.5 text-xs font-medium',
        tone,
      )}
    >
      <span className="size-1.5 rounded-full bg-current" aria-hidden />
      {label}
    </span>
  );
}
