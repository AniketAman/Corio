import { createContext, createElement, ReactNode, useCallback, useContext, useEffect, useState } from 'react';
import { tauriApi, Config, ContextLink } from './useTauriApi';

export type ProviderId = 'claude' | 'codex';
export type ModelId = 'opus' | 'sonnet' | 'haiku' | 'gpt-5.6-luna' | 'gpt-5.6-terra' | 'gpt-5.6-sol';

export interface ModelOption {
  id: ModelId;
  label: string;
  subtitle: string;
}

export const PROVIDER_MODELS: Record<ProviderId, readonly ModelOption[]> = {
  claude: [
    { id: 'opus', label: 'Opus', subtitle: 'Most capable' },
    { id: 'sonnet', label: 'Sonnet', subtitle: 'Balanced' },
    { id: 'haiku', label: 'Haiku', subtitle: 'Fast' },
  ],
  codex: [
    { id: 'gpt-5.6-luna', label: 'GPT-5.6 Luna', subtitle: 'Fast' },
    { id: 'gpt-5.6-terra', label: 'GPT-5.6 Terra', subtitle: 'Balanced' },
    { id: 'gpt-5.6-sol', label: 'GPT-5.6 Sol', subtitle: 'Most capable' },
  ],
};

export type FocusModelId = 'haiku' | 'sonnet' | 'opus';

export const FOCUS_MODELS: readonly ModelOption[] = [
  { id: 'haiku', label: 'Haiku', subtitle: 'Fast, cheap' },
  { id: 'sonnet', label: 'Sonnet', subtitle: 'Balanced' },
  { id: 'opus', label: 'Opus', subtitle: 'Most capable' },
];

export interface Settings {
  provider: ProviderId;
  model: ModelId;
  focusModel: FocusModelId;
  defaultPresetId: string;
  notificationsEnabled: boolean;
  notificationSound: boolean;
}

const MODEL_TO_FULL: Record<ModelId, string> = {
  opus: 'global.anthropic.claude-opus-5-5',
  sonnet: 'global.anthropic.claude-sonnet-5-5',
  haiku: 'global.anthropic.claude-haiku-5-5',
  'gpt-5.6-luna': 'openai.gpt-5.6-luna',
  'gpt-5.6-terra': 'openai.gpt-5.6-terra',
  'gpt-5.6-sol': 'openai.gpt-5.6-sol',
};

const FULL_TO_MODEL: Record<string, ModelId> = {
  ...Object.fromEntries(Object.entries(MODEL_TO_FULL).map(([k, v]) => [v, k as ModelId])),
  // Saved by older versions that pinned Haiku 4.5.
  'claude-haiku-4-5-20251001': 'haiku',
  // Saved by older versions that pinned Opus 4.6.
  'claude-opus-4-6-20250925': 'opus',
};

export function getFullModelId(model: ModelId): string {
  return MODEL_TO_FULL[model];
}

function configToSettings(config: Config): Settings {
  const provider = config.defaults.provider ?? 'claude';
  const fullModel = config.defaults.model;
  const model = FULL_TO_MODEL[fullModel] ?? (provider === 'codex' ? 'gpt-5.6-terra' : 'sonnet');
  const focusModel: FocusModelId =
    config.defaults.focus_model === 'sonnet' || config.defaults.focus_model === 'opus'
      ? config.defaults.focus_model
      : 'haiku';
  return {
    provider,
    model,
    focusModel,
    defaultPresetId: config.defaults.preset,
    notificationsEnabled: config.defaults.notifications_enabled,
    notificationSound: config.defaults.notification_sound,
  };
}

interface SettingsContextValue {
  settings: Settings;
  updateSettings: (patch: Partial<Settings>) => Promise<void>;
  contextLinks: ContextLink[];
  updateContextLinks: (links: ContextLink[]) => Promise<void>;
  loading: boolean;
}

function useSettingsState(): SettingsContextValue {
  const [settings, setSettings] = useState<Settings>({
    provider: 'claude',
    model: 'sonnet',
    focusModel: 'haiku',
    defaultPresetId: 'review',
    notificationsEnabled: true,
    notificationSound: false,
  });
  const [loading, setLoading] = useState(true);
  const [configRef, setConfigRef] = useState<Config | null>(null);
  const [loadError, setLoadError] = useState<string | null>(null);

  useEffect(() => {
    tauriApi.loadConfig().then((config) => {
      setConfigRef(config);
      setSettings(configToSettings(config));
      setLoading(false);
    }).catch((err) => {
      setLoadError(String(err));
      setLoading(false);
    });
  }, []);

  const updateSettings = useCallback(async (patch: Partial<Settings>) => {
    const previous = settings;
    const next = { ...settings, ...patch };
    setSettings(next);

    // Read-modify-write: repo paths may have changed on disk since load.
    let config: Config;
    try {
      config = await tauriApi.loadConfig();
    } catch (err) {
      setSettings(previous); // nothing saved; undo optimistic update
      throw err;
    }
    const updated: Config = {
      ...config,
      defaults: {
        ...config.defaults,
        provider: next.provider,
        model: MODEL_TO_FULL[next.model],
        focus_model: next.focusModel,
        preset: next.defaultPresetId,
        notifications_enabled: next.notificationsEnabled,
        notification_sound: next.notificationSound,
      },
    };
    setConfigRef(updated);
    await tauriApi.saveConfig(updated);
  }, [settings]);

  const updateContextLinks = useCallback(async (links: ContextLink[]) => {
    if (loadError || !configRef) {
      throw new Error(`Settings did not load, so context links cannot be saved safely${loadError ? `: ${loadError}` : ''}`);
    }
    const config = await tauriApi.loadConfig();
    const updated: Config = { ...config, context_links: links };
    setConfigRef(updated);
    await tauriApi.saveConfig(updated);
  }, [loadError, configRef]);

  const contextLinks = configRef?.context_links ?? [];

  return { settings, updateSettings, contextLinks, updateContextLinks, loading };
}

const SettingsContext = createContext<SettingsContextValue | null>(null);

export function SettingsProvider({ children }: { children: ReactNode }) {
  const value = useSettingsState();
  return createElement(SettingsContext.Provider, { value }, children);
}

export function useSettings(): SettingsContextValue {
  const context = useContext(SettingsContext);
  if (!context) {
    throw new Error('useSettings must be used within SettingsProvider');
  }
  return context;
}
