import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { listen } from '@tauri-apps/api/event';
import {
  AlertCircle,
  AudioLines,
  Calendar,
  Check,
  Copy,
  Edit3,
  FileText,
  MessageSquare,
  Mic,
  MicOff,
  NotebookPen,
  Paperclip,
  Pin,
  PinOff,
  Plus,
  RefreshCw,
  Search,
  Send,
  ShieldCheck,
  Sparkles,
  Square,
  SquareCheck,
  Trash2,
  X,
} from 'lucide-react';
import { getErrorMessage, isTauriRuntime, nexusApi } from '../../services/api';
import type {
  AiConversation,
  AiMessage,
  AiProposal,
  AiUsageSummary,
  AvailableModelOption,
  ExecutedAiAction,
  IntelligenceMode,
  AiHealth,
} from '../../types/models';
import {
  processAttachmentFile,
  type ComposerAttachment,
} from '../../utils/attachments';
import { copyTextToClipboard } from '../../utils/clipboard';
import { formatRelativeTime } from '../../utils/dateFormat';
import { AiUsageMonitor } from './AiUsageMonitor';
import { MarkdownText } from './MarkdownText';

interface AiAssistantViewProps {
  pendingPrompt?: string | null;
  onPendingPromptConsumed?: () => void;
  onDataChanged: () => Promise<void>;
  onNotify: (msg: string) => void;
}

const DRAFT_STORAGE_KEY = 'nexus_ai_composer_draft';

const STARTER_PROMPTS = [
  'What should I focus on today?',
  'Summarize my upcoming schedule.',
  'What tasks are overdue?',
  'Give me an update on my active projects.',
];

function formatMessageTime(iso: string): string {
  const parsed = new Date(iso);
  if (Number.isNaN(parsed.getTime())) return '';
  return parsed.toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' });
}

function sanitizeDisplayContent(raw: string): string {
  if (!raw) return '';
  let text = raw.replace(/<think>[\s\S]*?<\/think>/gi, '');
  const closeIdx = text.lastIndexOf('</think>');
  if (closeIdx !== -1) {
    text = text.slice(closeIdx + 8);
  }
  const openIdx = text.indexOf('<think>');
  if (openIdx !== -1) {
    text = text.slice(0, openIdx);
  }
  return text.trim();
}

