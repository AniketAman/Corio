import { useState } from 'react';
import { cn } from '../../lib/utils';

/** GitHub avatar by login, with an initial when the image cannot load. */
export function Avatar({ login, className }: { login: string; className?: string }) {
  const [failed, setFailed] = useState(false);
  const initial = (login || '?').slice(0, 1).toUpperCase();
  if (!login || failed) {
    return (
      <span
        className={cn(
          'inline-flex size-4 shrink-0 items-center justify-center rounded-full bg-surface-hover text-[8px] text-text-secondary',
          className,
        )}
        aria-hidden
      >
        {initial}
      </span>
    );
  }
  return (
    <img
      src={`https://github.com/${encodeURIComponent(login)}.png?size=64`}
      alt=""
      onError={() => setFailed(true)}
      className={cn('size-4 shrink-0 rounded-full ring-1 ring-border', className)}
    />
  );
}
