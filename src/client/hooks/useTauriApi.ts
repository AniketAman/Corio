import { invoke } from '@tauri-apps/api/core';
import { listen, UnlistenFn } from '@tauri-apps/api/event';

export interface PRFile {
  path: string;
  additions: number;
  deletions: number;
  status: string;
}

export interface PRMetadata {
  owner: string;
  repo: string;
  number: number;
  title: string;
  body: string;
  author: string;
  baseRef: string;
  headRef: string;
  headSha: string;
  additions: number;
  deletions: number;
  files: PRFile[];
  reviewers?: string[];
  approvers?: string[];
  changesRequesters?: string[];
  existingComments?: { path: string; line: number; body: string; author: string }[];
}

export interface CachedReview {
  key: string;
  reviewText: string;
  prMetadata: PRMetadata;
  timestamp: string;
}

export interface Preset {
  id: string;
  name: string;
  description: string;
  template: string;
  builtIn: boolean;
  parseFileMarkers: boolean;
}

export interface ContextLink {
  name: string;
  path: string;
  repos: string[];
  allow_updates: boolean;
}

export interface ContextEdit {
  section: string;
  old: string;
  new: string;
}

export interface ContextSections {
  impact: string | null;
  edits: ContextEdit[];
  rest: string;
}

export interface EditResult {
  section: string;
  status: 'applied' | 'already_applied' | 'not_found' | 'ambiguous' | 'empty';
}

export interface ResolvedContextLink {
  linkName: string | null;
  allowUpdates: boolean;
  warnings: string[];
}

export interface FocusItem {
  file: string;
  start: number;
  end: number;
  tier: 'high' | 'medium';
  reason: string;
}

export interface FocusResult {
  items: FocusItem[];
  skippedFiles: string[];
}

export interface OverviewLabel { name: string; color: string }
export interface OverviewReview { author: string; state: string; submittedAt: string; body: string }
export interface OverviewCheck { name: string; status: 'success' | 'failure' | 'pending' | 'skipped' | 'cancelled'; url: string }
export interface OverviewCommit { sha: string; headline: string; author: string; date: string }
export interface OverviewComment { author: string; body: string; createdAt: string }
export interface OverviewInlineComment { author: string; path: string; line: number; body: string; createdAt: string }

export interface PROverview {
  state: string;
  isDraft: boolean;
  createdAt: string;
  authorLogin: string;
  labels: OverviewLabel[];
  mergeable: string;
  mergeStateStatus: string;
  reviewDecision: string;
  reviews: OverviewReview[];
  checks: OverviewCheck[];
  commits: OverviewCommit[];
  commitsTruncated: boolean;
  comments: OverviewComment[];
  commentsTruncated: boolean;
  inlineComments: OverviewInlineComment[];
}

export type InboxList = 'review-requested' | 'authored' | 'reviewed-by-me';

export interface InboxPR {
  owner: string;
  repo: string;
  number: number;
  title: string;
  author: string;
  updatedAt: string;
  isDraft: boolean;
  url: string;
  labels: string[];
  commentsCount: number;
}

export interface Config {
  repos: Record<string, string>;
  defaults: {
    provider?: 'claude' | 'codex';
    model: string;
    preset: string;
    focus_model?: string;
    notifications_enabled: boolean;
    notification_sound: boolean;
  };
  context_links?: ContextLink[];
}

