import { useState } from 'react';
import { useReview } from '../context/ReviewContext';
import { useTabs } from '../context/TabsContext';
import { tauriApi } from '../hooks/useTauriApi';
import { Button } from './ui/button';
import { Textarea } from './ui/textarea';
import ReactMarkdown from 'react-markdown';
import { getFullModelId, useSettings } from '../hooks/useSettings';

function ThinkingDots({ label = 'Thinking' }: { label?: string }) {
  return (
    <span className="inline-flex items-center gap-1.5 py-1 text-text-muted" role="status" aria-label="Assistant is thinking">
      <span className="text-xs">{label}</span>
      <span className="inline-flex gap-1">
        {[0, 150, 300].map((delay) => (
          <span
            key={delay}
            className="w-1.5 h-1.5 rounded-full bg-accent animate-bounce"
            style={{ animationDelay: `${delay}ms` }}
          />
        ))}
      </span>
    </span>
  );
}

function ChatBubble({
  role,
  streaming,
  children,
}: {
  role: 'user' | 'assistant';
  streaming?: boolean;
  children: React.ReactNode;
}) {
  const isUser = role === 'user';
  return (
    <div className={`flex ${isUser ? 'justify-end' : 'justify-start'}`}>
      <div
        className={`max-w-[88%] px-3 py-2 rounded-[var(--radius)] shadow-sm ${
          isUser
            ? 'bg-accent text-accent-foreground rounded-br-sm'
            : 'bg-surface-elevated border border-border border-l-2 border-l-accent rounded-bl-sm'
        } ${streaming ? 'opacity-90' : ''}`}
      >
        <div
          className={`text-[10px] uppercase tracking-wider mb-1 font-semibold flex items-center gap-1.5 ${
            isUser ? 'text-accent-foreground/70' : 'text-accent'
          }`}
        >
          {isUser ? 'You' : 'Assistant'}
          {streaming && <span className="w-1 h-1 rounded-full bg-accent animate-pulse" />}
        </div>
        <div className={`text-[13px] leading-relaxed ${isUser ? 'text-accent-foreground' : 'text-text-secondary prose-review'}`}>
          {children}
        </div>
      </div>
    </div>
  );
}

