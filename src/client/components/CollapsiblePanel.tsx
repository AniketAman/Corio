import { useState, type ReactNode } from 'react';
import { Collapsible, CollapsibleTrigger, CollapsibleContent } from './ui/collapsible';

interface CollapsiblePanelProps {
  title: string;
  /** Small text after the title, e.g. a count. */
  summary?: string;
  /** Buttons shown in the header. They do not toggle the panel. */
  actions?: ReactNode;
  defaultOpen?: boolean;
  children: ReactNode;
}

/** Bordered panel with a header that folds the body. Used for Focus and Interactive View. */
export function CollapsiblePanel({
  title,
  summary,
  actions,
  defaultOpen = true,
  children,
}: CollapsiblePanelProps) {
  const [open, setOpen] = useState(defaultOpen);

  return (
    <Collapsible open={open} onOpenChange={setOpen}>
      <div className="mb-4 rounded-[var(--radius-md)] border border-border bg-surface-elevated">
        <div className="flex items-center gap-2 px-3 py-2">
          <CollapsibleTrigger asChild>
            <button
              type="button"
              aria-label={`${open ? 'Collapse' : 'Expand'} ${title}`}
              className="flex flex-1 items-center gap-2 bg-transparent border-none cursor-pointer p-0 text-left text-xs font-semibold text-text-secondary hover:text-text-primary"
            >
              <svg
                width="12"
                height="12"
                viewBox="0 0 12 12"
                fill="none"
                className={`transition-transform ${open ? 'rotate-90' : ''}`}
              >
                <path d="M4.5 3L7.5 6L4.5 9" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round" />
              </svg>
              <span>{title}</span>
              {summary && <span className="font-normal text-text-muted">{summary}</span>}
            </button>
          </CollapsibleTrigger>
          {actions && <div className="flex gap-2">{actions}</div>}
        </div>
        <CollapsibleContent>
          <div className="px-3 pb-3">{children}</div>
        </CollapsibleContent>
      </div>
    </Collapsible>
  );
}