export function AiAssistantView({
  pendingPrompt,
  onPendingPromptConsumed,
  onDataChanged,
  onNotify,
}: AiAssistantViewProps) {
  const [health, setHealth] = useState<AiHealth | null>({
    state: 'starting',
    provider: 'gemini',
    reachable: false,
    endpoint: 'https://generativelanguage.googleapis.com/v1beta',
    defaultModel: 'gemini-3.5-flash-lite',
    modelAvailable: false,
    availableModels: [],
    error: null,
  });
  const [usageSummary, setUsageSummary] = useState<AiUsageSummary | null>(null);
  const [intelligenceMode, setIntelligenceMode] = useState<IntelligenceMode>(() => {
    try {
      const saved = window.localStorage.getItem('nexus.ai.intelligenceMode');
      if (saved === 'quick' || saved === 'balanced' || saved === 'deep') return saved;
    } catch {
      // ignore
    }
    return 'auto';
  });
  const [lastResolvedMode, setLastResolvedMode] = useState<'quick' | 'balanced' | 'deep' | null>(null);
  const [availableModels, setAvailableModels] = useState<AvailableModelOption[]>([]);
  const [selectedModelSpec, setSelectedModelSpec] = useState<string>(() => {
    try {
      return window.localStorage.getItem('nexus.ai.selectedModelSpec') ?? '';
    } catch {
      return '';
    }
  });

  const handleSelectModelSpec = (spec: string) => {
    setSelectedModelSpec(spec);
    try {
      if (spec) {
        window.localStorage.setItem('nexus.ai.selectedModelSpec', spec);
      } else {
        window.localStorage.removeItem('nexus.ai.selectedModelSpec');
      }
    } catch {
      // ignore
    }
  };

  useEffect(() => {
    let active = true;
    const loadModels = async () => {
      try {
        const list = await nexusApi.getAllAvailableModels();
        if (active && Array.isArray(list)) {
          setAvailableModels(list);
        }
      } catch {
        // ignore outside Tauri runtime
      }
    };
    void loadModels();
    return () => {
      active = false;
    };
  }, [health?.reachable]);

  const handleSelectIntelligenceMode = (mode: IntelligenceMode) => {
    setIntelligenceMode(mode);
    try {
      window.localStorage.setItem('nexus.ai.intelligenceMode', mode);
    } catch {
      // ignore
    }
  };
  const [conversations, setConversations] = useState<AiConversation[]>([]);
  const [activeConvId, setActiveConvId] = useState<string | null>(null);
  const [messages, setMessages] = useState<AiMessage[]>([]);
  const [proposals, setProposals] = useState<AiProposal[]>([]);
  const [recentActions, setRecentActions] = useState<
    (ExecutedAiAction & { conversationId: string; undone?: boolean })[]
  >([]);

  const [loadingConvs, setLoadingConvs] = useState(true);
  const [loadingMsgs, setLoadingMsgs] = useState(false);
  const [sending, setSending] = useState(false);
  const [streamingText, setStreamingText] = useState('');
  const [failedTurn, setFailedTurn] = useState<{
    conversationId: string | null;
    userContent: string;
    status: 'failed' | 'interrupted' | 'cancelled';
    reason: string;
    partialText?: string;
    operationId?: string;
  } | null>(null);
  const [editingMessage, setEditingMessage] = useState<{
    id: string;
    content: string;
  } | null>(null);
  const [serviceError, setServiceError] = useState<string | null>(null);

  const [input, setInput] = useState(() => {
    try {
      return sessionStorage.getItem(DRAFT_STORAGE_KEY) ?? '';
    } catch {
      return '';
    }
  });
  const [chatSearchQuery, setChatSearchQuery] = useState('');
  const [speechLang, setSpeechLang] = useState('en-IN');
  const [renamingId, setRenamingId] = useState<string | null>(null);
  const [renameDraft, setRenameDraft] = useState('');
  const [confirmDeleteId, setConfirmDeleteId] = useState<string | null>(null);
  const [showApprovalsPanel, setShowApprovalsPanel] = useState(false);
  const [copiedMessageId, setCopiedMessageId] = useState<string | null>(null);
  const [attachments, setAttachments] = useState<ComposerAttachment[]>([]);
  const [plusMenuOpen, setPlusMenuOpen] = useState(false);
  const [recording, setRecording] = useState(false);
  const copyTimerRef = useRef<number | null>(null);
  const fileInputRef = useRef<HTMLInputElement>(null);
  const plusMenuRef = useRef<HTMLDivElement>(null);
  const textareaRef = useRef<HTMLTextAreaElement>(null);
  const recognitionRef = useRef<{ stop: () => void } | null>(null);

  const messagesEndRef = useRef<HTMLDivElement>(null);
  const activeConvIdRef = useRef<string | null>(null);
  activeConvIdRef.current = activeConvId;
  const lastConsumedPromptRef = useRef<string | null>(null);
  const pendingNewChatRef = useRef<boolean>(Boolean(pendingPrompt && pendingPrompt.trim()));
  const sendingRef = useRef(false);

  const refreshHealth = useCallback(async (showReconnecting = false) => {
    if (showReconnecting) {
      setHealth((prev) => ({
        state: 'reconnecting',
        provider: 'gemini',
        reachable: false,
        endpoint: prev?.endpoint ?? 'https://generativelanguage.googleapis.com/v1beta',
        defaultModel: prev?.defaultModel ?? 'gemini-3.5-flash-lite',
        deepModel: prev?.deepModel,
        modelAvailable: false,
        availableModels: prev?.availableModels ?? [],
        apiKeyConfigured: prev?.apiKeyConfigured,
        apiKeyMasked: prev?.apiKeyMasked,
        error: prev?.error ?? null,
      }));
    }
    try {
      const h = await nexusApi.checkAiHealth();
      setHealth(h);
    } catch (err) {
      setHealth({
        state: 'unavailable',
        provider: 'gemini',
        reachable: false,
        endpoint: 'https://generativelanguage.googleapis.com/v1beta',
        defaultModel: 'gemini-3.5-flash-lite',
        modelAvailable: false,
        availableModels: [],
        error: getErrorMessage(err),
      });
    }
  }, []);

  // Gentle auto-recovery polling only while Ollama is unavailable/reconnecting and tab is visible
  useEffect(() => {
    if (!health || (health.reachable && health.modelAvailable)) return;
    if (health.state === 'starting') return;

    let attempts = 0;
    const timer = window.setInterval(() => {
      if (document.visibilityState !== 'visible') return;
      attempts += 1;
      if (attempts > 6) {
        window.clearInterval(timer);
        return;
      }
      void refreshHealth(false);
    }, 8000);

    return () => window.clearInterval(timer);
  }, [health, refreshHealth]);

  const refreshConversations = useCallback(async () => {
    setLoadingConvs(true);
    try {
      const q = chatSearchQuery.trim();
      const list = q
        ? await nexusApi.searchAiConversations(q)
        : await nexusApi.listAiConversations();
      setConversations(list);
      setActiveConvId((prev) => {
        if (pendingNewChatRef.current) return prev;
        if (prev && list.some((c) => c.id === prev)) return prev;
        return q ? prev : list[0]?.id ?? null;
      });
    } catch (err) {
      setServiceError(getErrorMessage(err));
    } finally {
      setLoadingConvs(false);
    }
  }, [chatSearchQuery]);

  const handleTogglePinConv = async (conv: AiConversation) => {
    try {
      const updated = await nexusApi.pinAiConversation(conv.id, !conv.pinned);
      await refreshConversations();
      onNotify(updated.pinned ? `Pinned "${updated.title}"` : `Unpinned "${updated.title}"`);
    } catch (err) {
      onNotify(getErrorMessage(err));
    }
  };

  const refreshProposals = useCallback(async () => {
    try {
      const list = await nexusApi.listAiProposals();
      setProposals(list);
    } catch {
      // Ignore if Tauri runtime not active
    }
  }, []);

  const loadMessages = useCallback(async (convId: string) => {
    setLoadingMsgs(true);
    try {
      const list = await nexusApi.getAiMessages(convId);
      setMessages(list);
    } catch (err) {
      setServiceError(getErrorMessage(err));
    } finally {
      setLoadingMsgs(false);
    }
  }, []);

  const refreshUsageSummary = useCallback(async () => {
    try {
      const summary = await nexusApi.getAiUsageSummary();
      setUsageSummary(summary);
    } catch {
      // Ignore if Tauri runtime not active
    }
  }, []);

  useEffect(() => {
    void Promise.all([
      refreshHealth(),
      refreshConversations(),
      refreshProposals(),
      refreshUsageSummary(),
    ]);
  }, [refreshHealth, refreshConversations, refreshProposals, refreshUsageSummary]);

  const handleCopyMessage = useCallback(
    async (msg: AiMessage) => {
      const ok = await copyTextToClipboard(msg.content);
      if (!ok) {
        onNotify('Unable to copy message to clipboard');
        return;
      }
      setCopiedMessageId(msg.id);
      if (copyTimerRef.current !== null) {
        window.clearTimeout(copyTimerRef.current);
      }
      copyTimerRef.current = window.setTimeout(() => {
        setCopiedMessageId((prev) => (prev === msg.id ? null : prev));
      }, 1800);
    },
    [onNotify]
  );

  useEffect(() => {
    return () => {
      if (copyTimerRef.current !== null) {
        window.clearTimeout(copyTimerRef.current);
      }
      recognitionRef.current?.stop();
    };
  }, []);

  useEffect(() => {
    if (!plusMenuOpen) return;
    const onPointerDown = (e: MouseEvent) => {
      if (
        plusMenuRef.current &&
        !plusMenuRef.current.contains(e.target as Node)
      ) {
        setPlusMenuOpen(false);
      }
    };
    window.addEventListener('mousedown', onPointerDown);
    return () => window.removeEventListener('mousedown', onPointerDown);
  }, [plusMenuOpen]);

  // Persist draft across navigation & auto-expand textarea up to ~4-5 lines (120px)
  useEffect(() => {
    try {
      if (input) {
        sessionStorage.setItem(DRAFT_STORAGE_KEY, input);
      } else {
        sessionStorage.removeItem(DRAFT_STORAGE_KEY);
      }
    } catch {
      // Ignore storage errors
    }
    const el = textareaRef.current;
    if (el) {
      el.style.height = 'auto';
      el.style.height = `${Math.min(el.scrollHeight, 120)}px`;
    }
  }, [input]);

  useEffect(() => {
    void nexusApi
      .getUserProfile()
      .then((p) => {
        if (p.preferredLanguage === 'Hindi') setSpeechLang('hi-IN');
        else if (p.preferredLanguage === 'English') setSpeechLang('en-US');
        else setSpeechLang('en-IN');
      })
      .catch(() => {});
  }, []);

  const handleFilesSelected = async (fileList: FileList | null) => {
    if (!fileList || fileList.length === 0) return;
    const next: ComposerAttachment[] = [];

    for (const file of Array.from(fileList)) {
      const { attachment, error } = await processAttachmentFile(file);
      if (error) {
        onNotify(error);
      } else if (attachment) {
        next.push(attachment);
      }
    }

    if (next.length > 0) {
      setAttachments((prev) => [...prev, ...next]);
    }
    if (fileInputRef.current) {
      fileInputRef.current.value = '';
    }
  };

  const handleToggleVoiceInput = () => {
    if (recording) {
      recognitionRef.current?.stop();
      recognitionRef.current = null;
      setRecording(false);
      return;
    }

    const win = window as unknown as {
      SpeechRecognition?: new () => {
        lang: string;
        interimResults: boolean;
        continuous: boolean;
        onresult: ((ev: { results: ArrayLike<ArrayLike<{ transcript: string }>> }) => void) | null;
        onerror: ((ev: { error?: string }) => void) | null;
        onend: (() => void) | null;
        start: () => void;
        stop: () => void;
      };
      webkitSpeechRecognition?: new () => {
        lang: string;
        interimResults: boolean;
        continuous: boolean;
        onresult: ((ev: { results: ArrayLike<ArrayLike<{ transcript: string }>> }) => void) | null;
        onerror: ((ev: { error?: string }) => void) | null;
        onend: (() => void) | null;
        start: () => void;
        stop: () => void;
      };
    };

    const SpeechRec = win.SpeechRecognition || win.webkitSpeechRecognition;
    if (!SpeechRec) {
      onNotify(
        'Speech-to-text is unavailable in this Windows WebView. Type directly or use Windows dictation (Win+H).'
      );
      return;
    }

    try {
      const rec = new SpeechRec();
      rec.lang = speechLang;
      rec.interimResults = false;
      rec.continuous = false;
      rec.onresult = (event) => {
        const parts: string[] = [];
        for (let i = 0; i < event.results.length; i += 1) {
          const item = event.results[i]?.[0]?.transcript;
          if (item) parts.push(item.trim());
        }
        const transcript = parts.join(' ').trim();
        if (transcript) {
          setInput((prev) => (prev.trim() ? `${prev.trim()} ${transcript}` : transcript));
        }
      };
      rec.onerror = (ev) => {
        setRecording(false);
        recognitionRef.current = null;
        const code = ev.error ?? 'unknown';
        onNotify(
          code === 'not-allowed'
            ? 'Microphone permission was denied.'
            : `Voice input error: ${code}`
        );
      };
      rec.onend = () => {
        setRecording(false);
        recognitionRef.current = null;
      };
      recognitionRef.current = rec;
      setRecording(true);
      rec.start();
    } catch {
      setRecording(false);
      onNotify('Unable to start microphone speech recognition.');
    }
  };

  const buildComposedPrompt = (rawText: string): string => {
    const base = rawText.trim();
    if (attachments.length === 0) return base;
    const blocks = attachments.map((att) =>
      att.textContent
        ? `<attached_file name="${att.name}">\n${att.textContent}\n</attached_file>`
        : `<attached_file name="${att.name}" note="${att.note}" />`
    );
    return base ? `${base}\n\n${blocks.join('\n\n')}` : blocks.join('\n\n');
  };

  useEffect(() => {
    if (activeConvId) {
      void loadMessages(activeConvId);
    } else {
      setMessages([]);
    }
  }, [activeConvId, loadMessages]);

  useEffect(() => {
    messagesEndRef.current?.scrollIntoView({ behavior: 'smooth' });
  }, [messages, streamingText]);

  // Real token streaming listener from Rust OllamaClient (StrictMode-safe)
  useEffect(() => {
    if (!isTauriRuntime()) return;
    let cancelled = false;
    let unlisten: (() => void) | undefined;

    void listen<{ conversationId: string; delta: string }>(
      'ai-stream-chunk',
      (event) => {
        if (
          !activeConvIdRef.current ||
          event.payload.conversationId === activeConvIdRef.current
        ) {
          setStreamingText((prev) => prev + event.payload.delta);
        }
      }
    ).then((fn) => {
      if (cancelled) {
        fn();
      } else {
        unlisten = fn;
      }
    });

    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, []);

  const sendMessage = useCallback(
    async (
      text: string,
      forceNewConv = false,
      isRegenerate = false,
      explicitOperationId?: string
    ) => {
      const trimmed = text.trim();
      if (!trimmed && !isRegenerate) return;
      if (sending || sendingRef.current) return;

      const opId =
        explicitOperationId ??
        failedTurn?.operationId ??
        (typeof crypto !== 'undefined' && typeof crypto.randomUUID === 'function'
          ? crypto.randomUUID()
          : `op-${Date.now()}-${Math.random().toString(36).slice(2, 8)}`);
      const parentMsgId = !isRegenerate ? editingMessage?.id : undefined;

      sendingRef.current = true;
      setServiceError(null);
      setFailedTurn(null);
      setEditingMessage(null);
      setSending(true);
      setStreamingText('');

      const targetConvId = forceNewConv ? undefined : activeConvId ?? undefined;
      if (!isRegenerate) {
        const optimisticUserMsg: AiMessage = {
          id: `temp-${Date.now()}`,
          conversationId: targetConvId ?? 'pending',
          role: 'user',
          content: trimmed,
          model: null,
          parentMessageId: parentMsgId ?? null,
          createdAt: new Date().toISOString(),
        };

        setMessages((prev) =>
          forceNewConv ? [optimisticUserMsg] : [...prev, optimisticUserMsg]
        );
      }
      if (forceNewConv) {
        setActiveConvId(null);
      }

      let latestPartial = '';
      try {
        const res = await nexusApi.sendAiMessage(
          trimmed,
          targetConvId,
          selectedModelSpec || undefined,
          isRegenerate,
          intelligenceMode,
          opId,
          parentMsgId
        );
        if (res.resolvedMode) {
          setLastResolvedMode(res.resolvedMode);
        }
        setActiveConvId(res.conversation.id);
        await Promise.all([
          loadMessages(res.conversation.id),
          refreshConversations(),
          refreshProposals(),
        ]);
        if (res.executedActions && res.executedActions.length > 0) {
          setRecentActions((prev) => [
            ...prev.filter((a) => a.conversationId !== res.conversation.id),
            ...res.executedActions.map((a) => ({
              ...a,
              conversationId: res.conversation.id,
            })),
          ]);
          await onDataChanged();
        }
        if (res.proposals.length > 0) {
          onNotify(
            `${res.proposals.length} action proposal(s) awaiting your approval`
          );
        }
      } catch (err) {
        const msg = getErrorMessage(err);
        const lowerMsg = msg.toLowerCase();
        setStreamingText((currentStream) => {
          latestPartial = currentStream;
          return '';
        });

        const status: 'failed' | 'interrupted' | 'cancelled' = lowerMsg.includes(
          'cancel'
        )
          ? 'cancelled'
          : latestPartial ||
            lowerMsg.includes('stream ended') ||
            lowerMsg.includes('timed out')
          ? 'interrupted'
          : 'failed';

        setFailedTurn({
          conversationId: targetConvId ?? null,
          userContent: trimmed,
          status,
          reason: msg,
          partialText: latestPartial || undefined,
          operationId: opId,
        });

        if (
          lowerMsg.includes('not reachable') ||
          lowerMsg.includes('unable to reach') ||
          lowerMsg.includes('stream error') ||
          lowerMsg.includes('error sending request')
        ) {
          setHealth((prev) => ({
            state: 'reconnecting',
            provider: 'gemini',
            reachable: false,
            endpoint: prev?.endpoint ?? 'https://generativelanguage.googleapis.com/v1beta',
            defaultModel: prev?.defaultModel ?? 'gemini-3.5-flash-lite',
            deepModel: prev?.deepModel,
            modelAvailable: false,
            availableModels: prev?.availableModels ?? [],
            apiKeyConfigured: prev?.apiKeyConfigured,
            apiKeyMasked: prev?.apiKeyMasked,
            error: msg,
          }));
          void refreshHealth(false);
        }

        if (targetConvId) {
          await loadMessages(targetConvId);
        }
      } finally {
        sendingRef.current = false;
        setSending(false);
        setStreamingText('');
        void refreshUsageSummary();
      }
    },
    [
      sending,
      activeConvId,
      intelligenceMode,
      editingMessage,
      failedTurn,
      loadMessages,
      refreshConversations,
      refreshProposals,
      onDataChanged,
      onNotify,
    ]
  );

  // Handle prompt sent from Dashboard bottom bar (StrictMode-safe)
  useEffect(() => {
    if (
      pendingPrompt &&
      pendingPrompt.trim() &&
      lastConsumedPromptRef.current !== pendingPrompt
    ) {
      lastConsumedPromptRef.current = pendingPrompt;
      pendingNewChatRef.current = true;
      const promptToSend = pendingPrompt;
      setActiveConvId(null);
      setMessages([]);
      setServiceError(null);
      setFailedTurn(null);
      onPendingPromptConsumed?.();
      void sendMessage(promptToSend, true).finally(() => {
        pendingNewChatRef.current = false;
      });
    }
  }, [pendingPrompt, onPendingPromptConsumed, sendMessage]);

  const handleNewChat = () => {
    setActiveConvId(null);
    setMessages([]);
    setServiceError(null);
    setFailedTurn(null);
    setStreamingText('');
  };

  const handleRenameSubmit = async (conv: AiConversation) => {
    const trimmed = renameDraft.trim();
    if (!trimmed || trimmed === conv.title) {
      setRenamingId(null);
      return;
    }
    try {
      await nexusApi.renameAiConversation(conv.id, trimmed);
      setRenamingId(null);
      await refreshConversations();
    } catch (err) {
      onNotify(getErrorMessage(err));
    }
  };

  const handleDeleteConv = async (conv: AiConversation) => {
    try {
      await nexusApi.deleteAiConversation(conv.id);
      setConfirmDeleteId(null);
      if (activeConvId === conv.id) {
        setActiveConvId(null);
        setMessages([]);
      }
      await Promise.all([refreshConversations(), refreshProposals()]);
      onNotify(`Deleted "${conv.title}"`);
    } catch (err) {
      onNotify(getErrorMessage(err));
    }
  };

  const handleApproveProposal = async (proposal: AiProposal) => {
    try {
      const updated = await nexusApi.approveAiProposal(proposal.id);
      await Promise.all([refreshProposals(), onDataChanged()]);
      if (updated.status === 'executed') {
        onNotify(`Executed: ${updated.summary}`);
      } else if (updated.status === 'failed') {
        onNotify(updated.errorMessage ?? 'Proposal execution failed');
      }
    } catch (err) {
      onNotify(getErrorMessage(err));
    }
  };

  const handleRejectProposal = async (proposal: AiProposal) => {
    try {
      await nexusApi.rejectAiProposal(proposal.id);
      await Promise.all([refreshProposals(), onDataChanged()]);
      onNotify(`Rejected: ${proposal.summary}`);
    } catch (err) {
      onNotify(getErrorMessage(err));
    }
  };

  const pendingProposals = useMemo(
    () => proposals.filter((p) => p.status === 'pending'),
    [proposals]
  );

  const activeConvProposals = useMemo(
    () =>
      activeConvId
        ? proposals.filter(
            (p) => p.conversationId === activeConvId && p.status === 'pending'
          )
        : [],
    [proposals, activeConvId]
  );

  const activeConvActions = useMemo(
    () =>
      activeConvId
        ? recentActions.filter((a) => a.conversationId === activeConvId)
        : [],
    [recentActions, activeConvId]
  );

  const activeConversation = useMemo(
    () => conversations.find((c) => c.id === activeConvId) ?? null,
    [conversations, activeConvId]
  );

  const pinnedConversations = useMemo(
    () => conversations.filter((c) => c.pinned),
    [conversations]
  );

  const recentConversations = useMemo(
    () => conversations.filter((c) => !c.pinned),
    [conversations]
  );

  const renderConversationCard = (conv: AiConversation) => {
    const isSelected = conv.id === activeConvId;
    return (
      <div
        key={conv.id}
        className={`group flex flex-col gap-1 rounded-[14px] border px-3 py-2 transition-all duration-150 ${
          isSelected
            ? 'border-white/40 bg-[#2a3242]'
            : 'border-white/10 bg-[#222834]/75 hover:border-white/25 hover:bg-[#272f3d]'
        }`}
      >
        <div className="flex items-center justify-between gap-1.5">
          {renamingId === conv.id ? (
            <input
              type="text"
              autoFocus
              value={renameDraft}
              onChange={(e) => setRenameDraft(e.target.value)}
              onBlur={() => handleRenameSubmit(conv)}
              onKeyDown={(e) => {
                if (e.key === 'Enter') void handleRenameSubmit(conv);
                if (e.key === 'Escape') setRenamingId(null);
              }}
              className="min-w-0 flex-1 rounded bg-black/40 px-1.5 py-0.5 text-[12.5px] text-white focus:outline-none"
            />
          ) : (
            <button
              type="button"
              onClick={() => setActiveConvId(conv.id)}
              className="flex min-w-0 flex-1 cursor-pointer items-center gap-1.5 text-left text-[12.5px] font-medium text-white"
            >
              {conv.pinned && (
                <Pin className="h-3 w-3 shrink-0 text-[#FFDA66]" />
              )}
              <span className="truncate">{conv.title}</span>
            </button>
          )}

          <div className="flex shrink-0 items-center gap-0.5 opacity-80 group-hover:opacity-100">
            <button
              type="button"
              onClick={() => void handleTogglePinConv(conv)}
              aria-label={conv.pinned ? 'Unpin conversation' : 'Pin conversation'}
              title={conv.pinned ? 'Unpin chat' : 'Pin chat'}
              className={`cursor-pointer rounded p-1 hover:bg-white/10 ${
                conv.pinned
                  ? 'text-[#FFDA66] hover:text-[#FFDA66]'
                  : 'text-white/55 hover:text-white'
              }`}
            >
              {conv.pinned ? (
                <PinOff className="h-3 w-3" />
              ) : (
                <Pin className="h-3 w-3" />
              )}
            </button>

            <button
              type="button"
              onClick={() => {
                setRenamingId(conv.id);
                setRenameDraft(conv.title);
              }}
              aria-label="Rename conversation"
              title="Rename chat"
              className="cursor-pointer rounded p-1 text-white/55 hover:bg-white/10 hover:text-white"
            >
              <Edit3 className="h-3 w-3" />
            </button>

            {confirmDeleteId === conv.id ? (
              <div className="flex items-center gap-1">
                <button
                  type="button"
                  onClick={() => handleDeleteConv(conv)}
                  className="cursor-pointer rounded bg-red-500/80 px-1.5 py-0.5 text-[10px] text-white"
                >
                  Del
                </button>
                <button
                  type="button"
                  onClick={() => setConfirmDeleteId(null)}
                  className="cursor-pointer rounded bg-white/10 px-1.5 py-0.5 text-[10px] text-white/80"
                >
                  No
                </button>
              </div>
            ) : (
              <button
                type="button"
                onClick={() => setConfirmDeleteId(conv.id)}
                aria-label="Delete conversation"
                title="Delete chat"
                className="cursor-pointer rounded p-1 text-red-300/70 hover:bg-red-500/20 hover:text-red-200"
              >
                <Trash2 className="h-3 w-3" />
              </button>
            )}
          </div>
        </div>

        <span className="text-[10.5px] text-white/45">
          {formatRelativeTime(conv.updatedAt)}
        </span>
      </div>
    );
  };

  return (
    <div className="grid min-h-0 flex-1 grid-cols-12 gap-[10px]">
      {/* Left Panel: Conversation History */}
      <aside
        className="col-span-3 flex min-h-0 flex-col overflow-hidden rounded-[25px]"
        style={{
          background: 'var(--bg-card)',
          border: 'var(--border-card)',
          backdropFilter: 'blur(var(--blur-card))',
          WebkitBackdropFilter: 'blur(var(--blur-card))',
        }}
      >
        <div
          className="flex h-[42px] shrink-0 items-center justify-between px-[14px]"
          style={{ background: 'var(--bg-card-header)' }}
        >
          <span className="text-[13.5px] font-medium text-white">Chats</span>
          <button
            type="button"
            onClick={handleNewChat}
            className="flex cursor-pointer items-center gap-1 rounded-full border border-white/20 bg-white/10 px-2.5 py-1 text-[11px] font-medium text-white transition-all hover:bg-white/20 active:scale-[0.97]"
          >
            <Plus className="h-3 w-3" />
            <span>New Chat</span>
          </button>
        </div>

        {/* Search Chat History */}
        <div className="shrink-0 border-b border-white/10 px-[10px] py-[8px]">
          <div className="flex items-center gap-1.5 rounded-full border border-white/15 bg-[#141B25]/75 px-3 py-1.5">
            <Search className="h-3.5 w-3.5 shrink-0 text-white/45" />
            <input
              type="text"
              value={chatSearchQuery}
              onChange={(e) => setChatSearchQuery(e.target.value)}
              placeholder="Search chats..."
              aria-label="Search chat history"
              className="min-w-0 flex-1 bg-transparent text-[12px] text-white placeholder:text-white/40 focus:outline-none"
            />
            {chatSearchQuery && (
              <button
                type="button"
                onClick={() => setChatSearchQuery('')}
                aria-label="Clear chat search"
                className="cursor-pointer rounded-full p-0.5 text-white/50 hover:bg-white/10 hover:text-white"
              >
                <X className="h-3 w-3" />
              </button>
            )}
          </div>
        </div>

        <div className="nexus-scroll flex flex-1 flex-col gap-1.5 overflow-y-auto p-[10px]">
          {loadingConvs ? (
            <div className="flex flex-1 items-center justify-center text-[12px] text-white/50">
              Loading chats…
            </div>
          ) : conversations.length === 0 ? (
            <div className="flex flex-1 flex-col items-center justify-center gap-2 px-3 text-center text-[12px] text-white/50">
              <MessageSquare className="h-6 w-6 text-white/25" />
              <span>
                {chatSearchQuery.trim()
                  ? 'No matching conversations found.'
                  : 'No conversations yet. Start a new chat!'}
              </span>
            </div>
          ) : (
            <>
              {pinnedConversations.length > 0 && (
                <div className="mb-1 flex flex-col gap-1.5">
                  <span className="px-1 text-[10.5px] font-semibold uppercase tracking-wider text-[#FFDA66]/80">
                    Pinned
                  </span>
                  {pinnedConversations.map(renderConversationCard)}
                </div>
              )}

              {recentConversations.length > 0 && (
                <div className="flex flex-col gap-1.5">
                  {pinnedConversations.length > 0 && (
                    <span className="mt-1 px-1 text-[10.5px] font-semibold uppercase tracking-wider text-white/45">
                      Recent Chats
                    </span>
                  )}
                  {recentConversations.map(renderConversationCard)}
                </div>
              )}
            </>
          )}
        </div>

        {/* Ollama Status & Collapsible Usage Monitor */}
        <AiUsageMonitor
          health={health}
          usage={usageSummary}
          onRefreshHealth={() => void refreshHealth(true)}
        />
      </aside>

      {/* Main Chat Area */}
      <section
        className="col-span-9 flex min-h-0 flex-col overflow-hidden rounded-[25px]"
        style={{
          background: 'var(--bg-card)',
          border: 'var(--border-card)',
          backdropFilter: 'blur(var(--blur-card))',
          WebkitBackdropFilter: 'blur(var(--blur-card))',
        }}
      >
        {/* Chat Header */}
        <div
          className="flex h-[42px] shrink-0 items-center justify-between px-[16px]"
          style={{ background: 'var(--bg-card-header)' }}
        >
          <div className="flex min-w-0 items-center gap-2">
            <Sparkles className="h-4 w-4 shrink-0 text-[#A9BCE1]" />
            <h2 className="truncate text-[14px] font-medium text-white">
              {activeConversation?.title ?? 'NEXUS AI Assistant'}
            </h2>
            {intelligenceMode === 'auto' && lastResolvedMode && (
              <span className="hidden rounded-full border border-white/12 bg-white/[0.06] px-2 py-0.5 text-[10px] capitalize text-white/55 sm:inline-block">
                {lastResolvedMode}
              </span>
            )}
          </div>

          <div className="flex items-center gap-2">
            {availableModels.length > 0 && (
              <select
                value={selectedModelSpec}
                onChange={(e) => handleSelectModelSpec(e.target.value)}
                title="Select AI provider & model"
                className="max-w-[205px] cursor-pointer truncate rounded-full border border-white/15 bg-[#1B2230]/90 px-2.5 py-1 text-[11px] font-medium text-white outline-none transition hover:border-[#A9BCE1]/50 focus:border-[#A9BCE1]/60"
              >
                <option value="">Default ({health?.defaultModel ?? 'gemini-3.5-flash-lite'})</option>
                {availableModels.map((m) => (
                  <option key={m.spec} value={m.spec}>
                    {m.provider === 'gemini'
                      ? 'Gemini'
                      : m.provider === 'groq'
                      ? 'Groq'
                      : m.provider === 'openai'
                      ? 'OpenAI'
                      : 'OpenRouter'}{' '}
                    · {m.modelId}
                  </option>
                ))}
              </select>
            )}

            <div
              className="flex items-center gap-0.5 rounded-full border border-white/12 bg-white/[0.05] p-0.5 text-[11px]"
              title="Adaptive Intelligence Mode"
            >
              {(
                [
                  ['auto', 'Auto'],
                  ['quick', 'Quick'],
                  ['balanced', 'Balanced'],
                  ['deep', 'Deep'],
                ] as const
              ).map(([modeKey, label]) => (
                <button
                  key={modeKey}
                  type="button"
                  onClick={() => handleSelectIntelligenceMode(modeKey)}
                  className={`cursor-pointer rounded-full px-2 py-0.5 font-medium transition ${
                    intelligenceMode === modeKey
                      ? 'bg-white/20 text-white'
                      : 'text-white/55 hover:text-white'
                  }`}
                >
                  {label}
                </button>
              ))}
            </div>

            <button
              type="button"
              onClick={() => setShowApprovalsPanel((prev) => !prev)}
              className={`flex cursor-pointer items-center gap-1.5 rounded-full border px-3 py-1 text-[11.5px] font-medium transition-colors ${
                pendingProposals.length > 0
                  ? 'border-[#FFDA66]/45 bg-[#FFDA66]/15 text-[#FFDA66] hover:bg-[#FFDA66]/25'
                  : 'border-white/15 bg-white/[0.06] text-white/75 hover:bg-white/[0.12]'
              }`}
            >
              <ShieldCheck className="h-3.5 w-3.5" />
              <span>Approval Centre ({pendingProposals.length})</span>
            </button>
          </div>
        </div>

        {/* Collapsible Approval Centre Drawer */}
        {showApprovalsPanel && (
          <div className="nexus-scroll max-h-[200px] shrink-0 overflow-y-auto border-b border-white/10 bg-black/35 p-3">
            <div className="mb-2 flex items-center justify-between text-[12px] font-semibold text-white/85">
              <span>Pending & Recent Proposals</span>
              <button
                type="button"
                onClick={() => setShowApprovalsPanel(false)}
                className="cursor-pointer text-white/50 hover:text-white"
              >
                <X className="h-3.5 w-3.5" />
              </button>
            </div>
            {proposals.length === 0 ? (
              <p className="text-[12px] text-white/50">
                No AI action proposals yet.
              </p>
            ) : (
              <div className="flex flex-col gap-2">
                {proposals.slice(0, 8).map((prop) => (
                  <div
                    key={prop.id}
                    className="flex items-center justify-between gap-3 rounded-[12px] border border-white/15 bg-[#222834] px-3 py-2"
                  >
                    <div className="min-w-0 flex-1">
                      <p className="truncate text-[12.5px] font-medium text-white">
                        {prop.summary}
                      </p>
                      <p className="truncate text-[11px] text-white/55">
                        {prop.toolName} • {prop.argumentsJson}
                      </p>
                    </div>
                    {prop.status === 'pending' ? (
                      <div className="flex shrink-0 items-center gap-1.5">
                        <button
                          type="button"
                          onClick={() => handleApproveProposal(prop)}
                          className="flex cursor-pointer items-center gap-1 rounded-full bg-emerald-500/25 px-2.5 py-1 text-[11px] font-medium text-emerald-200 hover:bg-emerald-500/40"
                        >
                          <Check className="h-3 w-3" />
                          <span>Approve</span>
                        </button>
                        <button
                          type="button"
                          onClick={() => handleRejectProposal(prop)}
                          className="cursor-pointer rounded-full bg-white/10 px-2.5 py-1 text-[11px] text-white/75 hover:bg-white/20"
                        >
                          Reject
                        </button>
                      </div>
                    ) : (
                      <span className="shrink-0 rounded-full bg-white/[0.08] px-2 py-0.5 text-[10.5px] capitalize text-white/70">
                        {prop.status}
                      </span>
                    )}
                  </div>
                ))}
              </div>
            )}
          </div>
        )}

        {/* Service Offline Indicator (only when Gemini API key is missing/unreachable or DB error) */}
        {(serviceError || (health && !health.reachable && health.state !== 'starting')) && (
          <div className="mx-4 mt-3 flex items-center gap-2 rounded-[12px] border border-[#FFDA66]/35 bg-[#FFDA66]/10 px-3 py-2 text-[12px] text-[#FFDA66]">
            <AlertCircle className="h-4 w-4 shrink-0" />
            <span className="flex-1">
              {serviceError ??
                health?.error ??
                'Google AI Studio API key not configured. Open Settings to add your Gemini API key.'}
            </span>
            <button
              type="button"
              onClick={() => {
                setServiceError(null);
                void refreshHealth(true);
              }}
              className="cursor-pointer rounded-full border border-[#FFDA66]/35 bg-[#FFDA66]/15 px-2.5 py-0.5 text-[11px] font-medium text-[#FFDA66] hover:bg-[#FFDA66]/25"
            >
              Refresh
            </button>
          </div>
        )}

        {/* Messages Area */}
        <div className="nexus-scroll flex flex-1 flex-col gap-3 overflow-y-auto p-4">
          {loadingMsgs ? (
            <div className="flex flex-1 items-center justify-center text-[13px] text-white/50">
              Loading conversation…
            </div>
          ) : messages.length === 0 && !sending ? (
            <div className="flex flex-1 flex-col items-center justify-center gap-4 px-6 text-center">
              <div className="flex h-12 w-12 items-center justify-center rounded-full border border-white/20 bg-white/[0.08]">
                <Sparkles className="h-6 w-6 text-[#A9BCE1]" />
              </div>
              <div>
                <h3 className="text-[18px] font-semibold text-white">
                  Ask NEXUS Anything
                </h3>
                <p className="mt-1 max-w-md text-[13px] text-white/60">
                  Have natural conversations, brainstorm ideas, ask general
                  questions, or inspect and organize your local NEXUS tasks,
                  projects, notes, and schedule.
                </p>
              </div>
              <div className="grid max-w-xl grid-cols-2 gap-2">
                {STARTER_PROMPTS.map((prompt) => (
                  <button
                    key={prompt}
                    type="button"
                    disabled={sending}
                    onClick={() => void sendMessage(prompt)}
                    className="cursor-pointer rounded-[14px] border border-white/15 bg-[#222834]/80 px-3 py-2 text-left text-[12px] text-white/80 transition-all hover:border-white/30 hover:bg-[#2a3242] hover:text-white disabled:cursor-default disabled:opacity-50"
                  >
                    {prompt}
                  </button>
                ))}
              </div>
            </div>
          ) : (
            <>
              {messages.map((msg, idx) => {
                const timeLabel = formatMessageTime(msg.createdAt);
                const isCopied = copiedMessageId === msg.id;
                const isLatestAssistant =
                  msg.role === 'assistant' && idx === messages.length - 1;
                return (
                  <div
                    key={msg.id}
                    className={`group flex flex-col ${
                      msg.role === 'user' ? 'items-end' : 'items-start'
                    }`}
                  >
                    <div
                      className={`max-w-[78%] rounded-[18px] px-4 py-2.5 ${
                        msg.role === 'user'
                          ? 'border border-white/25 bg-[#2e384b] text-[13.5px] leading-[1.55] text-white'
                          : 'border border-white/12 bg-[#222834]/90'
                      }`}
                    >
                      {msg.role === 'user' ? (
                        <p className="whitespace-pre-wrap">{msg.content}</p>
                      ) : (
                        <MarkdownText content={sanitizeDisplayContent(msg.content)} />
                      )}
                    </div>
                    <div
                      className={`mt-1 flex items-center gap-2 px-1.5 ${
                        msg.role === 'user' ? 'flex-row-reverse' : 'flex-row'
                      }`}
                    >
                      {timeLabel && (
                        <span className="text-[10.5px] text-white/40">
                          {timeLabel}
                          {msg.role === 'user' && msg.parentMessageId ? ' · Edited' : ''}
                        </span>
                      )}
                      {msg.role === 'user' && (
                        <button
                          type="button"
                          disabled={sending}
                          onClick={() => {
                            setEditingMessage({ id: msg.id, content: msg.content });
                            setInput(msg.content);
                            window.setTimeout(() => textareaRef.current?.focus(), 0);
                          }}
                          aria-label="Edit user message"
                          title="Edit and resubmit"
                          className="flex cursor-pointer items-center gap-1 rounded-full px-1.5 py-0.5 text-[10.5px] text-white/45 opacity-0 transition-opacity hover:bg-white/10 hover:text-white/85 group-hover:opacity-100 focus-visible:opacity-100 disabled:opacity-40 [@media(hover:none)]:opacity-75"
                        >
                          <Edit3 className="h-3 w-3" />
                        </button>
                      )}
                      <button
                        type="button"
                        onClick={() => void handleCopyMessage(msg)}
                        aria-label={
                          msg.role === 'user'
                            ? 'Copy user message'
                            : 'Copy assistant message'
                        }
                        title="Copy message"
                        className={`flex cursor-pointer items-center gap-1 rounded-full px-1.5 py-0.5 text-[10.5px] transition-opacity focus-visible:opacity-100 [@media(hover:none)]:opacity-75 ${
                          isCopied
                            ? 'text-emerald-300 opacity-100'
                            : 'text-white/45 opacity-0 hover:bg-white/10 hover:text-white/85 group-hover:opacity-100'
                        }`}
                      >
                        {isCopied ? (
                          <>
                            <Check className="h-3 w-3" />
                            <span>Copied</span>
                          </>
                        ) : (
                          <Copy className="h-3 w-3" />
                        )}
                      </button>
                      {isLatestAssistant && !failedTurn && (
                        <button
                          type="button"
                          disabled={sending}
                          onClick={() => void sendMessage('', false, true)}
                          aria-label="Regenerate response"
                          title="Regenerate response"
                          className="flex cursor-pointer items-center gap-1 rounded-full px-1.5 py-0.5 text-[10.5px] text-white/45 opacity-0 transition-opacity hover:bg-white/10 hover:text-white/85 focus-visible:opacity-100 group-hover:opacity-100 disabled:cursor-default disabled:opacity-30 [@media(hover:none)]:opacity-75"
                        >
                          <RefreshCw className="h-3 w-3" />
                          <span>Regenerate</span>
                        </button>
                      )}
                    </div>
                  </div>
                );
              })}

              {/* Active Streaming Assistant Bubble */}
              {sending && (
                <div className="flex justify-start">
                  <div className="max-w-[78%] rounded-[18px] border border-white/12 bg-[#222834]/90 px-4 py-2.5">
                    {streamingText ? (
                      <MarkdownText content={streamingText} />
                    ) : (
                      <span className="text-[13px] text-white/55">
                        Thinking with Gemini…
                      </span>
                    )}
                  </div>
                </div>
              )}

              {/* Assistant Error Bubble (rendered directly beneath the user message) */}
              {!sending &&
                failedTurn &&
                (failedTurn.conversationId === activeConvId ||
                  (!activeConvId && !failedTurn.conversationId)) && (
                  <div className="flex flex-col items-start">
                    <div className="max-w-[78%] rounded-[18px] border border-[#FFDA66]/30 bg-[#222834]/90 px-4 py-3 text-[13px] text-white/90">
                      <div className="flex items-start gap-2">
                        <AlertCircle className="mt-0.5 h-4 w-4 shrink-0 text-[#FFDA66]" />
                        <div className="flex flex-col gap-2">
                          <p className="leading-[1.5]">
                            NEXUS couldn&apos;t complete this response.{' '}
                            {failedTurn.status === 'cancelled'
                              ? 'The generation was cancelled.'
                              : failedTurn.status === 'interrupted'
                              ? 'The generation was interrupted.'
                              : failedTurn.reason}{' '}
                            Your original message is safe.
                          </p>
                          {failedTurn.partialText && (
                            <div className="rounded-[12px] border border-white/10 bg-black/25 px-3 py-2 text-[12.5px] text-white/80">
                              <MarkdownText content={failedTurn.partialText} />
                            </div>
                          )}
                          <div className="flex items-center gap-2 pt-0.5">
                            <button
                              type="button"
                              disabled={sending}
                              onClick={() =>
                                void sendMessage(
                                  failedTurn.userContent,
                                  false,
                                  true
                                )
                              }
                              className="flex cursor-pointer items-center gap-1.5 rounded-full border border-[#FFDA66]/35 bg-[#FFDA66]/15 px-3 py-1 text-[11.5px] font-medium text-[#FFDA66] transition-colors hover:bg-[#FFDA66]/25 disabled:cursor-default disabled:opacity-45"
                            >
                              <RefreshCw className="h-3 w-3" />
                              <span>Regenerate response</span>
                            </button>
                          </div>
                        </div>
                      </div>
                    </div>
                  </div>
                )}

              {/* Executed Autonomous Actions for this conversation (with Undo & Google Sync status) */}
              {activeConvActions.map((act, idx) => (
                <div
                  key={`${act.entityType}-${act.entityId}-${idx}`}
                  className="flex flex-wrap items-center justify-between gap-2 rounded-[14px] border border-emerald-400/25 bg-emerald-500/[0.08] px-3.5 py-2 text-[12px]"
                >
                  <div className="flex items-center gap-2 text-emerald-200">
                    <Check className="h-3.5 w-3.5 shrink-0" />
                    <span>
                      {act.undone ? `Restored "${act.title}"` : act.summary}
                    </span>
                    {act.syncStatus === 'synced' && (
                      <span className="rounded-full bg-emerald-500/20 px-2 py-0.5 text-[10.5px] text-emerald-200">
                        Synced with Google
                      </span>
                    )}
                    {act.syncStatus === 'pending' && (
                      <span className="rounded-full bg-white/10 px-2 py-0.5 text-[10.5px] text-white/75">
                        Saved in NEXUS; Google sync pending
                      </span>
                    )}
                  </div>
                  {act.undoable && !act.undone && (
                    <button
                      type="button"
                      onClick={async () => {
                        try {
                          const restoredTitle = await nexusApi.undoSoftDelete(
                            act.entityType,
                            act.entityId
                          );
                          setRecentActions((prev) =>
                            prev.map((item) =>
                              item.entityId === act.entityId &&
                              item.entityType === act.entityType
                                ? { ...item, undone: true }
                                : item
                            )
                          );
                          await onDataChanged();
                          onNotify(`Restored "${restoredTitle}"`);
                        } catch (err) {
                          onNotify(getErrorMessage(err));
                        }
                      }}
                      className="cursor-pointer rounded-full border border-white/20 bg-white/10 px-2.5 py-0.5 text-[11px] font-medium text-white hover:bg-white/20"
                    >
                      Undo
                    </button>
                  )}
                </div>
              ))}

              {/* Pending Proposals linked to this conversation */}
              {activeConvProposals.map((prop) => (
                <div
                  key={prop.id}
                  className="flex items-center justify-between gap-3 rounded-[16px] border border-[#FFDA66]/30 bg-[#222834]/95 px-4 py-2.5"
                >
                  <div className="min-w-0 flex-1">
                    <div className="flex items-center gap-2">
                      <ShieldCheck className="h-4 w-4 shrink-0 text-[#FFDA66]" />
                      <span className="truncate text-[13px] font-medium text-white">
                        {prop.summary}
                      </span>
                    </div>
                    <p className="mt-0.5 truncate pl-6 text-[11px] text-white/55">
                      {prop.toolName} • {prop.argumentsJson}
                    </p>
                  </div>

                  {prop.status === 'pending' ? (
                    <div className="flex shrink-0 items-center gap-1.5">
                      <button
                        type="button"
                        onClick={() => handleApproveProposal(prop)}
                        className="flex cursor-pointer items-center gap-1 rounded-full bg-emerald-500/25 px-3 py-1 text-[11.5px] font-medium text-emerald-200 transition-colors hover:bg-emerald-500/40"
                      >
                        <Check className="h-3.5 w-3.5" />
                        <span>Approve</span>
                      </button>
                      <button
                        type="button"
                        onClick={() => handleRejectProposal(prop)}
                        className="cursor-pointer rounded-full bg-white/10 px-3 py-1 text-[11.5px] text-white/75 transition-colors hover:bg-white/20"
                      >
                        Reject
                      </button>
                    </div>
                  ) : (
                    <span className="shrink-0 rounded-full bg-white/[0.08] px-2.5 py-0.5 text-[11px] capitalize text-white/75">
                      {prop.status}
                    </span>
                  )}
                </div>
              ))}
              <div ref={messagesEndRef} />
            </>
          )}
        </div>

        {/* Dashboard-Style Universal AI Composer */}
        {(attachments.length > 0 || recording) && (
          <div className="flex flex-wrap items-center gap-2 border-t border-white/10 bg-black/20 px-4 pt-2.5">
            {recording && (
              <span className="flex animate-pulse items-center gap-1.5 rounded-full border border-red-400/40 bg-red-500/20 px-3 py-1 text-[11.5px] font-medium text-red-200">
                <Mic className="h-3 w-3" />
                <span>Listening ({speechLang})… click Mic to stop</span>
              </span>
            )}
            {attachments.map((att) => (
              <div
                key={att.id}
                className="flex items-center gap-2 rounded-full border border-white/15 bg-[#222834] px-3 py-1 text-[11.5px] text-white/85"
              >
                <FileText className="h-3.5 w-3.5 shrink-0 text-[#A9BCE1]" />
                <span className="max-w-[180px] truncate font-medium">
                  {att.name}
                </span>
                <span className="text-[10.5px] text-white/50">
                  {att.note}
                </span>
                <button
                  type="button"
                  onClick={() =>
                    setAttachments((prev) =>
                      prev.filter((item) => item.id !== att.id)
                    )
                  }
                  aria-label={`Remove ${att.name}`}
                  className="cursor-pointer rounded-full p-0.5 text-white/55 hover:bg-white/15 hover:text-white"
                >
                  <X className="h-3 w-3" />
                </button>
              </div>
            ))}
          </div>
        )}

        <form
          onSubmit={(e) => {
            e.preventDefault();
            if (sending || sendingRef.current) return;
            const composed = buildComposedPrompt(input);
            if (!composed) return;
            setInput('');
            setAttachments([]);
            void sendMessage(composed);
          }}
          className="flex shrink-0 items-end gap-[8px] border-t border-white/10 bg-black/20 px-[16px] py-[10px]"
        >
          <input
            ref={fileInputRef}
            type="file"
            multiple
            accept=".txt,.md,.csv,.json,.log,.pdf,.docx,.xlsx,.png,.jpg,.jpeg,.webp"
            className="hidden"
            onChange={(e) => void handleFilesSelected(e.target.files)}
          />

          {editingMessage && (
            <div className="mb-1.5 flex items-center justify-between gap-2 rounded-full border border-[#A9BCE1]/30 bg-[#A9BCE1]/15 px-3 py-1 text-[11.5px] text-white/90">
              <span>Editing previous prompt (preserves original history)</span>
              <button
                type="button"
                onClick={() => {
                  setEditingMessage(null);
                  setInput('');
                }}
                className="cursor-pointer rounded-full p-0.5 text-white/65 hover:bg-white/15 hover:text-white"
              >
                <X className="h-3 w-3" />
              </button>
            </div>
          )}

          {/* 1. Attachment Button */}
          <button
            type="button"
            onClick={() => fileInputRef.current?.click()}
            disabled={sending}
            aria-label="Attach file"
            title="Attach file (TXT, MD, CSV, PDF, DOCX, XLSX, PNG, JPG, WEBP)"
            className="flex h-[44px] w-[44px] shrink-0 cursor-pointer items-center justify-center rounded-[41px] text-black transition-all duration-150 ease-out hover:brightness-105 active:scale-[0.95] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-white/70 disabled:opacity-50"
            style={{
              background: 'var(--bg-composer)',
              border: 'var(--border-composer)',
              boxShadow: 'var(--shadow-composer)',
            }}
          >
            <Paperclip className="h-[17px] w-[17px]" strokeWidth={2} />
          </button>

          {/* 2. Large Rounded Input Pill */}
          <div
            className="flex min-h-[44px] min-w-0 flex-1 items-center gap-2 rounded-[41px] px-[18px] py-[8px]"
            style={{
              background: 'var(--bg-composer)',
              border: 'var(--border-composer)',
              boxShadow: 'var(--shadow-composer)',
            }}
          >
            <textarea
              ref={textareaRef}
              rows={1}
              value={input}
              onChange={(e) => setInput(e.target.value)}
              onKeyDown={(e) => {
                if (
                  e.key === 'Enter' &&
                  !e.shiftKey &&
                  !e.repeat &&
                  !e.nativeEvent.isComposing
                ) {
                  e.preventDefault();
                  if (!sending && !sendingRef.current) {
                    const composed = buildComposedPrompt(input);
                    if (composed) {
                      setInput('');
                      setAttachments([]);
                      void sendMessage(composed);
                    }
                  }
                }
              }}
              placeholder="Message NEXUS AI… (Enter to send, Shift+Enter for new line)"
              aria-label="AI Assistant message input"
              className="nexus-scroll max-h-[120px] min-h-[24px] w-full resize-none bg-transparent text-[14.5px] leading-[1.45] font-normal text-[#111318] placeholder:text-[rgba(0,0,0,0.4)] focus:outline-none"
            />
            {(input.trim() || attachments.length > 0) && !sending && (
              <button
                type="submit"
                aria-label="Send message"
                title="Send message"
                className="flex h-[28px] w-[28px] shrink-0 cursor-pointer items-center justify-center rounded-full bg-[#141B25] text-white transition-all hover:bg-black active:scale-[0.95]"
              >
                <Send className="h-3.5 w-3.5" />
              </button>
            )}
          </div>

          {/* 3. Plus Button (Quick Actions / Templates) */}
          <div ref={plusMenuRef} className="relative shrink-0">
            {plusMenuOpen && (
              <div className="absolute right-0 bottom-[52px] z-50 flex w-[188px] flex-col gap-1 rounded-[16px] border border-white/20 bg-[#141B25]/95 p-1.5 shadow-2xl backdrop-blur-md">
                <button
                  type="button"
                  onClick={() => {
                    setPlusMenuOpen(false);
                    fileInputRef.current?.click();
                  }}
                  className="flex w-full cursor-pointer items-center gap-2 rounded-[10px] px-2.5 py-1.5 text-left text-[12.5px] font-medium text-white/85 transition-colors hover:bg-white/10 hover:text-white"
                >
                  <Paperclip className="h-3.5 w-3.5 text-[#A9BCE1]" />
                  <span>Attach File</span>
                </button>
                <button
                  type="button"
                  onClick={() => {
                    handleNewChat();
                    setPlusMenuOpen(false);
                  }}
                  className="flex w-full cursor-pointer items-center gap-2 rounded-[10px] px-2.5 py-1.5 text-left text-[12.5px] font-medium text-white/85 transition-colors hover:bg-white/10 hover:text-white"
                >
                  <Plus className="h-3.5 w-3.5 text-[#A9BCE1]" />
                  <span>New Chat</span>
                </button>
                <button
                  type="button"
                  onClick={() => {
                    setInput('Create a task to ');
                    setPlusMenuOpen(false);
                  }}
                  className="flex w-full cursor-pointer items-center gap-2 rounded-[10px] px-2.5 py-1.5 text-left text-[12.5px] font-medium text-white/85 transition-colors hover:bg-white/10 hover:text-white"
                >
                  <SquareCheck className="h-3.5 w-3.5 text-[#A9BCE1]" />
                  <span>Create Task</span>
                </button>
                <button
                  type="button"
                  onClick={() => {
                    setInput('Schedule an event for ');
                    setPlusMenuOpen(false);
                  }}
                  className="flex w-full cursor-pointer items-center gap-2 rounded-[10px] px-2.5 py-1.5 text-left text-[12.5px] font-medium text-white/85 transition-colors hover:bg-white/10 hover:text-white"
                >
                  <Calendar className="h-3.5 w-3.5 text-[#A9BCE1]" />
                  <span>Schedule Event</span>
                </button>
                <button
                  type="button"
                  onClick={() => {
                    setInput('Create a note titled ');
                    setPlusMenuOpen(false);
                  }}
                  className="flex w-full cursor-pointer items-center gap-2 rounded-[10px] px-2.5 py-1.5 text-left text-[12.5px] font-medium text-white/85 transition-colors hover:bg-white/10 hover:text-white"
                >
                  <NotebookPen className="h-3.5 w-3.5 text-[#A9BCE1]" />
                  <span>Create Note</span>
                </button>
              </div>
            )}

            <button
              type="button"
              onClick={() => setPlusMenuOpen((prev) => !prev)}
              aria-label="Quick actions menu"
              title="Quick actions & templates"
              className="flex h-[44px] w-[44px] shrink-0 cursor-pointer items-center justify-center rounded-[41px] text-black transition-all duration-150 ease-out hover:brightness-105 active:scale-[0.95] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-white/70"
              style={{
                background: 'var(--bg-composer)',
                border: 'var(--border-composer)',
                boxShadow: 'var(--shadow-composer)',
              }}
            >
              <Plus className="h-[18px] w-[18px]" strokeWidth={2.2} />
            </button>
          </div>

          {/* 4. Microphone Speech-to-Text Button */}
          <button
            type="button"
            onClick={handleToggleVoiceInput}
            aria-label={recording ? 'Stop voice recording' : 'Voice input'}
            title={
              recording
                ? 'Stop recording'
                : 'Speech-to-text microphone input'
            }
            className={`flex h-[44px] w-[44px] shrink-0 cursor-pointer items-center justify-center rounded-[41px] transition-all duration-150 ease-out hover:brightness-105 active:scale-[0.95] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-white/70 ${
              recording ? 'animate-pulse text-red-600' : 'text-black'
            }`}
            style={{
              background: 'var(--bg-composer)',
              border: 'var(--border-composer)',
              boxShadow: 'var(--shadow-composer)',
            }}
          >
            {recording ? (
              <MicOff className="h-[18px] w-[18px]" strokeWidth={2.2} />
            ) : (
              <Mic className="h-[18px] w-[18px]" strokeWidth={2} />
            )}
          </button>

          {/* 5. Voice/Audio Mode (or Stop during active generation) */}
          {sending ? (
            <button
              type="button"
              onClick={() =>
                void nexusApi.cancelAiRequest(activeConvId ?? undefined)
              }
              aria-label="Stop generating"
              title="Stop generating"
              className="flex h-[44px] w-[44px] shrink-0 cursor-pointer items-center justify-center rounded-[41px] border border-red-400/40 bg-red-500/25 text-red-200 transition-colors hover:bg-red-500/40"
            >
              <Square className="h-4 w-4 fill-current" />
            </button>
          ) : (
            <button
              type="button"
              onClick={() =>
                onNotify(
                  'Two-way voice mode is not available yet — use the Microphone button for speech-to-text.'
                )
              }
              aria-label="Voice mode unavailable"
              title="Voice mode (coming soon — unavailable)"
              className="flex h-[44px] w-[44px] shrink-0 cursor-not-allowed items-center justify-center rounded-[41px] text-black/45 opacity-70 transition-all duration-150 ease-out focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-white/70"
              style={{
                background: 'var(--bg-composer)',
                border: 'var(--border-composer)',
                boxShadow: 'var(--shadow-composer)',
              }}
            >
              <AudioLines className="h-[18px] w-[18px]" strokeWidth={2} />
            </button>
          )}
        </form>
      </section>
    </div>
  );
}