export function ChatPanel() {
  const [input, setInput] = useState('');
  const { chatHistory, addChatMessage, sessionId, setSessionId, explanation, prData } = useReview();
  const { activeTabId, activeTab, updateTab } = useTabs();
  const { settings } = useSettings();
  const fullModelId = getFullModelId(settings.model);
  const [sending, setSending] = useState(false);
  const [streamingMessage, setStreamingMessage] = useState('');
  const [preparingRepo, setPreparingRepo] = useState(false);

  const isReady = !!explanation;

  // Repo-mode reviews remove their worktree when done, so recreate it (same
  // path, reviewed commit) to give the chat file access. Null = standalone.
  const ensureRepoWorktree = async (tabId: string): Promise<string | null> => {
    if (!prData) return null;
    try {
      const repoPath = activeTab.repoPath ?? await tauriApi.getRepoPath(prData.owner, prData.repo);
      if (!repoPath) return null;
      setPreparingRepo(true);
      const worktreePath = await tauriApi.ensureWorktree(
        repoPath, prData.repo, prData.number, prData.headRef, prData.headSha
      );
      updateTab(tabId, { repoPath, worktreePath });
      return worktreePath;
    } catch (error) {
      console.error('Chat worktree unavailable, continuing without repo access:', error);
      return null;
    } finally {
      setPreparingRepo(false);
    }
  };

  const handleSend = async () => {
    if (!input.trim() || !isReady || sending) return;

    const question = input.trim();
    setInput('');
    setSending(true);
    setStreamingMessage('');

    // Capture tabId at start of this send flow
    const tabId = activeTabId;

    addChatMessage({
      role: 'user',
      content: question,
      timestamp: Date.now()
    });

    let assistantMessage = '';

    try {
      const worktreePath = await ensureRepoWorktree(tabId);

      // If no session exists (cached review), create one with review context
      let activeSessionId = sessionId;
      if (!activeSessionId && prData && explanation) {
        const diff = await tauriApi.fetchPRDiff(prData.owner, prData.repo, prData.number);

        // Start a new session with context, listen for session ID
        const sessionUnlisten = await tauriApi.onReviewSessionIdForTab(tabId, (sid) => {
          activeSessionId = sid;
          setSessionId(sid);
          sessionUnlisten();
        });

        // Wait for the seed call to create the session and complete
        let unlistenSeedComplete: (() => void) | undefined;
        const completePromise = new Promise<void>((resolve) => {
          tauriApi
            .onReviewCompleteForTab(tabId, () => {
              unlistenSeedComplete?.();
              resolve();
            })
            .then((unlisten) => { unlistenSeedComplete = unlisten; });
        });

        // Seed a session with the review on screen instead of rerunning one.
        await tauriApi.startChatSession(
          tabId,
          prData,
          diff,
          explanation,
          settings.provider,
          fullModelId,
          worktreePath
        );

        await completePromise;
      }

      if (!activeSessionId) {
        throw new Error('No session available');
      }

      const unlistenChunk = await tauriApi.onChatChunkForTab(tabId, (chunk) => {
        assistantMessage += chunk;
        setStreamingMessage(assistantMessage);
      });

      const unlistenComplete = await tauriApi.onChatCompleteForTab(tabId, () => {
        unlistenChunk();
        unlistenComplete();
        addChatMessage({ role: 'assistant', content: assistantMessage, timestamp: Date.now() });
        setStreamingMessage('');
        setSending(false);
      });

      await tauriApi.sendChatMessage(
        tabId,
        question,
        activeSessionId,
        settings.provider,
        fullModelId,
        worktreePath
      );
    } catch (error) {
      console.error('Chat failed:', error);
      setStreamingMessage('');
      setSending(false);
    }
  };

  return (
    <div className="flex flex-col h-full">
      <div className="flex-1 overflow-y-auto p-3">
        {chatHistory.length === 0 && !streamingMessage && !sending ? (
          <div className="text-text-muted text-xs">
            Ask questions about the code changes...
          </div>
        ) : (
          <div className="space-y-3">
            {chatHistory.map((msg, i) => (
              <ChatBubble key={i} role={msg.role}>
                {msg.role === 'assistant' ? (
                  <ReactMarkdown>{msg.content}</ReactMarkdown>
                ) : (
                  <span className="whitespace-pre-wrap">{msg.content}</span>
                )}
              </ChatBubble>
            ))}
            {streamingMessage && (
              <ChatBubble role="assistant" streaming>
                <ReactMarkdown>{streamingMessage}</ReactMarkdown>
              </ChatBubble>
            )}
            {sending && !streamingMessage && (
              <ChatBubble role="assistant">
                <ThinkingDots label={preparingRepo ? 'Preparing repo' : 'Thinking'} />
              </ChatBubble>
            )}
          </div>
        )}
      </div>
      <div className="p-3 border-t border-border-subtle">
        <div className="flex gap-2 items-end">
          <Textarea
            value={input}
            onChange={(e) => setInput(e.target.value)}
            placeholder="Ask a question... (⌘+Enter to send)"
            disabled={!isReady || sending}
            rows={2}
            className="flex-1 min-h-[52px] max-h-40 resize-y font-sans text-xs"
            onKeyDown={(e) => {
              // Enter inserts a newline; only Cmd/Ctrl+Enter submits.
              if (e.key === 'Enter' && (e.metaKey || e.ctrlKey) && !e.nativeEvent.isComposing) {
                e.preventDefault();
                handleSend();
              }
            }}
          />
          <Button
            onClick={handleSend}
            disabled={!isReady || sending || !input.trim()}
            size="sm"
          >
            Send
          </Button>
        </div>
      </div>
    </div>
  );
}
