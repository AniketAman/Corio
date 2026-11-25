// Adapted from paradevai/paradev PullRequestMarkdown (MIT, Superset Inc.). See THIRD_PARTY_NOTICES.md.
import { memo, useMemo } from 'react';
import ReactMarkdown, { type Components } from 'react-markdown';
import remarkGfm from 'remark-gfm';
import { cn } from '../../lib/utils';
import { openExternal } from './openExternal';
import { prepareMarkdown } from './markdown';

const COMPONENTS: Partial<Components> = {
  a: ({ href, children }) => (
    <a
      href={href}
      onClick={(event) => {
        event.preventDefault();
        if (href) openExternal(href);
      }}
    >
      {children}
    </a>
  ),
  img: ({ src, alt }) =>
    typeof src === 'string' ? (
      <img src={src} alt={alt ?? ''} loading="lazy" className="max-w-full rounded-[var(--radius-sm)]" />
    ) : null,
  input: ({ type, checked }) =>
    type === 'checkbox' ? (
      <input type="checkbox" checked={checked === true} disabled readOnly className="pr-prose-task-checkbox" />
    ) : null,
  table: ({ children }) => (
    <div className="pr-prose-table">
      <table>{children}</table>
    </div>
  ),
};

interface PRMarkdownProps {
  body: string;
  /** Comment cards use smaller type than the description. */
  size?: 'page' | 'comment';
  /** Shown when the body is empty after template comments are removed. */
  empty?: string;
  className?: string;
}

/** A GitHub body as prose: tables, task lists, strikethrough, links that open outside the app. */
export const PRMarkdown = memo(function PRMarkdown({ body, size = 'page', empty, className }: PRMarkdownProps) {
  const prepared = useMemo(() => prepareMarkdown(body), [body]);
  if (!prepared) {
    return empty ? <p className="text-xs italic text-text-muted">{empty}</p> : null;
  }
  return (
    <div className={cn('prose-review select-text', size === 'page' ? 'text-sm leading-relaxed' : 'text-xs leading-relaxed', className)}>
      <ReactMarkdown remarkPlugins={[remarkGfm]} components={COMPONENTS}>
        {prepared}
      </ReactMarkdown>
    </div>
  );
});
