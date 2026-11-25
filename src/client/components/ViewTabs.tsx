import type { ReactNode } from 'react';
import { useReview } from '../context/ReviewContext';
import { cn } from '../lib/utils';

/** Summary / Changes strip. Sits above the file sidebar so it never moves when the sidebar toggles. */
export function ViewTabs() {
  const { prData, centerView, setCenterView } = useReview();

  const tab = (view: 'summary' | 'changes', label: string, extra?: ReactNode) => (
    <button
      type="button"
      onClick={() => setCenterView(view)}
      aria-pressed={centerView === view}
      className={cn(
        'inline-flex h-7 items-center gap-1.5 rounded-[var(--radius-sm)] border-none px-2.5 text-xs transition-colors cursor-pointer',
        centerView === view
          ? 'bg-surface-elevated text-text-primary'
          : 'bg-transparent text-text-muted hover:bg-surface-hover hover:text-text-primary',
      )}
    >
      {label}
      {extra}
    </button>
  );

  return (
    <nav className="flex shrink-0 items-center gap-0.5 border-b border-border-subtle px-2 py-1.5" aria-label="PR view">
      {tab('summary', 'Summary')}
      {tab(
        'changes',
        'Changes',
        prData && (
          <span className="text-[11px]">
            <span className="text-success">+{prData.additions}</span>{' '}
            <span className="text-danger">-{prData.deletions}</span>
          </span>
        ),
      )}
    </nav>
  );
}
