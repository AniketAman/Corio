import { invoke } from '@tauri-apps/api/core';

/**
 * Opens an http(s) link in the system browser. Never navigate the app window itself:
 * a plain link click would replace the whole UI with the web page.
 */
export function openExternal(url: string): void {
  if (!/^https?:\/\//i.test(url)) return;
  invoke('plugin:shell|open', { path: url }).catch(() => {
    window.open(url, '_blank', 'noopener,noreferrer');
  });
}
