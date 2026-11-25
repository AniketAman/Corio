// Adapted from paradevai/paradev parseFindingComment (MIT, Superset Inc.). See THIRD_PARTY_NOTICES.md.

export type FindingSeverity = 'High' | 'Medium' | 'Low';

export interface ParsedFinding {
  title: string;
  severity: FindingSeverity;
  /** Remaining body markdown, with the title heading and severity line removed. */
  body: string;
}

const HEADING_LINE = /^#{1,3}\s+(.+?)\s*$/;
const SEVERITY_LINE = /^(high|medium|low)\s+severity$/i;

function normalizeSeverityLine(raw: string): string {
  const withoutHeading = raw.trim().replace(/^#{1,4}\s+/, '');
  const emphasis = /^(\*\*|__)(.+)\1$/.exec(withoutHeading);
  return (emphasis?.[2] ?? withoutHeading).trim();
}

function nextNonBlank(lines: readonly string[], from: number): number {
  let index = from;
  while (index < lines.length && lines[index]?.trim() === '') index += 1;
  return index;
}

/**
 * Review bots post findings as a leading H1-H3 title followed by a bare
 * "High|Medium|Low Severity" line. Those become a finding; anything else is null.
 */
export function parseFindingComment(body: string): ParsedFinding | null {
  const lines = body.split(/\r?\n/);
  const titleIndex = nextNonBlank(lines, 0);
  const title = lines[titleIndex]?.match(HEADING_LINE)?.[1]?.trim();
  if (!title) return null;
  const severityIndex = nextNonBlank(lines, titleIndex + 1);
  const word = normalizeSeverityLine(lines[severityIndex] ?? '').match(SEVERITY_LINE)?.[1];
  if (!word) return null;
  const lower = word.toLowerCase();
  return {
    title,
    severity: (lower.charAt(0).toUpperCase() + lower.slice(1)) as FindingSeverity,
    body: lines.slice(nextNonBlank(lines, severityIndex + 1)).join('\n').trim(),
  };
}
