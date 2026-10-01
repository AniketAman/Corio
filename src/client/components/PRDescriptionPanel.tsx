import ReactMarkdown from 'react-markdown';
import { useReview } from '../context/ReviewContext';

export function PRDescriptionPanel() {
  const { prData } = useReview();

  if (!prData) {
    return (
      <div className="h-full flex items-center justify-center text-xs text-text-muted p-4">
        Load a PR to see its description.
      </div>
    );
  }

  const body = prData.body.trim();

  return (
    <div className="h-full overflow-y-auto p-4 space-y-3">
      <div>
        <h3 className="text-sm font-semibold text-text-primary">{prData.title}</h3>
        <p className="text-xs text-text-muted mt-1">
          #{prData.number} by @{prData.author} · <span className="font-mono">{prData.headRef}</span> →{' '}
          <span className="font-mono">{prData.baseRef}</span>
        </p>
      </div>
      {body ? (
        <div className="prose-review text-xs leading-relaxed">
          <ReactMarkdown>{body}</ReactMarkdown>
        </div>
      ) : (
        <p className="text-xs text-text-muted italic">No description provided.</p>
      )}
    </div>
  );
}
