import { useReview } from '../context/ReviewContext';
import { CollapsiblePanel } from './CollapsiblePanel';

/**
 * Focus: one extra call after the review picks the most important added lines.
 * Shown only when a finished review exists.
 */
export function FocusPanel() {
  const {
    explanation,
    loading,
    focusItems,
    focusSkipped,
    focusLoading,
    focusError,
    focusVisible,
    triggerFocus,
    toggleFocusVisible,
    jumpToFocus,
  } = useReview();

  if (!explanation || loading) return null;

  const buttonClass =
    'text-[12px] text-accent hover:text-accent-hover bg-transparent border border-accent/30 rounded-[var(--radius-sm)] px-3 py-1 cursor-pointer transition-colors';

  const count = focusItems ? `${focusItems.length} ${focusItems.length === 1 ? 'range' : 'ranges'}` : undefined;

  const actions = (
    <>
      {focusItems && focusItems.length > 0 && (
        <button onClick={toggleFocusVisible} className={buttonClass}>
          {focusVisible ? 'Hide highlights' : 'Show highlights'}
        </button>
      )}
      {focusItems && !focusLoading && (
        <button onClick={() => triggerFocus(true)} className={buttonClass}>
          Re-run
        </button>
      )}
    </>
  );

  return (
    <CollapsiblePanel title="Focus" summary={count} actions={actions}>
      {!focusItems && !focusLoading && !focusError && (
        <button onClick={() => triggerFocus()} className={buttonClass}>
          Find the lines that matter
        </button>
      )}

      {focusLoading && (
        <div className="flex items-center gap-2 text-text-muted text-xs">
          <span className="w-1.5 h-1.5 rounded-full bg-accent animate-pulse" />
          Picking the important lines...
        </div>
      )}

      {focusError && !focusLoading && (
        <div className="text-xs text-warning">
          {focusError}{' '}
          <button onClick={() => triggerFocus()} className={buttonClass}>
            Retry
          </button>
        </div>
      )}

      {focusItems && focusItems.length === 0 && !focusLoading && (
        <div className="text-xs text-text-muted">Nothing important found.</div>
      )}

      {focusItems && focusItems.length > 0 && (
        <ul className="list-none p-0 m-0 space-y-1.5">
          {focusItems.map((item, i) => (
            <li key={`${item.file}:${item.start}:${i}`}>
              <button
                onClick={() => jumpToFocus(item)}
                className="w-full text-left text-xs border border-border-subtle rounded-[var(--radius-sm)] p-2 bg-transparent cursor-pointer hover:bg-surface transition-colors"
              >
                <div className="flex items-center gap-2 mb-0.5">
                  <span
                    className="w-2 h-2 rounded-sm shrink-0"
                    style={{ background: item.tier === 'high' ? '#f59e0b' : '#38bdf8' }}
                  />
                  <span className="font-mono text-accent break-all">
                    {item.file}:{item.start}
                    {item.end !== item.start ? `-${item.end}` : ''}
                  </span>
                </div>
                <div className="text-text-secondary">{item.reason}</div>
              </button>
            </li>
          ))}
        </ul>
      )}

      {focusSkipped.length > 0 && (
        <div className="text-[11px] text-text-muted mt-2 break-all">
          Skipped: {focusSkipped.join(', ')}
        </div>
      )}
    </CollapsiblePanel>
  );
}
