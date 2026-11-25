import { useReview } from '../context/ReviewContext';
import { Badge } from './ui/badge';
import { Tooltip, TooltipContent, TooltipTrigger } from './ui/tooltip';
import type { PRMetadata } from '../hooks/useTauriApi';
import { useTheme } from '../hooks/useTheme';

function NameTooltip({ names, empty, children }: { names: string[]; empty: string; children: React.ReactNode }) {
  return (
    <Tooltip>
      <TooltipTrigger asChild>
        <span className="cursor-default">{children}</span>
      </TooltipTrigger>
      <TooltipContent>
        {names.length === 0 ? empty : names.map((n) => <div key={n}>@{n}</div>)}
      </TooltipContent>
    </Tooltip>
  );
}

function PRReviewSummary({ prData }: { prData: PRMetadata }) {
  const reviewers = prData.reviewers ?? [];
  const approvers = prData.approvers ?? [];
  const changesRequesters = prData.changesRequesters ?? [];
  const comments = prData.existingComments ?? [];
  const commenters = [...new Set(comments.map((c) => c.author))].sort();

  return (
    <span className="text-text-muted">
      <NameTooltip names={reviewers} empty="No reviewers yet">
        {reviewers.length} reviewer{reviewers.length === 1 ? '' : 's'}
      </NameTooltip>
      {' · '}
      <NameTooltip names={approvers} empty="No approvals yet">
        <span className="text-success">{approvers.length} approved</span>
      </NameTooltip>
      {changesRequesters.length > 0 && (
        <>
          {' · '}
          <NameTooltip names={changesRequesters} empty="">
            <span className="text-danger">{changesRequesters.length} changes requested</span>
          </NameTooltip>
        </>
      )}
      {' · '}
      <NameTooltip names={commenters} empty="No comments yet">
        {comments.length} comment{comments.length === 1 ? '' : 's'}
      </NameTooltip>
    </span>
  );
}

function ThemeToggle() {
  const { theme, setTheme } = useTheme();

  const options: Array<{ value: 'light' | 'dark' | 'system'; label: string }> = [
    { value: 'light', label: 'Light' },
    { value: 'dark', label: 'Dark' },
    { value: 'system', label: 'System' },
  ];

  return (
    <div className="flex items-center gap-0.5 bg-surface-elevated rounded-[var(--radius-sm)] p-0.5">
      {options.map((opt) => (
        <button
          key={opt.value}
          onClick={() => setTheme(opt.value)}
          className={`px-2 py-0.5 rounded text-[12px] transition-colors ${
            theme === opt.value
              ? 'bg-accent text-accent-foreground'
              : 'text-text-muted hover:text-text-secondary'
          }`}
        >
          {opt.label}
        </button>
      ))}
    </div>
  );
}

function formatCost(costUsd: number): string {
  if (costUsd < 0.01) return '<$0.01';
  return `$${costUsd.toFixed(2)}`;
}

export function StatusBar() {
  const { prData, mode, currentPrUrl, pendingReview, lastReviewCostUsd } = useReview();

  const pendingCount = pendingReview.comments.length;

  if (!prData) {
    return (
      <div className="flex items-center justify-between px-4 py-2 bg-surface border-t border-border text-xs text-text-muted">
        <span>No PR loaded</span>
        <ThemeToggle />
      </div>
    );
  }

  return (
    <div className="flex items-center justify-between px-4 py-2 bg-surface border-t border-border text-xs">
      <div className="flex items-center gap-3">
        <Badge variant={mode === 'repo' ? 'success' : 'outline'}>
          {mode === 'repo' ? 'repo mode' : 'standalone'}
        </Badge>
        <span className="text-text-secondary">PR #{prData.number}</span>
        <span className="text-text-muted">{prData.files.length} files</span>
        <PRReviewSummary prData={prData} />
        <span className="flex gap-1.5">
          <span className="text-success">+{prData.additions}</span>
          <span className="text-danger">-{prData.deletions}</span>
        </span>
        {currentPrUrl && (
          <a
            href={currentPrUrl}
            target="_blank"
            rel="noopener noreferrer"
            className="text-accent hover:text-accent-hover hover:underline truncate max-w-[300px]"
          >
            {currentPrUrl}
          </a>
        )}
        {pendingCount > 0 && (
          <span className="text-accent font-medium">{pendingCount} pending</span>
        )}
        {lastReviewCostUsd != null && (
          <span className="text-text-muted" title="Cost of the last review run">
            {formatCost(lastReviewCostUsd)}
          </span>
        )}
      </div>
      <div className="flex items-center gap-3">
        <ThemeToggle />
      </div>
    </div>
  );
}
