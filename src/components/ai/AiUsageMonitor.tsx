import { useCallback, useEffect, useLayoutEffect, useRef, useState } from 'react';
import { createPortal } from 'react-dom';
import { AnimatePresence, motion } from 'motion/react';
import { ChevronDown, ChevronUp, Gauge, RefreshCw } from 'lucide-react';
import { nexusApi } from '../../services/api';
import type { AiHealth, AiUsageSummary, ProviderRateLimit } from '../../types/models';

interface AiUsageMonitorProps {
  health: AiHealth | null;
  usage: AiUsageSummary | null;
  onRefreshHealth: () => void;
}

type PeriodKey = 'today' | 'last24h' | 'last7d';

function formatCompactTokens(count: number): string {
  if (count >= 1_000_000) return `${(count / 1_000_000).toFixed(1)}M`;
  if (count >= 1_000) return `${(count / 1_000).toFixed(1)}K`;
  return String(count);
}

function formatAttemptTime(iso: string): string {
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return '';
  return d.toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' });
}

function splitProviderAndModel(raw: string): { provider: string; model: string } {
  const idx = raw.indexOf(':');
  if (idx > 0 && idx < 16) {
    const p = raw.slice(0, idx).toLowerCase();
    if (p === 'gemini' || p === 'groq' || p === 'openai' || p === 'openrouter') {
      return { provider: p.toUpperCase(), model: raw.slice(idx + 1) };
    }
  }
  return { provider: 'GEMINI', model: raw };
}

function statusPillClass(status: string): string {
  switch (status) {
    case 'success':
      return 'bg-emerald-400/20 text-emerald-200 border-emerald-400/30';
    case 'empty':
      return 'bg-amber-400/20 text-amber-200 border-amber-400/30';
    case 'cancelled':
      return 'bg-white/10 text-white/60 border-white/15';
    default:
      return 'bg-rose-400/20 text-rose-200 border-rose-400/30';
  }
}

