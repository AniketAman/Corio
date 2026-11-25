// Adapted from paradevai/paradev preparePullRequestMarkdown (MIT, Superset Inc.). See THIRD_PARTY_NOTICES.md.

const CODE_SPLIT = /(```[\s\S]*?```|~~~[\s\S]*?~~~|`[^`\n]*`)/;
const HTML_COMMENT = /<!--[\s\S]*?-->/g;
const ALERT_MARKER = /^([ \t]*>[ \t]*)\[!(NOTE|TIP|IMPORTANT|WARNING|CAUTION)\][ \t]*$/gim;

const ALERT_LABELS: Record<string, string> = {
  note: 'Note',
  tip: 'Tip',
  important: 'Important',
  warning: 'Warning',
  caution: 'Caution',
};

/**
 * Drops the template comments GitHub bodies carry ("READ BEFORE OPENING") so a
 * comment-only body reads as empty, and turns GitHub alert markers (`> [!NOTE]`)
 * into a bold label. Code spans and fences stay as written.
 */
export function prepareMarkdown(markdown: string): string {
  return markdown
    .split(CODE_SPLIT)
    .map((segment, index) =>
      index % 2 === 1
        ? segment
        : segment
            .replace(HTML_COMMENT, '')
            .replace(ALERT_MARKER, (_m, prefix: string, kind: string) => `${prefix}**${ALERT_LABELS[kind.toLowerCase()]}**`),
    )
    .join('')
    .trim();
}
