import { useCallback, useEffect, useState } from 'react';
import {
  AlertCircle,
  CheckCircle2,
  Eye,
  EyeOff,
  KeyRound,
  RefreshCw,
  Sparkles,
  Trash2,
} from 'lucide-react';
import { getErrorMessage, nexusApi } from '../../services/api';
import type { AiConfig, AiHealth, ProviderConfigInfo } from '../../types/models';

interface AiApiSectionProps {
  onNotify: (msg: string) => void;
}

const FALLBACK_GEMINI_MODELS = [
  'gemini-3.5-flash-lite',
  'gemini-3.5-flash',
  'gemini-2.5-flash',
  'gemini-2.5-flash-lite',
];

export function AiApiSection({ onNotify }: AiApiSectionProps) {
  const [providers, setProviders] = useState<ProviderConfigInfo[]>([]);
  const [activeTab, setActiveTab] = useState<string>('gemini');
  const [keyInputs, setKeyInputs] = useState<Record<string, string>>({});
  const [showKey, setShowKey] = useState(false);
  const [savingProvider, setSavingProvider] = useState<string | null>(null);
  const [removingProvider, setRemovingProvider] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  // Default Gemini Fast/Deep model settings
  const [config, setConfig] = useState<AiConfig | null>(null);
  const [health, setHealth] = useState<AiHealth | null>(null);
  const [fastModel, setFastModel] = useState('gemini-3.5-flash-lite');
  const [deepModel, setDeepModel] = useState('gemini-3.5-flash-lite');
  const [savingModels, setSavingModels] = useState(false);
  const [checking, setChecking] = useState(false);

  const loadState = useCallback(async () => {
    try {
      const [list, cfg] = await Promise.all([
        nexusApi.listProviderConfigs(),
        nexusApi.getAiConfig(),
      ]);
      setProviders(list);
      setConfig(cfg);
      setFastModel(cfg.fastModel);
      setDeepModel(cfg.deepModel);
      if (cfg.apiKeyConfigured) {
        setChecking(true);
        try {
          const h = await nexusApi.checkAiHealth(cfg.fastModel);
          setHealth(h);
        } catch {
          // ignore
        } finally {
          setChecking(false);
        }
      } else {
        setHealth(null);
      }
    } catch {
      // Ignore outside Tauri runtime
    }
  }, []);

  useEffect(() => {
    void loadState();
  }, [loadState]);

  const activeProvider =
    providers.find((p) => p.id === activeTab) ?? providers[0] ?? null;
  const activeKeyInput = keyInputs[activeTab] ?? '';

  const handleSaveKey = async (providerId: string, label: string) => {
    const trimmed = (keyInputs[providerId] ?? '').trim();
    if (!trimmed) {
      setError(`Please paste your ${label} API key.`);
      return;
    }
    setSavingProvider(providerId);
    setError(null);
    try {
      const models = await nexusApi.saveProviderApiKey(providerId, trimmed);
      setKeyInputs((prev) => ({ ...prev, [providerId]: '' }));
      setShowKey(false);
      await loadState();
      onNotify(`${label} API key verified & saved (${models.length} models ready)!`);
    } catch (err) {
      setError(getErrorMessage(err));
    } finally {
      setSavingProvider(null);
    }
  };

  const handleRemoveKey = async (providerId: string, label: string) => {
    setRemovingProvider(providerId);
    setError(null);
    try {
      await nexusApi.clearProviderApiKey(providerId);
      await loadState();
      onNotify(`${label} API key removed.`);
    } catch (err) {
      setError(getErrorMessage(err));
    } finally {
      setRemovingProvider(null);
    }
  };

  const handleSaveGeminiModels = async () => {
    setSavingModels(true);
    setError(null);
    try {
      const cfg = await nexusApi.saveAiModels(fastModel, deepModel);
      setConfig(cfg);
      if (cfg.apiKeyConfigured) {
        const h = await nexusApi.checkAiHealth(cfg.fastModel);
        setHealth(h);
      }
      onNotify('Default models updated.');
    } catch (err) {
      setError(getErrorMessage(err));
    } finally {
      setSavingModels(false);
    }
  };

  const geminiModelOptions = Array.from(
    new Set([
      ...(health?.availableModels ?? []),
      ...FALLBACK_GEMINI_MODELS,
      fastModel,
      deepModel,
    ])
  ).filter(Boolean);

  const modelsDirty =
    config != null &&
    (fastModel !== config.fastModel || deepModel !== config.deepModel);

  const configuredCount = providers.filter((p) => p.configured).length;

  return (
    <section className="rounded-[24px] border border-white/20 bg-white/[0.08] p-5 backdrop-blur-xl">
      <div className="flex flex-wrap items-start justify-between gap-3">
        <div className="flex items-start gap-3">
          <div className="flex h-10 w-10 shrink-0 items-center justify-center rounded-2xl border border-[#A9BCE1]/30 bg-[#A9BCE1]/15 text-[#A9BCE1]">
            <Sparkles className="h-5 w-5" />
          </div>
          <div>
            <h2 className="text-[16px] font-semibold text-white">
              AI Providers &amp; API Keys
            </h2>
            <p className="mt-0.5 text-[12.5px] text-white/60">
              Add keys for Gemini, Groq, OpenAI, or OpenRouter — switch models right inside chat. Stored encrypted in Windows Credential Manager.
            </p>
          </div>
        </div>
        <span className="inline-flex items-center gap-1.5 rounded-full border border-white/15 bg-white/[0.06] px-2.5 py-1 text-[11.5px] font-medium text-white/80">
          {configuredCount} / {providers.length || 4} connected
        </span>
      </div>

      {/* Provider Tabs */}
      <div className="mt-4 flex flex-wrap gap-1.5">
        {providers.map((p) => {
          const selected = p.id === activeTab;
          return (
            <button
              key={p.id}
              type="button"
              onClick={() => {
                setActiveTab(p.id);
                setError(null);
                setShowKey(false);
              }}
              className={`inline-flex cursor-pointer items-center gap-1.5 rounded-full border px-3 py-1.5 text-[12px] font-medium transition ${
                selected
                  ? 'border-[#A9BCE1]/50 bg-[#A9BCE1]/20 text-white'
                  : 'border-white/12 bg-white/[0.04] text-white/65 hover:bg-white/[0.08] hover:text-white'
              }`}
            >
              <span
                className={`h-1.5 w-1.5 rounded-full ${
                  p.configured ? 'bg-emerald-400' : 'bg-white/25'
                }`}
              />
              {p.label}
            </button>
          );
        })}
      </div>

      {activeProvider && (
        <div className="mt-4 space-y-3 rounded-[18px] border border-white/12 bg-black/20 p-4">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <div>
              <p className="text-[13.5px] font-semibold text-white">
                {activeProvider.label}
              </p>
              <p className="text-[11.5px] text-white/50">
                Default: <code>{activeProvider.defaultModel}</code>
              </p>
            </div>
            <span
              className={`inline-flex items-center gap-1.5 rounded-full border px-2.5 py-0.5 text-[11px] font-medium ${
                activeProvider.configured
                  ? 'border-emerald-400/30 bg-emerald-400/15 text-emerald-200'
                  : 'border-white/15 bg-white/[0.06] text-white/60'
              }`}
            >
              {activeProvider.configured ? (
                <>
                  <CheckCircle2 className="h-3.5 w-3.5" />
                  Connected
                </>
              ) : (
                'Not configured'
              )}
            </span>
          </div>

          {activeProvider.configured && (
            <div className="flex flex-wrap items-center justify-between gap-2 rounded-[12px] border border-white/10 bg-white/[0.04] px-3 py-2">
              <div className="flex items-center gap-2 text-[12px] text-white/75">
                <KeyRound className="h-3.5 w-3.5 text-[#A9BCE1]" />
                <span>Saved key:</span>
                <code className="rounded bg-white/10 px-2 py-0.5 text-[11.5px] text-white">
                  {activeProvider.maskedKey ?? '••••••••'}
                </code>
              </div>
              <button
                type="button"
                onClick={() => void handleRemoveKey(activeProvider.id, activeProvider.label)}
                disabled={removingProvider === activeProvider.id}
                className="inline-flex cursor-pointer items-center gap-1 rounded-full border border-rose-400/30 bg-rose-400/10 px-2.5 py-1 text-[11px] font-medium text-rose-200 hover:bg-rose-400/20 disabled:opacity-50"
              >
                <Trash2 className="h-3 w-3" />
                Remove
              </button>
            </div>
          )}

          <div className="flex flex-col gap-2 sm:flex-row">
            <div className="relative flex-1">
              <input
                type={showKey ? 'text' : 'password'}
                value={activeKeyInput}
                onChange={(e) =>
                  setKeyInputs((prev) => ({
                    ...prev,
                    [activeProvider.id]: e.target.value,
                  }))
                }
                onKeyDown={(e) => {
                  if (e.key === 'Enter' && activeKeyInput.trim()) {
                    void handleSaveKey(activeProvider.id, activeProvider.label);
                  }
                }}
                placeholder={
                  activeProvider.configured
                    ? `Paste a new ${activeProvider.label} key to replace…`
                    : `Paste your ${activeProvider.label} API key (${activeProvider.keyPlaceholder})`
                }
                className="w-full rounded-[12px] border border-white/15 bg-black/30 px-3.5 py-2 pr-9 text-[12.5px] text-white placeholder-white/40 outline-none focus:border-[#A9BCE1]/60"
              />
              <button
                type="button"
                onClick={() => setShowKey((prev) => !prev)}
                className="absolute right-2.5 top-1/2 -translate-y-1/2 cursor-pointer text-white/45 hover:text-white"
              >
                {showKey ? <EyeOff className="h-4 w-4" /> : <Eye className="h-4 w-4" />}
              </button>
            </div>
            <button
              type="button"
              onClick={() => void handleSaveKey(activeProvider.id, activeProvider.label)}
              disabled={savingProvider === activeProvider.id || !activeKeyInput.trim()}
              className="cursor-pointer rounded-[12px] border border-[#A9BCE1]/40 bg-[#A9BCE1]/20 px-4 py-2 text-[12.5px] font-medium text-white transition hover:bg-[#A9BCE1]/30 disabled:cursor-not-allowed disabled:opacity-45"
            >
              {savingProvider === activeProvider.id ? 'Verifying…' : 'Save & Verify'}
            </button>
          </div>

          <div className="flex items-center justify-between text-[11px] text-white/45">
            <span>
              Get key:{' '}
              <a
                href={activeProvider.keyUrl}
                target="_blank"
                rel="noreferrer"
                className="text-[#A9BCE1] underline decoration-[#A9BCE1]/40 underline-offset-2 hover:text-white"
              >
                {activeProvider.keyUrl.replace('https://', '')}
              </a>
            </span>
            {activeProvider.id === 'gemini' && checking && (
              <span className="inline-flex items-center gap-1">
                <RefreshCw className="h-3 w-3 animate-spin" /> Syncing models…
              </span>
            )}
          </div>

          {activeProvider.id === 'gemini' && (
            <div className="grid grid-cols-1 gap-3 border-t border-white/10 pt-3 sm:grid-cols-2">
              <label className="flex flex-col gap-1 text-[11.5px] text-white/70">
                <span>Default Fast Model</span>
                <select
                  value={fastModel}
                  onChange={(e) => setFastModel(e.target.value)}
                  className="rounded-[10px] border border-white/15 bg-[#1B2230] px-2.5 py-1.5 text-[12px] text-white outline-none focus:border-[#A9BCE1]/60"
                >
                  {geminiModelOptions.map((m) => (
                    <option key={m} value={m}>
                      {m}
                    </option>
                  ))}
                </select>
              </label>
              <label className="flex flex-col gap-1 text-[11.5px] text-white/70">
                <span>Default Deep Model</span>
                <select
                  value={deepModel}
                  onChange={(e) => setDeepModel(e.target.value)}
                  className="rounded-[10px] border border-white/15 bg-[#1B2230] px-2.5 py-1.5 text-[12px] text-white outline-none focus:border-[#A9BCE1]/60"
                >
                  {geminiModelOptions.map((m) => (
                    <option key={m} value={m}>
                      {m}
                    </option>
                  ))}
                </select>
              </label>
              {modelsDirty && (
                <div className="flex justify-end sm:col-span-2">
                  <button
                    type="button"
                    onClick={() => void handleSaveGeminiModels()}
                    disabled={savingModels}
                    className="cursor-pointer rounded-full border border-[#A9BCE1]/40 bg-[#A9BCE1]/20 px-4 py-1 text-[11.5px] font-medium text-white hover:bg-[#A9BCE1]/30 disabled:opacity-50"
                  >
                    {savingModels ? 'Saving…' : 'Save Model Selection'}
                  </button>
                </div>
              )}
            </div>
          )}
        </div>
      )}

      {error && (
        <div className="mt-3 flex items-start gap-2 rounded-[12px] border border-rose-400/30 bg-rose-400/10 px-3 py-2 text-[12px] text-rose-200">
          <AlertCircle className="mt-0.5 h-4 w-4 shrink-0" />
          <span>{error}</span>
        </div>
      )}
    </section>
  );
}
