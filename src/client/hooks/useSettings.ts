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

export interface Settings {
  provider: ProviderId;
  model: ModelId;
  defaultPresetId: string;
  notificationsEnabled: boolean;
  notificationSound: boolean;
}

const MODEL_TO_FULL: Record<ModelId, string> = {
  opus: 'claude-opus-4-6-20250925',
  sonnet: 'global.anthropic.claude-sonnet-5-5',
  haiku: 'claude-haiku-4-5-20251001',
  'gpt-5.6-luna': 'openai.gpt-5.6-luna',
  'gpt-5.6-terra': 'openai.gpt-5.6-terra',
  'gpt-5.6-sol': 'openai.gpt-5.6-sol',
};

const FULL_TO_MODEL: Record<string, ModelId> = Object.fromEntries(
  Object.entries(MODEL_TO_FULL).map(([k, v]) => [v, k as ModelId])
);

export function getFullModelId(model: ModelId): string {
  return MODEL_TO_FULL[model];
}

function configToSettings(config: Config): Settings {
  const provider = config.defaults.provider ?? 'claude';
  const fullModel = config.defaults.model;
  const model = FULL_TO_MODEL[fullModel] ?? (provider === 'codex' ? 'gpt-5.6-terra' : 'sonnet');
  return {
    provider,
    model,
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
    defaultPresetId: 'review',
    notificationsEnabled: true,
    notificationSound: false,
  });
  const [loading, setLoading] = useState(true);
  const [configRef, setConfigRef] = useState<Config | null>(null);

  useEffect(() => {
    tauriApi.loadConfig().then((config) => {
      setConfigRef(config);
      setSettings(configToSettings(config));
      setLoading(false);
    });
  }, []);

  const updateSettings = useCallback(async (patch: Partial<Settings>) => {
    const next = { ...settings, ...patch };
    setSettings(next);

    const config = configRef ?? {
      repos: {},
      defaults: {
        provider: 'claude' as const,
        model: '',
        preset: '',
        notifications_enabled: true,
        notification_sound: false,
      },
      context_links: [],
    };
    const updated: Config = {
      ...config,
      defaults: {
        ...config.defaults,
        provider: next.provider,
        model: MODEL_TO_FULL[next.model],
        preset: next.defaultPresetId,
        notifications_enabled: next.notificationsEnabled,
        notification_sound: next.notificationSound,
      },
    };
    setConfigRef(updated);
    await tauriApi.saveConfig(updated);
  }, [settings, configRef]);

  const updateContextLinks = useCallback(async (links: ContextLink[]) => {
    if (!configRef) return; // config not loaded: saving would erase repos/defaults
    const updated: Config = { ...configRef, context_links: links };
    setConfigRef(updated);
    await tauriApi.saveConfig(updated);
  }, [configRef]);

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
