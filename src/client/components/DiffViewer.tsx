import { DiffEditor, DiffOnMount, BeforeMount } from '@monaco-editor/react';
import { useReview } from '../context/ReviewContext';
import { useEffect, useState, useRef, useCallback } from 'react';
import { useTheme } from '../hooks/useTheme';
import { tauriApi } from '../hooks/useTauriApi';
import type { editor } from 'monaco-editor';
import { createRoot } from 'react-dom/client';
import { DiffCommentWidget } from './DiffCommentWidget';
import { useToast } from './ToastProvider';

// Dark editor colours match the app background (Paradev neutral theme, oklch(0.178 0 0) = #111111).
const APP_DARK = 'app-dark';
const defineAppTheme: BeforeMount = (monaco) => {
  monaco.editor.defineTheme(APP_DARK, {
    base: 'vs-dark',
    inherit: true,
    rules: [],
    colors: {
      'editor.background': '#111111',
      'editorGutter.background': '#111111',
      'diffEditor.border': '#262626',
    },
  });
};

export function DiffViewer() {
  const { prData, selectedFile, annotations, diffLines, scrollToAnnotation, addPendingComment, pendingReview, focusItems, focusVisible, focusTarget, consumeFocusTarget } = useReview();
  const { toast } = useToast();
  const { resolved } = useTheme();
  const [original, setOriginal] = useState('');
  const [modified, setModified] = useState('');
  const [language, setLanguage] = useState('plaintext');
  // File whose content `original`/`modified` hold. Differs from selectedFile while a fetch is running.
  const [loadedFile, setLoadedFile] = useState<string | null>(null);
  // The editor mounts after first render; effects that decorate it re-run once it is ready.
  const [editorReady, setEditorReady] = useState(false);

  const editorRef = useRef<editor.IStandaloneDiffEditor | null>(null);
  const decorationsRef = useRef<editor.IEditorDecorationsCollection | null>(null);
  const pendingDecorationsRef = useRef<editor.IEditorDecorationsCollection | null>(null);
  const focusDecorationsRef = useRef<editor.IEditorDecorationsCollection | null>(null);
  const widgetRef = useRef<editor.IContentWidget | null>(null);
  const widgetContainerRef = useRef<HTMLDivElement | null>(null);
  const widgetRootRef = useRef<ReturnType<typeof createRoot> | null>(null);

  const getPrefillForLine = useCallback((line: number): string | undefined => {
    if (!selectedFile) return undefined;
    const lines = annotations[selectedFile] || [];
    if (lines.includes(line)) {
      return `Consider reviewing this line as it was referenced in the AI analysis.`;
    }
    return undefined;
  }, [selectedFile, annotations, editorReady]);

  const removeWidget = useCallback(() => {
    if (widgetRef.current && editorRef.current) {
      const modifiedEditor = editorRef.current.getModifiedEditor();
      modifiedEditor.removeContentWidget(widgetRef.current);
      widgetRef.current = null;
    }
    if (widgetRootRef.current) {
      widgetRootRef.current.unmount();
      widgetRootRef.current = null;
    }
    if (widgetContainerRef.current) {
      widgetContainerRef.current = null;
    }
  }, []);

  const isCommentableLine = useCallback((line: number): boolean => {
    if (!selectedFile) return false;
    return diffLines[selectedFile]?.has(line) ?? false;
  }, [selectedFile, diffLines]);

  const showCommentWidget = useCallback((line: number) => {
    if (!editorRef.current || !selectedFile) return;

    if (!isCommentableLine(line)) {
      toast({
        title: 'Line not in diff',
        description: 'GitHub only accepts comments on lines within the PR diff.',
        variant: 'warning',
      });
      return;
    }

    removeWidget();

    const modifiedEditor = editorRef.current.getModifiedEditor();
    const container = document.createElement('div');
    widgetContainerRef.current = container;

    const prefill = getPrefillForLine(line);

    const root = createRoot(container);
    widgetRootRef.current = root;

    root.render(
      <DiffCommentWidget
        line={line}
        filePath={selectedFile}
        prefill={prefill}
        onSubmit={(body) => {
          addPendingComment({
            body,
            type: 'inline',
            path: selectedFile,
            line,
            source: prefill ? 'finding' : 'manual',
          });
          removeWidget();
        }}
        onCancel={() => {
          removeWidget();
        }}
      />
    );

    const widget: editor.IContentWidget = {
      getId: () => 'diff-comment-widget',
      getDomNode: () => container,
      getPosition: () => ({
        position: { lineNumber: line, column: 1 },
        preference: [1], // BELOW
      }),
    };

    widgetRef.current = widget;
    modifiedEditor.addContentWidget(widget);
  }, [selectedFile, addPendingComment, getPrefillForLine, removeWidget, isCommentableLine, toast]);

  useEffect(() => {
    if (!prData || !selectedFile) {
      setOriginal('');
      setModified('');
      setLoadedFile(null);
      return;
    }

    let cancelled = false;

    const fetchContents = async () => {
      try {
        let repoRoot: string | null = null;
        try {
          repoRoot = await tauriApi.getRepoPath(prData.owner, prData.repo);
        } catch {
          // No repo registered — will use gh api fallback
        }

        const [baseContent, headContent] = await Promise.all([
          tauriApi.fetchFileContent(prData.owner, prData.repo, prData.baseRef, selectedFile, repoRoot),
          tauriApi.fetchFileContent(prData.owner, prData.repo, prData.headRef, selectedFile, repoRoot),
        ]);

        if (cancelled) return;

        setOriginal(baseContent || '');
        setModified(headContent || '');
        setLoadedFile(selectedFile);

        const ext = selectedFile.split('.').pop()?.toLowerCase() || '';
        const langMap: Record<string, string> = {
          ts: 'typescript', tsx: 'typescript',
          js: 'javascript', jsx: 'javascript',
          py: 'python', go: 'go', rs: 'rust',
          java: 'java', cpp: 'cpp', c: 'c',
          md: 'markdown', json: 'json',
          yaml: 'yaml', yml: 'yaml',
          css: 'css', html: 'html', sql: 'sql',
        };
        setLanguage(langMap[ext] || 'plaintext');
      } catch (error) {
        console.error('Failed to fetch file contents:', error);
      }
    };

    fetchContents();
    return () => { cancelled = true; };
  }, [prData, selectedFile]);

  const handleMount: DiffOnMount = (editor) => {
    editorRef.current = editor;
    setEditorReady(true);

    const modifiedEditor = editor.getModifiedEditor();
    modifiedEditor.onMouseDown((e) => {
      if (!selectedFile) return;
      const lineNumber = e.target.position?.lineNumber;
      if (!lineNumber) return;

      // Handle glyph margin clicks (type 2 = GUTTER_GLYPH_MARGIN)
      if (e.target.type === 2) {
        showCommentWidget(lineNumber);
        return;
      }

      const lines = annotations[selectedFile] || [];
      if (lines.includes(lineNumber)) {
        scrollToAnnotation(selectedFile, lineNumber);
      }
    });
  };

  useEffect(() => {
    if (!editorRef.current || !selectedFile) return;

    const modifiedEditor = editorRef.current.getModifiedEditor();
    const lines = annotations[selectedFile] || [];

    if (decorationsRef.current) {
      decorationsRef.current.clear();
    }

    if (lines.length === 0) return;

    const decorations: editor.IModelDeltaDecoration[] = lines.map(line => ({
      range: { startLineNumber: line, startColumn: 1, endLineNumber: line, endColumn: 1 },
      options: {
        isWholeLine: true,
        className: 'annotation-highlight',
        glyphMarginClassName: 'annotation-glyph',
        glyphMarginHoverMessage: { value: 'Referenced in review' },
        overviewRuler: {
          color: '#8b5cf6',
          position: 1,
        },
      },
    }));

    decorationsRef.current = modifiedEditor.createDecorationsCollection(decorations);
  }, [selectedFile, annotations]);

  useEffect(() => {
    if (!editorRef.current || !selectedFile) return;

    const modifiedEditor = editorRef.current.getModifiedEditor();
    const inlineComments = pendingReview.comments.filter(
      (c) => c.type === 'inline' && c.path === selectedFile && c.line
    );

    if (pendingDecorationsRef.current) {
      pendingDecorationsRef.current.clear();
    }

    if (inlineComments.length === 0) return;

    const decorations: editor.IModelDeltaDecoration[] = inlineComments.map((comment) => ({
      range: {
        startLineNumber: comment.line!,
        startColumn: 1,
        endLineNumber: comment.line!,
        endColumn: 1,
      },
      options: {
        isWholeLine: true,
        className: 'pending-comment-highlight',
        glyphMarginClassName: 'pending-comment-glyph',
        glyphMarginHoverMessage: { value: 'Pending review comment' },
      },
    }));

    pendingDecorationsRef.current = modifiedEditor.createDecorationsCollection(decorations);
  }, [selectedFile, pendingReview.comments, editorReady]);

  // Focus highlights: most important added lines, two tiers
  useEffect(() => {
    if (!editorRef.current || !selectedFile) return;

    const modifiedEditor = editorRef.current.getModifiedEditor();
    focusDecorationsRef.current?.clear();
    if (loadedFile !== selectedFile) return;

    if (!focusVisible || !focusItems) return;
    const items = focusItems.filter((item) => item.file === selectedFile);
    if (items.length === 0) return;

    const colors = { high: '#f59e0b', medium: '#38bdf8' } as const;
    const labels = { high: 'High', medium: 'Medium' } as const;
    const decorations: editor.IModelDeltaDecoration[] = items.map((item) => ({
      range: { startLineNumber: item.start, startColumn: 1, endLineNumber: item.end, endColumn: 1 },
      options: {
        isWholeLine: true,
        className: `focus-${item.tier}`,
        glyphMarginClassName: `focus-glyph-${item.tier}`,
        glyphMarginHoverMessage: { value: `**Focus (${labels[item.tier]})** — ${item.reason}` },
        overviewRuler: { color: colors[item.tier], position: 1 },
      },
    }));

    focusDecorationsRef.current = modifiedEditor.createDecorationsCollection(decorations);
  }, [selectedFile, loadedFile, focusItems, focusVisible, modified, editorReady]);

  // Jump to a Focus item picked in the panel (waits until the file content is loaded)
  useEffect(() => {
    if (!editorRef.current || !focusTarget || focusTarget.file !== selectedFile || loadedFile !== selectedFile || !modified) return;
    editorRef.current.getModifiedEditor().revealLineInCenter(focusTarget.start);
    consumeFocusTarget();
  }, [focusTarget, selectedFile, loadedFile, modified, editorReady, consumeFocusTarget]);

  // Cleanup widget when file changes
  useEffect(() => {
    removeWidget();
  }, [selectedFile, removeWidget]);

  if (!prData || !selectedFile) {
    return (
      <div className="flex items-center justify-center h-full text-text-muted text-sm">
        <div className="text-center">
          <div className="text-2xl mb-2 opacity-30">&#8644;</div>
          <div>Select a file to view diff</div>
        </div>
      </div>
    );
  }

  return (
    <DiffEditor
      original={original}
      modified={modified}
      language={language}
      theme={resolved === 'light' ? 'vs' : APP_DARK}
      beforeMount={defineAppTheme}
      onMount={handleMount}
      options={{
        readOnly: true,
        minimap: { enabled: false },
        fontSize: 13,
        lineHeight: 20,
        padding: { top: 12 },
        scrollBeyondLastLine: false,
        renderSideBySide: true,
        stickyScroll: { enabled: false },
        glyphMargin: true,
      }}
    />
  );
}