export const tauriApi = {
  // GitHub
  fetchPRMetadata: (prUrl: string) =>
    invoke<PRMetadata>('fetch_pr_metadata', { prUrl }),

  fetchPRDiff: (owner: string, repo: string, number: number) =>
    invoke<string>('fetch_pr_diff', { owner, repo, number }),

  fetchFileContent: (owner: string, repo: string, fileRef: string, path: string, repoRoot: string | null) =>
    invoke<string>('fetch_file_content', { owner, repo, fileRef, path, repoRoot }),

  // Config
  loadConfig: () => invoke<Config>('load_config'),
  saveConfig: (config: Config) => invoke<void>('save_config', { config }),
  getRepoPath: (owner: string, repo: string) =>
    invoke<string | null>('get_repo_path', { owner, repo }),
  saveRepoPath: (owner: string, repo: string, path: string) =>
    invoke<void>('save_repo_path', { owner, repo, path }),

  // Context docs
  resolveContextLink: (owner: string, repo: string) =>
    invoke<ResolvedContextLink>('resolve_context_link', { owner, repo }),
  parseContextSections: (text: string) =>
    invoke<ContextSections>('parse_context_sections_cmd', { text }),
  applyContextEdits: (linkName: string, edits: ContextEdit[]) =>
    invoke<EditResult[]>('apply_context_edits', { linkName, edits }),

  // Worktree
  createWorktree: (repoPath: string, repoName: string, prNumber: number, branch: string) =>
    invoke<string>('create_worktree', { repoPath, repoName, prNumber, branch }),
  ensureWorktree: (repoPath: string, repoName: string, prNumber: number, branch: string, headSha: string) =>
    invoke<string>('ensure_worktree', { repoPath, repoName, prNumber, branch, headSha }),
  removeWorktree: (repoPath: string, worktreePath: string) =>
    invoke<void>('remove_worktree', { repoPath, worktreePath }),

  // Cache
  getCachedReview: (
    owner: string,
    repo: string,
    number: number,
    preset: string,
    sha: string,
    provider: 'claude' | 'codex',
    model: string
  ) => invoke<CachedReview | null>('get_cached_review', {
    owner,
    repo,
    number,
    preset,
    sha,
    provider,
    model,
  }),
  saveCachedReview: (
    owner: string,
    repo: string,
    number: number,
    preset: string,
    sha: string,
    provider: 'claude' | 'codex',
    model: string,
    reviewText: string,
    prMetadata: PRMetadata
  ) => invoke<void>('save_cached_review', {
    owner,
    repo,
    number,
    preset,
    sha,
    provider,
    model,
    reviewText,
    prMetadata,
  }),

  // Presets
  getAllPresets: () => invoke<Preset[]>('get_all_presets'),
  savePreset: (preset: Preset) => invoke<Preset>('save_preset', { preset }),
  deletePreset: (id: string) => invoke<void>('delete_preset', { id }),

  // Review
  startReview: (
    tabId: string,
    pr: PRMetadata,
    diff: string,
    provider: 'claude' | 'codex',
    model: string,
    presetId: string,
    worktreePath: string | null
  ) => invoke<string>('start_review', { tabId, pr, diff, provider, model, presetId, worktreePath }),

  // Chat
  sendChatMessage: (
    tabId: string,
    question: string,
    sessionId: string,
    provider: 'claude' | 'codex',
    model: string,
    worktreePath: string | null
  ) => invoke<void>('send_chat_message', { tabId, question, sessionId, provider, model, worktreePath }),

  startChatSession: (
    tabId: string,
    pr: PRMetadata,
    diff: string,
    reviewText: string,
    provider: 'claude' | 'codex',
    model: string,
    worktreePath: string | null
  ) => invoke<void>('start_chat_session', { tabId, pr, diff, reviewText, provider, model, worktreePath }),

  // A2UI
  convertToA2UI: (reviewText: string) =>
    invoke<object[]>('convert_to_a2ui', { reviewText }),

  // Inbox
  searchInbox: (list: InboxList) => invoke<InboxPR[]>('search_inbox', { list }),

  // PR overview (Summary tab)
  fetchPROverview: (owner: string, repo: string, number: number) =>
    invoke<PROverview>('fetch_pr_overview', { owner, repo, number }),

  // Focus
  runFocus: (
    pr: PRMetadata,
    diff: string,
    reviewText: string,
    focusModel: string,
    force: boolean
  ) => invoke<FocusResult>('run_focus', { pr, diff, reviewText, focusModel, force }),

  // PR Review
  submitReview: (
    owner: string,
    repo: string,
    number: number,
    headSha: string,
    verdict: string,
    body: string | undefined,
    comments: Array<{ path: string; line: number; body: string }>,
  ) => invoke<void>('submit_review', { owner, repo, number, headSha, verdict, body, comments }),

  // Tab-filtered event listeners
  onReviewChunkForTab: (tabId: string, callback: (chunk: string) => void): Promise<UnlistenFn> =>
    listen<{ tabId: string; text: string }>('review-chunk', (event) => {
      if (event.payload.tabId === tabId) callback(event.payload.text);
    }),

  onReviewCompleteForTab: (tabId: string, callback: () => void): Promise<UnlistenFn> =>
    listen<{ tabId: string }>('review-complete', (event) => {
      if (event.payload.tabId === tabId) callback();
    }),

  onReviewSessionIdForTab: (tabId: string, callback: (sessionId: string) => void): Promise<UnlistenFn> =>
    listen<{ tabId: string; sessionId: string }>('review-session-id', (event) => {
      if (event.payload.tabId === tabId) callback(event.payload.sessionId);
    }),

  onReviewCostForTab: (tabId: string, callback: (costUsd: number) => void): Promise<UnlistenFn> =>
    listen<{ tabId: string; costUsd: number }>('review-cost', (event) => {
      if (event.payload.tabId === tabId) callback(event.payload.costUsd);
    }),

  onChatChunkForTab: (tabId: string, callback: (chunk: string) => void): Promise<UnlistenFn> =>
    listen<{ tabId: string; text: string }>('chat-chunk', (event) => {
      if (event.payload.tabId === tabId) callback(event.payload.text);
    }),

  onChatCompleteForTab: (tabId: string, callback: () => void): Promise<UnlistenFn> =>
    listen<{ tabId: string }>('chat-complete', (event) => {
      if (event.payload.tabId === tabId) callback();
    }),
};
