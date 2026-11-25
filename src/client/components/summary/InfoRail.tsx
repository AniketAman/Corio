// Adapted from paradevai/paradev PullRequestInfo (MIT, Superset Inc.). See THIRD_PARTY_NOTICES.md.
import { useState, type ReactNode } from 'react';
import { useReview } from '../../context/ReviewContext';
import type { OverviewCheck, OverviewReview, PROverview } from '../../hooks/useTauriApi';
import { cn } from '../../lib/utils';
import { Avatar } from './Avatar';

const CHECKS_VISIBLE = 6;

function Section({ label, children }: { label: string; children: ReactNode }) {
  return (
    <section className="flex flex-col gap-2" aria-label={label}>
      <h2 className="m-0 text-xs font-normal text-text-muted">{label}</h2>
      <div className="flex min-w-0 flex-col gap-2 text-xs text-text-primary">{children}</div>
    </section>
  );
}

function mergeStatus(o: PROverview): { text: string; tone: string } {
  if (o.state === 'merged') return { text: 'Merged', tone: 'text-accent' };
  if (o.state === 'closed') return { text: 'Closed', tone: 'text-danger' };
  if (o.isDraft) return { text: 'Draft: not ready for review', tone: 'text-text-secondary' };
  if (o.mergeable === 'CONFLICTING') return { text: 'Has merge conflicts', tone: 'text-warning' };
  switch (o.mergeStateStatus) {
    case 'CLEAN':
    case 'HAS_HOOKS':
      return { text: 'Ready to merge', tone: 'text-success' };
    case 'BLOCKED':
      return { text: 'Blocked: requirements not met', tone: 'text-warning' };
    case 'BEHIND':
      return { text: 'Branch is behind the base', tone: 'text-warning' };
    case 'UNSTABLE':
      return { text: 'Some checks are failing', tone: 'text-warning' };
    default:
      return o.mergeable === 'MERGEABLE'
        ? { text: 'Can merge without conflicts', tone: 'text-success' }
        : { text: 'Merge status unknown', tone: 'text-text-muted' };
  }
}

const DECISIONS = new Set(['approved', 'changes_requested', 'dismissed']);

/** Latest review per person; a plain comment never hides an approval or a change request. */
function latestReviews(reviews: OverviewReview[]): OverviewReview[] {
  const byAuthor = new Map<string, OverviewReview>();
  for (const r of reviews) {
    const prev = byAuthor.get(r.author);
    if (prev && DECISIONS.has(prev.state) && !DECISIONS.has(r.state)) continue;
    byAuthor.set(r.author, r);
  }
  return [...byAuthor.values()];
}

const REVIEW_LABEL: Record<string, [string, string]> = {
  approved: ['Approved', 'text-success'],
  changes_requested: ['Changes requested', 'text-danger'],
  commented: ['Commented', 'text-text-secondary'],
  dismissed: ['Dismissed', 'text-text-muted'],
  pending: ['Pending', 'text-warning'],
};

const CHECK_ICON: Record<OverviewCheck['status'], [string, string]> = {
  success: ['✓', 'text-success'],
  failure: ['✕', 'text-danger'],
  pending: ['●', 'text-warning'],
  skipped: ['–', 'text-text-muted'],
  cancelled: ['–', 'text-text-muted'],
};

function ChecksSection({ checks }: { checks: OverviewCheck[] }) {
  const [showAll, setShowAll] = useState(false);
  const relevant = checks.filter((c) => c.status !== 'skipped');
  const passing = relevant.filter((c) => c.status === 'success').length;
  const visible = showAll ? checks : checks.slice(0, CHECKS_VISIBLE);
  return (
    <Section label="Checks">
      <div className="text-text-secondary">
        {relevant.length > 0 ? `${passing}/${relevant.length} checks passing` : 'No checks reported'}
      </div>
      {visible.map((c, i) => {
        const [icon, tone] = CHECK_ICON[c.status] ?? CHECK_ICON.pending;
        return (
          <div key={`${c.name}-${i}`} className="flex min-w-0 items-center gap-2">
            <span className={cn('w-3 shrink-0 text-center', tone)} aria-hidden>{icon}</span>
            <span className="truncate" title={c.name}>{c.name}</span>
          </div>
        );
      })}
      {checks.length > CHECKS_VISIBLE && (
        <button
          type="button"
          onClick={() => setShowAll((v) => !v)}
          className="self-start border-none bg-transparent p-0 text-xs text-accent hover:text-accent-hover cursor-pointer"
        >
          {showAll ? 'View less' : `View ${checks.length - CHECKS_VISIBLE} more`}
        </button>
      )}
    </Section>
  );
}

/** Merge status, reviews, checks and comment counts. Needs the overview. */
export function InfoRail() {
  const { overview, overviewLoading, overviewError } = useReview();

  if (!overview) {
    return (
      <aside className="flex flex-col gap-4 text-xs text-text-muted">
        {overviewLoading ? (
          [0, 1, 2].map((i) => (
            <div key={i} className="h-10 animate-pulse rounded bg-surface-hover" aria-hidden />
          ))
        ) : overviewError ? (
          <div>PR details are not available right now.</div>
        ) : null}
      </aside>
    );
  }

  const status = mergeStatus(overview);
  const reviews = latestReviews(overview.reviews);
  const commentCount = overview.comments.length + overview.inlineComments.length;

  return (
    <aside className="flex flex-col gap-5">
      <Section label="Merge status">
        <div className={status.tone}>{status.text}</div>
      </Section>
      <Section label="Reviews">
        {reviews.length === 0 ? (
          <div className="text-text-muted">No reviews yet</div>
        ) : (
          reviews.map((r) => {
            const [label, tone] = REVIEW_LABEL[r.state] ?? [r.state, 'text-text-secondary'];
            return (
              <div key={r.author} className="flex min-w-0 items-center gap-2">
                <Avatar login={r.author} />
                <span className="truncate">{r.author || 'ghost'}</span>
                <span className={cn('ml-auto shrink-0', tone)}>{label}</span>
              </div>
            );
          })
        )}
      </Section>
      <ChecksSection checks={overview.checks} />
      <Section label="Comments">
        <div className="text-text-secondary">
          {commentCount} {commentCount === 1 ? 'comment' : 'comments'}
        </div>
      </Section>
    </aside>
  );
}