export function AiUsageMonitor({
  health,
  usage,
  onRefreshHealth,
}: AiUsageMonitorProps) {
  const [expanded, setExpanded] = useState(false);
  const [period, setPeriod] = useState<PeriodKey>('today');
  const [rateLimits, setRateLimits] = useState<ProviderRateLimit[]>([]);
  const [lastRefreshed, setLastRefreshed] = useState<string>('');
  const anchorRef = useRef<HTMLDivElement>(null);
  const panelRef = useRef<HTMLDivElement>(null);
  const [coords, setCoords] = useState<{
    left: number;
    width: number;
    bottom?: number;
    top?: number;
    maxHeight: number;
  }>({ left: 16, width: 320, bottom: 72, maxHeight: 460 });

  const loadRateLimits = useCallback(async () => {
    try {
      const list = await nexusApi.getRateLimits();
      setRateLimits(list);
      setLastRefreshed(
        new Date().toLocaleTimeString([], {
          hour: '2-digit',
          minute: '2-digit',
          second: '2-digit',
        })
      );
    } catch {
      // ignore outside Tauri runtime
    }
  }, []);

  useEffect(() => {
    void loadRateLimits();
    if (!expanded) return;
    const timer = window.setInterval(() => {
      if (document.visibilityState === 'visible') {
        void loadRateLimits();
      }
    }, 5000);
    return () => window.clearInterval(timer);
  }, [expanded, loadRateLimits]);

  const updatePosition = useCallback(() => {
    const anchor = anchorRef.current;
    if (!anchor) return;
    const rect = anchor.getBoundingClientRect();
    const margin = 12;
    const panelWidth = Math.min(390, Math.max(rect.width, 350));
    const left = Math.max(
      margin,
      Math.min(rect.left, window.innerWidth - panelWidth - margin)
    );
    const spaceAbove = rect.top - margin - 8;
    const spaceBelow = window.innerHeight - rect.bottom - margin - 8;

    if (spaceAbove >= 260 || spaceAbove >= spaceBelow) {
      setCoords({
        left,
        width: panelWidth,
        bottom: window.innerHeight - rect.top + 8,
        maxHeight: Math.max(240, Math.min(540, spaceAbove)),
      });
    } else {
      setCoords({
        left,
        width: panelWidth,
        top: rect.bottom + 8,
        maxHeight: Math.max(240, Math.min(540, spaceBelow)),
      });
    }
  }, []);

  useLayoutEffect(() => {
    if (!expanded) return;
    updatePosition();
  }, [expanded, updatePosition, usage, period, rateLimits]);

  useEffect(() => {
    if (!expanded) return;
    const handleReposition = () => updatePosition();
    const handleClickOutside = (e: MouseEvent) => {
      const target = e.target as Node;
      if (
        panelRef.current?.contains(target) ||
        anchorRef.current?.contains(target)
      ) {
        return;
      }
      setExpanded(false);
    };
    window.addEventListener('resize', handleReposition);
    window.addEventListener('scroll', handleReposition, true);
    document.addEventListener('mousedown', handleClickOutside);
    return () => {
      window.removeEventListener('resize', handleReposition);
      window.removeEventListener('scroll', handleReposition, true);
      document.removeEventListener('mousedown', handleClickOutside);
    };
  }, [expanded, updatePosition]);

  const isReady = Boolean(health?.reachable && health?.modelAvailable);
  const statusLabel = isReady
    ? `${health?.defaultModel ?? 'gemini-3.5-flash-lite'} Ready`
    : health?.state === 'starting'
    ? 'Checking AI…'
    : health?.state === 'reconnecting'
    ? 'Reconnecting…'
    : health?.apiKeyConfigured === false
    ? 'API Key Needed'
    : 'AI Ready';

  const todayTokens = usage?.today.totalTokens ?? 0;
  const activeStats =
    period === 'today'
      ? usage?.today
      : period === 'last24h'
      ? usage?.last24h
      : usage?.last7d;

  const hourly = usage?.hourly24h ?? [];
  const maxHourlyTokens = Math.max(1, ...hourly.map((b) => b.tokens));

  const overlayPanel =
    typeof document !== 'undefined'
      ? createPortal(
          <AnimatePresence>
            {expanded && (
              <motion.div
                ref={panelRef}
                initial={{ opacity: 0, y: 8, scale: 0.98 }}
                animate={{ opacity: 1, y: 0, scale: 1 }}
                exit={{ opacity: 0, y: 6, scale: 0.98 }}
                transition={{ duration: 0.16, ease: 'easeOut' }}
                style={{
                  position: 'fixed',
                  left: coords.left,
                  width: coords.width,
                  bottom: coords.bottom,
                  top: coords.top,
                  maxHeight: coords.maxHeight,
                  zIndex: 9990,
                }}
                className="nexus-scroll overflow-y-auto rounded-[18px] border border-white/20 bg-[#151B26]/95 p-3.5 shadow-2xl backdrop-blur-xl"
              >
                <div className="flex items-center justify-between gap-2">
                  <div>
                    <p className="text-[12.5px] font-semibold text-white">
                      AI Tokens &amp; Rate Limits
                    </p>
                    <p className="text-[10.5px] text-white/50">
                      Auto-refresh: 5s {lastRefreshed ? `• ${lastRefreshed}` : ''}
                    </p>
                  </div>
                  <div className="flex items-center gap-1 rounded-full border border-white/12 bg-white/[0.05] p-0.5 text-[10.5px]">
                    {(
                      [
                        ['today', 'Today'],
                        ['last24h', '24h'],
                        ['last7d', '7d'],
                      ] as const
                    ).map(([key, label]) => (
                      <button
                        key={key}
                        type="button"
                        onClick={() => setPeriod(key)}
                        className={`cursor-pointer rounded-full px-2 py-0.5 font-medium transition ${
                          period === key
                            ? 'bg-white/20 text-white'
                            : 'text-white/55 hover:text-white'
                        }`}
                      >
                        {label}
                      </button>
                    ))}
                  </div>
                </div>

                {/* Live Rate Limits per Provider */}
                <div className="mt-3 rounded-[12px] border border-white/10 bg-white/[0.04] p-2.5">
                  <div className="mb-1.5 flex items-center justify-between">
                    <span className="inline-flex items-center gap-1 text-[10px] uppercase tracking-wider text-white/50">
                      <Gauge className="h-3 w-3 text-[#A9BCE1]" />
                      Live Rate Limits &amp; Refresh
                    </span>
                    <button
                      type="button"
                      onClick={() => void loadRateLimits()}
                      className="cursor-pointer text-[10px] text-[#A9BCE1] hover:text-white"
                    >
                      Refresh now
                    </button>
                  </div>
                  {rateLimits.length === 0 ? (
                    <p className="text-[11px] text-white/45">
                      No active provider requests yet.
                    </p>
                  ) : (
                    <div className="space-y-2">
                      {rateLimits.map((rl) => {
                        const tokPct =
                          rl.tokensLimit && rl.tokensLimit > 0 && rl.tokensRemaining != null
                            ? Math.max(
                                0,
                                Math.min(100, Math.round((rl.tokensRemaining / rl.tokensLimit) * 100))
                              )
                            : null;
                        const reqPct =
                          rl.requestsLimit && rl.requestsLimit > 0 && rl.requestsRemaining != null
                            ? Math.max(
                                0,
                                Math.min(
                                  100,
                                  Math.round((rl.requestsRemaining / rl.requestsLimit) * 100)
                                )
                              )
                            : null;
                        return (
                          <div
                            key={rl.provider}
                            className="rounded-[10px] border border-white/8 bg-black/20 p-2 text-[10.5px]"
                          >
                            <div className="flex items-center justify-between">
                              <span className="font-semibold text-white">
                                {rl.providerLabel}
                              </span>
                              <span className="text-white/55">
                                {rl.rpmUsed60s} RPM · {formatCompactTokens(rl.tpmUsed60s)} TPM
                                {rl.avgLatencyMs > 0 ? ` · ${rl.avgLatencyMs}ms` : ''}
                              </span>
                            </div>

                            {rl.tokensLimit != null && rl.tokensRemaining != null && (
                              <div className="mt-1.5">
                                <div className="flex justify-between text-[10px] text-white/60">
                                  <span>
                                    Tokens left: {formatCompactTokens(rl.tokensRemaining)} /{' '}
                                    {formatCompactTokens(rl.tokensLimit)}
                                  </span>
                                  {rl.tokensReset && (
                                    <span className="text-[#A9BCE1]">Reset: {rl.tokensReset}</span>
                                  )}
                                </div>
                                <div className="mt-0.5 h-1.5 w-full overflow-hidden rounded-full bg-white/10">
                                  <div
                                    className="h-full rounded-full bg-[#A9BCE1] transition-all"
                                    style={{ width: `${tokPct ?? 100}%` }}
                                  />
                                </div>
                              </div>
                            )}

                            {rl.requestsLimit != null && rl.requestsRemaining != null && (
                              <div className="mt-1.5">
                                <div className="flex justify-between text-[10px] text-white/60">
                                  <span>
                                    Requests left: {rl.requestsRemaining} / {rl.requestsLimit}
                                  </span>
                                  {rl.requestsReset && (
                                    <span className="text-emerald-300">
                                      Reset: {rl.requestsReset}
                                    </span>
                                  )}
                                </div>
                                <div className="mt-0.5 h-1.5 w-full overflow-hidden rounded-full bg-white/10">
                                  <div
                                    className="h-full rounded-full bg-emerald-400/80 transition-all"
                                    style={{ width: `${reqPct ?? 100}%` }}
                                  />
                                </div>
                              </div>
                            )}
                          </div>
                        );
                      })}
                    </div>
                  )}
                </div>

                {/* Primary Token Metrics */}
                <div className="mt-2.5 grid grid-cols-2 gap-2">
                  <div className="rounded-[12px] border border-white/10 bg-white/[0.04] p-2.5">
                    <p className="text-[10px] uppercase tracking-wider text-white/45">
                      {period === 'today'
                        ? 'Today (Midnight–Now)'
                        : period === 'last24h'
                        ? 'Rolling Last 24h'
                        : 'Last 7 Days'}
                    </p>
                    <p className="mt-0.5 text-[16px] font-semibold text-white">
                      {formatCompactTokens(activeStats?.totalTokens ?? 0)} tokens
                    </p>
                    <p className="text-[10.5px] text-white/55">
                      In {formatCompactTokens(activeStats?.inputTokens ?? 0)} • Out{' '}
                      {formatCompactTokens(activeStats?.outputTokens ?? 0)}
                    </p>
                  </div>

                  <div className="rounded-[12px] border border-white/10 bg-white/[0.04] p-2.5">
                    <p className="text-[10px] uppercase tracking-wider text-white/45">
                      Requests &amp; Avg
                    </p>
                    <p className="mt-0.5 text-[16px] font-semibold text-white">
                      {activeStats?.successfulRequests ?? 0} ok
                      {(activeStats?.failedRequests ?? 0) > 0 && (
                        <span className="ml-1.5 text-[11px] font-normal text-[#FFDA66]">
                          ({activeStats?.failedRequests} err)
                        </span>
                      )}
                    </p>
                    <p className="text-[10.5px] text-white/55">
                      Avg {formatCompactTokens(activeStats?.avgTokensPerRequest ?? 0)} tok/req
                    </p>
                  </div>
                </div>

                {/* 24h Hourly Bar Chart */}
                <div className="mt-2.5">
                  <div className="mb-1 flex items-center justify-between text-[10px] text-white/50">
                    <span>Last 24h Hourly Tokens</span>
                    <span>{hourly[0]?.hourLabel ?? '00:00'} – Now</span>
                  </div>
                  <div className="flex h-12 items-end gap-[3px] rounded-[10px] border border-white/10 bg-black/25 px-2 py-1.5">
                    {hourly.map((b, idx) => {
                      const heightPct =
                        b.tokens > 0
                          ? Math.max(12, Math.round((b.tokens / maxHourlyTokens) * 100))
                          : 4;
                      return (
                        <div
                          key={`${b.hourLabel}-${idx}`}
                          title={`${b.hourLabel}: ${b.tokens} tokens • ${b.requests} req`}
                          className="flex h-full flex-1 items-end"
                        >
                          <div
                            className={`w-full rounded-t-[2px] transition-all ${
                              b.tokens > 0 ? 'bg-[#A9BCE1]/85' : 'bg-white/12'
                            }`}
                            style={{ height: `${heightPct}%` }}
                          />
                        </div>
                      );
                    })}
                  </div>
                </div>

                {/* Compact Request History */}
                <div className="mt-2.5">
                  <p className="mb-1 text-[10px] uppercase tracking-wider text-white/45">
                    Recent API Attempts
                  </p>
                  <div className="nexus-scroll max-h-32 space-y-1 overflow-y-auto pr-0.5">
                    {(usage?.recentHistory ?? []).length === 0 ? (
                      <p className="py-2 text-center text-[11px] text-white/45">
                        No AI requests recorded yet.
                      </p>
                    ) : (
                      usage?.recentHistory.slice(0, 10).map((item) => {
                        const split = splitProviderAndModel(item.model);
                        return (
                          <div
                            key={item.id}
                            className="flex items-center justify-between gap-2 rounded-[8px] border border-white/8 bg-white/[0.03] px-2 py-1 text-[10.5px]"
                          >
                            <span className="shrink-0 text-white/45">
                              {formatAttemptTime(item.createdAt)}
                            </span>
                            <span className="shrink-0 rounded bg-white/10 px-1 py-0.5 text-[8.5px] font-semibold text-[#A9BCE1]">
                              {split.provider}
                            </span>
                            <span className="min-w-0 flex-1 truncate text-white/75">
                              {split.model}
                            </span>
                            <span className="shrink-0 text-white/55">
                              {item.metadataAvailable
                                ? `${item.inputTokens ?? 0}/${item.outputTokens ?? 0}`
                                : 'N/A'}
                            </span>
                            <span
                              className={`shrink-0 rounded-full border px-1.5 py-0.5 text-[9.5px] ${statusPillClass(
                                item.status
                              )}`}
                            >
                              {item.status}
                            </span>
                          </div>
                        );
                      })
                    )}
                  </div>
                </div>
              </motion.div>
            )}
          </AnimatePresence>,
          document.body
        )
      : null;

  return (
    <div ref={anchorRef} className="mt-2.5 shrink-0">
      {overlayPanel}

      {/* Compact Default Status Footer Bar */}
      <div className="flex items-center justify-between gap-1.5 rounded-[12px] border border-white/12 bg-black/25 px-2.5 py-2 text-[11.5px]">
        <button
          type="button"
          onClick={() => setExpanded((prev) => !prev)}
          className="flex min-w-0 flex-1 cursor-pointer items-center justify-between gap-2 text-left"
          title="Toggle AI tokens & rate limits monitor"
        >
          <div className="flex min-w-0 items-center gap-2">
            <span
              className={`h-2 w-2 shrink-0 rounded-full ${
                isReady
                  ? 'bg-emerald-400 shadow-[0_0_8px_rgba(52,211,153,0.8)]'
                  : health?.state === 'starting' || health?.state === 'reconnecting'
                  ? 'animate-pulse bg-[#FFDA66]'
                  : 'bg-[#FFDA66]'
              }`}
            />
            <span className="truncate font-medium text-white/85">{statusLabel}</span>
          </div>
          <div className="flex shrink-0 items-center gap-1.5 text-[10.5px] text-white/55">
            <span>{formatCompactTokens(todayTokens)} tok</span>
            {expanded ? (
              <ChevronDown className="h-3.5 w-3.5" />
            ) : (
              <ChevronUp className="h-3.5 w-3.5" />
            )}
          </div>
        </button>

        <button
          type="button"
          onClick={(e) => {
            e.stopPropagation();
            onRefreshHealth();
            void loadRateLimits();
          }}
          title="Refresh AI status & rate limits"
          className="shrink-0 cursor-pointer rounded p-1 text-white/50 hover:bg-white/10 hover:text-white"
        >
          <RefreshCw className="h-3 w-3" />
        </button>
      </div>
    </div>
  );
}
