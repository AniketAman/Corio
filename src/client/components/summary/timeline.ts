import type { OverviewCommit, PROverview } from '../../hooks/useTauriApi';

export type TimelineEntry =
  | { kind: 'commits'; at: string; commits: OverviewCommit[] }
  | { kind: 'review'; at: string; author: string; state: string; body: string }
  | { kind: 'comment'; at: string; author: string; body: string }
  | { kind: 'inline'; at: string; author: string; path: string; line: number; body: string };

/**
 * One list for the Activity section: commits, reviews, comments and inline
 * review comments in date order. Adjacent commits fold into one run.
 * Entries without a date go last.
 */
export function buildTimeline(overview: PROverview): TimelineEntry[] {
  const flat: Array<TimelineEntry & { kind: string }> = [
    ...overview.commits.map((c) => ({ kind: 'commits' as const, at: c.date, commits: [c] })),
    ...overview.reviews.map((r) => ({
      kind: 'review' as const,
      at: r.submittedAt,
      author: r.author,
      state: r.state,
      body: r.body,
    })),
    ...overview.comments.map((c) => ({
      kind: 'comment' as const,
      at: c.createdAt,
      author: c.author,
      body: c.body,
    })),
    ...overview.inlineComments.map((c) => ({
      kind: 'inline' as const,
      at: c.createdAt,
      author: c.author,
      path: c.path,
      line: c.line,
      body: c.body,
    })),
  ];

  flat.sort((a, b) => {
    if (!a.at && !b.at) return 0;
    if (!a.at) return 1;
    if (!b.at) return -1;
    return a.at < b.at ? -1 : a.at > b.at ? 1 : 0;
  });

  const out: TimelineEntry[] = [];
  for (const entry of flat) {
    const last = out[out.length - 1];
    if (entry.kind === 'commits' && last?.kind === 'commits') {
      last.commits.push(...entry.commits);
    } else {
      out.push(entry.kind === 'commits' ? { ...entry, commits: [...entry.commits] } : entry);
    }
  }
  return out;
}
