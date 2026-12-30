import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { createPortal } from 'react-dom';
import {
  AlertCircle,
  ArrowDown,
  ArrowUp,
  ChevronRight,
  ClipboardPaste,
  Cloud,
  File,
  FileArchive,
  FileCode,
  FileSpreadsheet,
  FileText,
  FolderPlus,
  Image as ImageIcon,
  RefreshCw,
  Search,
  ShieldCheck,
  Trash2,
  Upload,
  X,
} from 'lucide-react';
import folderIconUrl from '../../../assets/icons/Folder.svg';
import { getErrorMessage, nexusApi } from '../../services/api';
import type { DriveItem, DriveStatus } from '../../types/models';
import { formatRelativeTime } from '../../utils/dateFormat';
import {
  DriveContextMenu,
  type DriveClipboard,
  type DriveContextAction,
  type DriveContextMenuTarget,
} from './DriveContextMenu';
import { DriveViewSelector, type DriveViewMode } from './DriveViewSelector';

interface DriveViewProps {
  onNavigateSettings: () => void;
  onNotify: (msg: string) => void;
}

const DRIVE_VIEW_STORAGE_KEY = 'nexus.drive.viewMode';
const VALID_VIEW_MODES: DriveViewMode[] = [
  'extra-large',
  'large',
  'medium',
  'small',
  'list',
  'details',
  'tiles',
];

type SortColumn = 'name' | 'type' | 'size' | 'modified';
type SortDirection = 'asc' | 'desc';

function loadSavedViewMode(): DriveViewMode {
  try {
    const raw = localStorage.getItem(DRIVE_VIEW_STORAGE_KEY) as DriveViewMode | null;
    if (raw && VALID_VIEW_MODES.includes(raw)) return raw;
  } catch {
    // ignore storage errors
  }
  return 'large';
}

function formatBytes(bytes?: number | null): string {
  if (!bytes || bytes <= 0) return '—';
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

function getReadableFileType(item: DriveItem): string {
  if (item.isFolder) return 'Folder';
  const mime = item.mimeType.toLowerCase();
  const ext = item.name.includes('.') ? item.name.split('.').pop()?.toUpperCase() : undefined;
  if (mime === 'application/vnd.google-apps.document') return 'Google Doc';
  if (mime === 'application/vnd.google-apps.spreadsheet') return 'Google Sheet';
  if (mime === 'application/vnd.google-apps.presentation') return 'Google Slides';
  if (mime === 'application/pdf') return 'PDF Document';
  if (mime.startsWith('image/')) return ext ? `${ext} Image` : 'Image';
  if (mime.startsWith('text/')) return ext ? `${ext} File` : 'Text Document';
  return ext ? `${ext} File` : item.mimeType;
}

function arrayBufferToBase64(buffer: ArrayBuffer): string {
  const bytes = new Uint8Array(buffer);
  let binary = '';
  for (let i = 0; i < bytes.byteLength; i += 1) {
    binary += String.fromCharCode(bytes[i]);
  }
  return btoa(binary);
}

function base64ToBlob(base64: string, mimeType: string): Blob {
  const binary = atob(base64);
  const len = binary.length;
  const bytes = new Uint8Array(len);
  for (let i = 0; i < len; i += 1) {
    bytes[i] = binary.charCodeAt(i);
  }
  return new Blob([bytes], { type: mimeType });
}

function FileTypeIcon({
  item,
  sizeClass = 'h-5 w-5',
}: {
  item: DriveItem;
  sizeClass?: string;
}) {
  const mime = item.mimeType.toLowerCase();
  const name = item.name.toLowerCase();

  if (mime.startsWith('image/') || /\.(png|jpe?g|gif|webp|svg)$/.test(name)) {
    return <ImageIcon className={`${sizeClass} shrink-0 text-sky-300/90`} />;
  }
  if (
    mime.includes('spreadsheet') ||
    mime.includes('csv') ||
    /\.(xlsx?|csv)$/.test(name)
  ) {
    return <FileSpreadsheet className={`${sizeClass} shrink-0 text-emerald-300/90`} />;
  }
  if (
    mime.includes('json') ||
    mime.includes('javascript') ||
    mime.includes('typescript') ||
    /\.(ts|tsx|js|jsx|json|rs|py|md|html|css)$/.test(name)
  ) {
    return <FileCode className={`${sizeClass} shrink-0 text-amber-300/90`} />;
  }
  if (mime.includes('zip') || mime.includes('archive') || /\.(zip|rar|7z|tar|gz)$/.test(name)) {
    return <FileArchive className={`${sizeClass} shrink-0 text-purple-300/90`} />;
  }
  if (mime.includes('pdf') || mime.includes('document') || mime.startsWith('text/')) {
    return <FileText className={`${sizeClass} shrink-0 text-[#A9BCE1]`} />;
  }
  return <File className={`${sizeClass} shrink-0 text-white/75`} />;
}

export function DriveView({ onNavigateSettings, onNotify }: DriveViewProps) {
  const [status, setStatus] = useState<DriveStatus | null>(null);
  const [accessibleFolders, setAccessibleFolders] = useState<DriveItem[]>([]);
  const [breadcrumbs, setBreadcrumbs] = useState<{ id: string; name: string }[]>([]);
  const [items, setItems] = useState<DriveItem[]>([]);
  const [loading, setLoading] = useState(true);
  const [busy, setBusy] = useState(false);
  const [reconnecting, setReconnecting] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const [viewMode, setViewMode] = useState<DriveViewMode>(loadSavedViewMode);
  const [sortCol, setSortCol] = useState<SortColumn>('name');
  const [sortDir, setSortDir] = useState<SortDirection>('asc');
  const [selectedItemId, setSelectedItemId] = useState<string | null>(null);
  const [contextMenu, setContextMenu] = useState<DriveContextMenuTarget | null>(null);
  const [clipboard, setClipboard] = useState<DriveClipboard | null>(null);

  const [newRootName, setNewRootName] = useState('NEXUS Workspace');
  const [searchQuery, setSearchQuery] = useState('');
  const [newFolderName, setNewFolderName] = useState('');
  const [showNewFolderInput, setShowNewFolderInput] = useState(false);

  const [previewItem, setPreviewItem] = useState<{ item: DriveItem; content: string } | null>(null);
  const [infoItem, setInfoItem] = useState<DriveItem | null>(null);
  const [renamingItem, setRenamingItem] = useState<DriveItem | null>(null);
  const [renameDraft, setRenameDraft] = useState('');
  const [movingItem, setMovingItem] = useState<DriveItem | null>(null);
  const [confirmDeleteItem, setConfirmDeleteItem] = useState<DriveItem | null>(null);

  const uploadInputRef = useRef<HTMLInputElement>(null);
  const creatingRootRef = useRef(false);
  const currentFolderId = breadcrumbs[breadcrumbs.length - 1]?.id ?? status?.rootFolderId ?? undefined;
  const currentLocationPath = breadcrumbs.map((b) => b.name).join(' / ') || status?.rootFolderName || 'Root';

  const handleChangeViewMode = (next: DriveViewMode) => {
    setViewMode(next);
    try {
      localStorage.setItem(DRIVE_VIEW_STORAGE_KEY, next);
    } catch {
      // ignore storage errors
    }
  };

  const handleToggleSort = (col: SortColumn) => {
    if (sortCol === col) {
      setSortDir((d) => (d === 'asc' ? 'desc' : 'asc'));
    } else {
      setSortCol(col);
      setSortDir('asc');
    }
  };

  const loadFolder = useCallback(async (folderId?: string) => {
    setBusy(true);
    setError(null);
    try {
      const list = await nexusApi.listDriveFolder(folderId);
      setItems(list);
    } catch (err) {
      setError(getErrorMessage(err));
    } finally {
      setBusy(false);
    }
  }, []);

  const loadInitial = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      const st = await nexusApi.getDriveStatus();
      setStatus(st);

      if (st.connected && st.hasDriveScope) {
        if (st.rootFolderId && st.rootFolderName) {
          setBreadcrumbs([{ id: st.rootFolderId, name: st.rootFolderName }]);
          const list = await nexusApi.listDriveFolder(st.rootFolderId);
          setItems(list);
        } else {
          const folders = await nexusApi.listAccessibleDriveFolders();
          setAccessibleFolders(folders);
        }
      }
    } catch (err) {
      setError(getErrorMessage(err));
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    void loadInitial();
  }, [loadInitial]);

  const handleReconnectDrive = async () => {
    setReconnecting(true);
    setError(null);
    try {
      await nexusApi.connectGoogle();
      onNotify('Google account reauthorized with Drive access');
      await loadInitial();
    } catch (err) {
      setError(getErrorMessage(err));
    } finally {
      setReconnecting(false);
    }
  };

  const handleOpenFolder = async (folder: DriveItem) => {
    setSearchQuery('');
    setSelectedItemId(null);
    setContextMenu(null);
    setBreadcrumbs((prev) => [...prev, { id: folder.id, name: folder.name }]);
    await loadFolder(folder.id);
  };

  const handleOpenOrPreview = async (item: DriveItem) => {
    if (item.isFolder) {
      await handleOpenFolder(item);
      return;
    }
    try {
      const txt = await nexusApi.readDriveFile(item.id);
      setPreviewItem({ item, content: txt });
    } catch (err) {
      onNotify(getErrorMessage(err));
    }
  };

  const handleBreadcrumbClick = async (idx: number) => {
    const target = breadcrumbs[idx];
    if (!target) return;
    setSearchQuery('');
    setSelectedItemId(null);
    setContextMenu(null);
    setBreadcrumbs((prev) => prev.slice(0, idx + 1));
    await loadFolder(target.id);
  };

  const handleSearch = async (e: React.FormEvent) => {
    e.preventDefault();
    const q = searchQuery.trim();
    if (!q) {
      await loadFolder(currentFolderId);
      return;
    }
    setBusy(true);
    setError(null);
    try {
      const res = await nexusApi.searchDriveFiles(q);
      setItems(res);
    } catch (err) {
      setError(getErrorMessage(err));
    } finally {
      setBusy(false);
    }
  };

  const handleUploadFiles = async (fileList: FileList | null) => {
    if (!fileList || fileList.length === 0) return;
    setBusy(true);
    setError(null);
    try {
      for (const file of Array.from(fileList)) {
        const buf = await file.arrayBuffer();
        const b64 = arrayBufferToBase64(buf);
        await nexusApi.uploadDriveFile(
          currentFolderId,
          file.name,
          file.type || 'application/octet-stream',
          b64
        );
      }
      onNotify(`Uploaded ${fileList.length} file(s) to Drive`);
      await loadFolder(currentFolderId);
    } catch (err) {
      setError(getErrorMessage(err));
    } finally {
      setBusy(false);
      if (uploadInputRef.current) uploadInputRef.current.value = '';
    }
  };

  const handleDownloadItem = async (item: DriveItem) => {
    if (item.isFolder) {
      onNotify('Google Drive folders cannot be downloaded directly as a single file. Open the folder to download files inside it.');
      return;
    }
    setBusy(true);
    try {
      const file = await nexusApi.downloadDriveFile(item.id);
      const blob = base64ToBlob(file.dataBase64, file.mimeType);
      const url = URL.createObjectURL(blob);
      const a = document.createElement('a');
      a.href = url;
      a.download = file.name;
      document.body.appendChild(a);
      a.click();
      a.remove();
      URL.revokeObjectURL(url);
      onNotify(`Downloaded "${file.name}"`);
    } catch (err) {
      const msg = getErrorMessage(err);
      setError(msg);
      onNotify(msg);
    } finally {
      setBusy(false);
    }
  };

  const handlePaste = async (destinationFolderId?: string) => {
    const destId = destinationFolderId ?? currentFolderId;
    if (!clipboard || !destId) return;
    setBusy(true);
    setError(null);
    try {
      if (clipboard.mode === 'copy') {
        const copied = await nexusApi.copyDriveItem(clipboard.item.id, destId);
        onNotify(`Copied "${copied.name}"`);
      } else {
        if (clipboard.item.id === destId) {
          onNotify('Cannot move a folder into itself.');
          return;
        }
        const moved = await nexusApi.moveDriveItem(clipboard.item.id, destId);
        setClipboard(null);
        onNotify(`Moved "${moved.name}"`);
      }
      await loadFolder(currentFolderId);
    } catch (err) {
      const msg = getErrorMessage(err);
      setError(msg);
      onNotify(msg);
    } finally {
      setBusy(false);
    }
  };

  const handleContextAction = (action: DriveContextAction, item?: DriveItem) => {
    switch (action) {
      case 'open':
        if (item) void handleOpenOrPreview(item);
        break;
      case 'copy':
        if (!item) break;
        if (item.isFolder) {
          onNotify('Google Drive API does not support copying folders directly. Use Cut & Paste to move a folder, or copy individual files.');
          break;
        }
        setClipboard({ mode: 'copy', item, sourceFolderId: currentFolderId });
        onNotify(`Copied "${item.name}" to clipboard`);
        break;
      case 'cut':
        if (!item) break;
        setClipboard({ mode: 'cut', item, sourceFolderId: currentFolderId });
        onNotify(`Cut "${item.name}" — choose a destination and Paste`);
        break;
      case 'paste': {
        const targetFolderId = item?.isFolder ? item.id : currentFolderId;
        void handlePaste(targetFolderId);
        break;
      }
      case 'rename':
        if (item) {
          setRenamingItem(item);
          setRenameDraft(item.name);
        }
        break;
      case 'download':
        if (item) void handleDownloadItem(item);
        break;
      case 'info':
        if (item) setInfoItem(item);
        break;
      case 'delete':
        if (item) setConfirmDeleteItem(item);
        break;
      case 'new-folder':
        setShowNewFolderInput(true);
        break;
      case 'upload':
        uploadInputRef.current?.click();
        break;
      case 'refresh':
        void loadFolder(currentFolderId);
        break;
    }
  };

  const availableMoveTargets = [
    ...(status?.rootFolderId && status?.rootFolderName
      ? [{ id: status.rootFolderId, name: `${status.rootFolderName} (Root)` }]
      : []),
    ...items.filter((i) => i.isFolder && i.id !== movingItem?.id),
  ];

  const sortedItems = useMemo(() => {
    const copy = [...items];
    copy.sort((a, b) => {
      if (a.isFolder !== b.isFolder) return a.isFolder ? -1 : 1;
      let cmp = 0;
      if (sortCol === 'name') {
        cmp = a.name.localeCompare(b.name);
      } else if (sortCol === 'type') {
        cmp = getReadableFileType(a).localeCompare(getReadableFileType(b));
      } else if (sortCol === 'size') {
        cmp = (a.size ?? 0) - (b.size ?? 0);
      } else if (sortCol === 'modified') {
        cmp = (a.modifiedTime ?? '').localeCompare(b.modifiedTime ?? '');
      }
      return sortDir === 'asc' ? cmp : -cmp;
    });
    return copy;
  }, [items, sortCol, sortDir]);

  const iconMetrics = (() => {
    switch (viewMode) {
      case 'extra-large':
        return {
          gridClass: 'grid-cols-[repeat(auto-fill,minmax(144px,1fr))] gap-4',
          folderClass: 'h-[96px] w-[112px]',
          fileBoxClass: 'h-[84px] w-[72px] rounded-[18px]',
          fileIconClass: 'h-12 w-12',
          labelClass: 'text-[13px]',
        };
      case 'large':
        return {
          gridClass: 'grid-cols-[repeat(auto-fill,minmax(118px,1fr))] gap-3.5',
          folderClass: 'h-[76px] w-[88px]',
          fileBoxClass: 'h-[68px] w-[58px] rounded-[15px]',
          fileIconClass: 'h-9 w-9',
          labelClass: 'text-[12.5px]',
        };
      case 'medium':
        return {
          gridClass: 'grid-cols-[repeat(auto-fill,minmax(94px,1fr))] gap-2.5',
          folderClass: 'h-[48px] w-[56px]',
          fileBoxClass: 'h-[46px] w-[40px] rounded-[12px]',
          fileIconClass: 'h-6 w-6',
          labelClass: 'text-[12px]',
        };
      default:
        return {
          gridClass: 'grid-cols-[repeat(auto-fill,minmax(78px,1fr))] gap-2',
          folderClass: 'h-[24px] w-[28px]',
          fileBoxClass: 'h-[26px] w-[24px] rounded-[7px]',
          fileIconClass: 'h-4 w-4',
          labelClass: 'text-[11px]',
        };
    }
  })();

  const isIconView =
    viewMode === 'extra-large' ||
    viewMode === 'large' ||
    viewMode === 'medium' ||
    viewMode === 'small';

  return (
    <div className="flex min-h-0 flex-1 flex-col gap-[12px]">
      <section
        className="flex min-h-0 flex-1 flex-col overflow-hidden rounded-[25px]"
        style={{
          background: 'var(--bg-card)',
          border: 'var(--border-card)',
          backdropFilter: 'blur(var(--blur-card))',
          WebkitBackdropFilter: 'blur(var(--blur-card))',
        }}
      >
        {/* Header */}
        <div
          className="flex h-[48px] shrink-0 items-center justify-between px-[18px]"
          style={{ background: 'var(--bg-card-header)' }}
        >
          <div className="flex items-center gap-2.5">
            <Cloud className="h-4.5 w-4.5 text-[#A9BCE1]" />
            <h2 className="text-[15px] font-semibold text-white">
              Google Drive (Single-Folder Sandbox)
            </h2>
            {status?.rootFolderName && (
              <span className="hidden items-center gap-1 rounded-full border border-emerald-400/30 bg-emerald-500/15 px-2.5 py-0.5 text-[11px] font-medium text-emerald-200 md:flex">
                <ShieldCheck className="h-3 w-3" />
                <span>Root: {status.rootFolderName}</span>
              </span>
            )}
          </div>

          <div className="flex items-center gap-2">
            {status?.rootFolderId && (
              <DriveViewSelector value={viewMode} onChange={handleChangeViewMode} />
            )}

            <button
              type="button"
              onClick={() => void (currentFolderId ? loadFolder(currentFolderId) : loadInitial())}
              className="flex cursor-pointer items-center gap-1.5 rounded-full border border-white/15 bg-white/[0.08] px-3 py-1 text-[12px] text-white/85 hover:bg-white/15"
            >
              <RefreshCw className={`h-3.5 w-3.5 ${busy || loading ? 'animate-spin' : ''}`} />
              <span className="hidden sm:inline">Refresh</span>
            </button>
          </div>
        </div>

        <div
          className="nexus-scroll flex-1 overflow-y-auto p-5"
          onClick={() => setSelectedItemId(null)}
          onContextMenu={(e) => {
            if (!status?.connected || !status.hasDriveScope || !status.rootFolderId) return;
            e.preventDefault();
            setContextMenu({ kind: 'empty', x: e.clientX, y: e.clientY });
          }}
        >
          {error && (
            <div className="mx-auto mb-4 flex max-w-2xl items-center justify-between gap-3 rounded-[14px] border border-red-400/35 bg-red-500/15 px-4 py-2.5 text-[12.5px] text-red-200">
              <div className="flex items-center gap-2">
                <AlertCircle className="h-4 w-4 shrink-0" />
                <span>{error}</span>
              </div>
              {(error.toLowerCase().includes('reconnect') ||
                error.toLowerCase().includes('scope') ||
                error.toLowerCase().includes('expired')) && (
                <button
                  type="button"
                  disabled={reconnecting}
                  onClick={() => void handleReconnectDrive()}
                  className="shrink-0 cursor-pointer rounded-full border border-[#FFDA66]/40 bg-[#FFDA66]/20 px-3 py-1 text-[11.5px] font-medium text-[#FFDA66] hover:bg-[#FFDA66]/30 disabled:opacity-50"
                >
                  {reconnecting ? 'Reconnecting…' : 'Reconnect Google Drive'}
                </button>
              )}
            </div>
          )}

          {loading ? (
            <div className="py-12 text-center text-[13.5px] text-white/60">
              Checking Google Drive authorization…
            </div>
          ) : !status?.connected ? (
            <div className="mx-auto max-w-lg rounded-[18px] border border-white/15 bg-[#222834]/90 p-6 text-center">
              <Cloud className="mx-auto h-8 w-8 text-[#A9BCE1]" />
              <h3 className="mt-3 text-[16px] font-semibold text-white">
                Connect Google Account First
              </h3>
              <p className="mt-1.5 text-[13px] text-white/65">
                Sign in with your Google account in Settings to enable strict
                single-folder Google Drive access (`drive.file`).
              </p>
              <button
                type="button"
                onClick={onNavigateSettings}
                className="mt-4 cursor-pointer rounded-full border border-white/25 bg-white/15 px-4 py-1.5 text-[13px] font-medium text-white hover:bg-white/25"
              >
                Open Settings
              </button>
            </div>
          ) : !status.hasDriveScope ? (
            <div className="mx-auto max-w-lg rounded-[18px] border border-[#FFDA66]/35 bg-[#222834]/90 p-6 text-center">
              <AlertCircle className="mx-auto h-8 w-8 text-[#FFDA66]" />
              <h3 className="mt-3 text-[16px] font-semibold text-white">
                Drive Scope Authorization Required
              </h3>
              <p className="mt-1.5 text-[13px] text-white/70">
                Your existing Google token covers Calendar and Tasks. Reconnect
                your Google account in Settings to grant the scoped{' '}
                <code>drive.file</code> permission.
              </p>
              <button
                type="button"
                disabled={reconnecting}
                onClick={() => void handleReconnectDrive()}
                className="mt-4 cursor-pointer rounded-full border border-[#FFDA66]/35 bg-[#FFDA66]/20 px-4 py-1.5 text-[13px] font-medium text-[#FFDA66] hover:bg-[#FFDA66]/30 disabled:opacity-50"
              >
                {reconnecting ? 'Authorizing Google Drive…' : 'Reconnect Google Drive'}
              </button>
            </div>
          ) : !status.rootFolderId ? (
            <div className="mx-auto max-w-2xl space-y-4">
              <div className="rounded-[18px] border border-white/15 bg-[#222834]/90 p-5">
                <h3 className="text-[16px] font-semibold text-white">
                  Select Your Single Root Folder
                </h3>
                <p className="mt-1 text-[13px] text-white/65">
                  NEXUS enforces strict single-folder access in Rust using{' '}
                  <code>drive.file</code>. Note: Google&apos;s{' '}
                  <code>drive.file</code> scope only grants access to folders and
                  files created by NEXUS (or explicitly opened via Google Picker),
                  not pre-existing unrelated Drive files.
                </p>

                <div className="mt-4 flex gap-2">
                  <input
                    type="text"
                    value={newRootName}
                    onChange={(e) => setNewRootName(e.target.value)}
                    placeholder="New NEXUS root folder name..."
                    className="flex-1 rounded-[12px] border border-white/15 bg-[#141B25] px-3 py-2 text-[13px] text-white focus:outline-none"
                  />
                  <button
                    type="button"
                    disabled={busy || !newRootName.trim()}
                    onClick={async () => {
                      const trimmed = newRootName.trim();
                      if (!trimmed || busy || creatingRootRef.current) return;
                      creatingRootRef.current = true;
                      setBusy(true);
                      setError(null);
                      try {
                        const st = await nexusApi.createDriveRootFolder(trimmed);
                        setStatus(st);
                        if (st.rootFolderId && st.rootFolderName) {
                          setBreadcrumbs([{ id: st.rootFolderId, name: st.rootFolderName }]);
                          await loadFolder(st.rootFolderId);
                        }
                        onNotify(`Created Drive root "${trimmed}"`);
                      } catch (err) {
                        setError(getErrorMessage(err));
                      } finally {
                        creatingRootRef.current = false;
                        setBusy(false);
                      }
                    }}
                    className="cursor-pointer rounded-[12px] border border-white/25 bg-white/15 px-4 py-2 text-[13px] font-medium text-white hover:bg-white/25 disabled:cursor-default disabled:opacity-50"
                  >
                    {busy ? 'Creating…' : 'Create Root Folder'}
                  </button>
                </div>

                {accessibleFolders.length > 0 && (
                  <div className="mt-5 border-t border-white/10 pt-4">
                    <p className="mb-2 text-[12px] font-medium uppercase tracking-wider text-white/50">
                      Existing NEXUS-Accessible Folders
                    </p>
                    <div className="flex flex-col gap-2">
                      {accessibleFolders.map((f) => (
                        <button
                          key={f.id}
                          type="button"
                          onClick={async () => {
                            setBusy(true);
                            try {
                              const st = await nexusApi.selectDriveRootFolder(f.id);
                              setStatus(st);
                              if (st.rootFolderId && st.rootFolderName) {
                                setBreadcrumbs([{ id: st.rootFolderId, name: st.rootFolderName }]);
                                await loadFolder(st.rootFolderId);
                              }
                            } catch (err) {
                              setError(getErrorMessage(err));
                            } finally {
                              setBusy(false);
                            }
                          }}
                          className="flex cursor-pointer items-center justify-between rounded-[12px] px-3.5 py-2.5 text-left text-[13px] text-white transition-colors hover:bg-white/[0.08]"
                        >
                          <span className="flex items-center gap-2.5">
                            <img
                              src={folderIconUrl}
                              alt=""
                              draggable={false}
                              className="h-6 w-7 shrink-0 object-contain"
                            />
                            <span>{f.name}</span>
                          </span>
                          <span className="text-[11px] text-white/50">Select</span>
                        </button>
                      ))}
                    </div>
                  </div>
                )}
              </div>
            </div>
          ) : (
            <div className="flex min-h-full flex-col gap-4">
              {/* Toolbar: Breadcrumbs + Search + Clipboard + Upload + New Folder */}
              <div
                className="flex flex-wrap items-center justify-between gap-3"
                onClick={(e) => e.stopPropagation()}
              >
                <div className="flex flex-wrap items-center gap-1 text-[13px]">
                  {breadcrumbs.map((bc, idx) => (
                    <div key={bc.id} className="flex items-center gap-1">
                      {idx > 0 && <ChevronRight className="h-3.5 w-3.5 text-white/40" />}
                      <button
                        type="button"
                        onClick={() => void handleBreadcrumbClick(idx)}
                        className={`cursor-pointer rounded-md px-2 py-0.5 transition-colors ${
                          idx === breadcrumbs.length - 1
                            ? 'bg-white/10 font-semibold text-white'
                            : 'text-white/65 hover:bg-white/10 hover:text-white'
                        }`}
                      >
                        {bc.name}
                      </button>
                    </div>
                  ))}
                </div>

                <div className="flex flex-wrap items-center gap-2">
                  {clipboard && (
                    <div className="flex items-center gap-1.5 rounded-full border border-[#A9BCE1]/35 bg-[#A9BCE1]/15 px-3 py-1 text-[11.5px] text-white">
                      <button
                        type="button"
                        onClick={() => void handlePaste(currentFolderId)}
                        className="flex cursor-pointer items-center gap-1.5 font-medium hover:text-[#A9BCE1]"
                      >
                        <ClipboardPaste className="h-3.5 w-3.5 text-[#A9BCE1]" />
                        <span>
                          Paste ({clipboard.mode === 'cut' ? 'Move' : 'Copy'} &ldquo;{clipboard.item.name}&rdquo;)
                        </span>
                      </button>
                      <button
                        type="button"
                        title="Clear clipboard"
                        onClick={() => setClipboard(null)}
                        className="cursor-pointer rounded-full p-0.5 text-white/60 hover:bg-white/15 hover:text-white"
                      >
                        <X className="h-3 w-3" />
                      </button>
                    </div>
                  )}

                  <form onSubmit={handleSearch} className="flex items-center gap-1.5">
                    <div className="flex items-center gap-1.5 rounded-full border border-white/15 bg-[#141B25]/80 px-3 py-1">
                      <Search className="h-3.5 w-3.5 text-white/50" />
                      <input
                        type="text"
                        value={searchQuery}
                        onChange={(e) => setSearchQuery(e.target.value)}
                        placeholder="Search allowed tree..."
                        className="w-[160px] bg-transparent text-[12.5px] text-white placeholder:text-white/40 focus:outline-none"
                      />
                    </div>
                  </form>

                  <input
                    ref={uploadInputRef}
                    type="file"
                    multiple
                    className="hidden"
                    onChange={(e) => void handleUploadFiles(e.target.files)}
                  />
                  <button
                    type="button"
                    disabled={busy}
                    onClick={() => uploadInputRef.current?.click()}
                    className="flex cursor-pointer items-center gap-1.5 rounded-full border border-white/20 bg-white/12 px-3.5 py-1.5 text-[12px] font-medium text-white hover:bg-white/20"
                  >
                    <Upload className="h-3.5 w-3.5" />
                    <span>Upload</span>
                  </button>

                  <button
                    type="button"
                    disabled={busy}
                    onClick={() => setShowNewFolderInput((v) => !v)}
                    className="flex cursor-pointer items-center gap-1.5 rounded-full border border-white/20 bg-white/12 px-3.5 py-1.5 text-[12px] font-medium text-white hover:bg-white/20"
                  >
                    <FolderPlus className="h-3.5 w-3.5" />
                    <span>New Folder</span>
                  </button>
                </div>
              </div>

              {showNewFolderInput && (
                <div
                  className="flex items-center gap-2 rounded-[14px] border border-white/15 bg-[#222834]/90 p-3"
                  onClick={(e) => e.stopPropagation()}
                >
                  <input
                    type="text"
                    autoFocus
                    value={newFolderName}
                    onChange={(e) => setNewFolderName(e.target.value)}
                    onKeyDown={async (e) => {
                      if (e.key === 'Escape') setShowNewFolderInput(false);
                      if (e.key === 'Enter' && newFolderName.trim() && !busy) {
                        setBusy(true);
                        try {
                          await nexusApi.createDriveSubfolder(currentFolderId, newFolderName);
                          setNewFolderName('');
                          setShowNewFolderInput(false);
                          await loadFolder(currentFolderId);
                        } catch (err) {
                          setError(getErrorMessage(err));
                        } finally {
                          setBusy(false);
                        }
                      }
                    }}
                    placeholder="Subfolder name..."
                    className="flex-1 rounded-[10px] border border-white/15 bg-[#141B25] px-3 py-1.5 text-[13px] text-white focus:outline-none"
                  />
                  <button
                    type="button"
                    disabled={busy || !newFolderName.trim()}
                    onClick={async () => {
                      setBusy(true);
                      try {
                        await nexusApi.createDriveSubfolder(currentFolderId, newFolderName);
                        setNewFolderName('');
                        setShowNewFolderInput(false);
                        await loadFolder(currentFolderId);
                      } catch (err) {
                        setError(getErrorMessage(err));
                      } finally {
                        setBusy(false);
                      }
                    }}
                    className="cursor-pointer rounded-[10px] bg-white/15 px-3 py-1.5 text-[12px] font-medium text-white hover:bg-white/25"
                  >
                    Create
                  </button>
                </div>
              )}

              {/* Explorer Items */}
              {sortedItems.length === 0 ? (
                <div className="py-16 text-center text-[13px] text-white/55">
                  This folder is empty. Right-click to create a folder or upload a file.
                </div>
              ) : isIconView ? (
                <div className={`grid transition-all duration-150 ${iconMetrics.gridClass}`}>
                  {sortedItems.map((item) => {
                    const isSelected = selectedItemId === item.id;
                    const isCut = clipboard?.mode === 'cut' && clipboard.item.id === item.id;
                    return (
                      <div
                        key={item.id}
                        role="button"
                        tabIndex={0}
                        onClick={(e) => {
                          e.stopPropagation();
                          setSelectedItemId(item.id);
                        }}
                        onDoubleClick={(e) => {
                          e.stopPropagation();
                          void handleOpenOrPreview(item);
                        }}
                        onKeyDown={(e) => {
                          if (e.key === 'Enter') void handleOpenOrPreview(item);
                        }}
                        onContextMenu={(e) => {
                          e.preventDefault();
                          e.stopPropagation();
                          setSelectedItemId(item.id);
                          setContextMenu({ kind: 'item', item, x: e.clientX, y: e.clientY });
                        }}
                        className={`group flex cursor-pointer flex-col items-center rounded-[16px] px-2 py-2.5 text-center transition-all duration-150 select-none ${
                          isSelected
                            ? 'bg-white/[0.12] ring-1 ring-white/20 backdrop-blur-sm'
                            : 'bg-transparent hover:bg-white/[0.06]'
                        } ${isCut ? 'opacity-55' : ''}`}
                      >
                        <div className="flex items-center justify-center">
                          {item.isFolder ? (
                            <img
                              src={folderIconUrl}
                              alt=""
                              draggable={false}
                              className={`${iconMetrics.folderClass} object-contain transition-transform duration-150 group-hover:scale-[1.03]`}
                            />
                          ) : (
                            <div
                              className={`flex items-center justify-center bg-white/[0.05] transition-transform duration-150 group-hover:scale-[1.03] ${iconMetrics.fileBoxClass}`}
                            >
                              <FileTypeIcon item={item} sizeClass={iconMetrics.fileIconClass} />
                            </div>
                          )}
                        </div>
                        <p
                          className={`mt-1.5 line-clamp-2 w-full break-words font-medium leading-snug text-white/95 ${iconMetrics.labelClass}`}
                        >
                          {item.name}
                        </p>
                      </div>
                    );
                  })}
                </div>
              ) : viewMode === 'list' ? (
                <div className="flex flex-col gap-0.5">
                  {sortedItems.map((item) => {
                    const isSelected = selectedItemId === item.id;
                    const isCut = clipboard?.mode === 'cut' && clipboard.item.id === item.id;
                    return (
                      <div
                        key={item.id}
                        role="button"
                        tabIndex={0}
                        onClick={(e) => {
                          e.stopPropagation();
                          setSelectedItemId(item.id);
                        }}
                        onDoubleClick={(e) => {
                          e.stopPropagation();
                          void handleOpenOrPreview(item);
                        }}
                        onKeyDown={(e) => {
                          if (e.key === 'Enter') void handleOpenOrPreview(item);
                        }}
                        onContextMenu={(e) => {
                          e.preventDefault();
                          e.stopPropagation();
                          setSelectedItemId(item.id);
                          setContextMenu({ kind: 'item', item, x: e.clientX, y: e.clientY });
                        }}
                        className={`flex cursor-pointer items-center gap-2.5 rounded-[10px] px-3 py-1.5 transition-colors select-none ${
                          isSelected
                            ? 'bg-white/[0.12] ring-1 ring-white/20'
                            : 'hover:bg-white/[0.06]'
                        } ${isCut ? 'opacity-55' : ''}`}
                      >
                        {item.isFolder ? (
                          <img
                            src={folderIconUrl}
                            alt=""
                            draggable={false}
                            className="h-[19px] w-[22px] shrink-0 object-contain"
                          />
                        ) : (
                          <FileTypeIcon item={item} sizeClass="h-4 w-4" />
                        )}
                        <span className="truncate text-[13px] font-medium text-white/95">
                          {item.name}
                        </span>
                      </div>
                    );
                  })}
                </div>
              ) : viewMode === 'details' ? (
                <div className="w-full overflow-x-auto">
                  <div className="min-w-[520px]">
                    <div
                      className="grid grid-cols-[minmax(200px,2fr)_140px_90px_140px] gap-3 border-b border-white/10 px-3 py-2 text-[11.5px] font-medium uppercase tracking-wider text-white/55 select-none"
                      onClick={(e) => e.stopPropagation()}
                    >
                      {(
                        [
                          ['name', 'Name'],
                          ['type', 'Type'],
                          ['size', 'Size'],
                          ['modified', 'Date Modified'],
                        ] as [SortColumn, string][]
                      ).map(([col, label]) => (
                        <button
                          key={col}
                          type="button"
                          onClick={() => handleToggleSort(col)}
                          className="flex cursor-pointer items-center gap-1 text-left transition-colors hover:text-white"
                        >
                          <span>{label}</span>
                          {sortCol === col &&
                            (sortDir === 'asc' ? (
                              <ArrowUp className="h-3 w-3 text-[#A9BCE1]" />
                            ) : (
                              <ArrowDown className="h-3 w-3 text-[#A9BCE1]" />
                            ))}
                        </button>
                      ))}
                    </div>

                    <div className="mt-1 flex flex-col gap-0.5">
                      {sortedItems.map((item) => {
                        const isSelected = selectedItemId === item.id;
                        const isCut = clipboard?.mode === 'cut' && clipboard.item.id === item.id;
                        return (
                          <div
                            key={item.id}
                            role="button"
                            tabIndex={0}
                            onClick={(e) => {
                              e.stopPropagation();
                              setSelectedItemId(item.id);
                            }}
                            onDoubleClick={(e) => {
                              e.stopPropagation();
                              void handleOpenOrPreview(item);
                            }}
                            onKeyDown={(e) => {
                              if (e.key === 'Enter') void handleOpenOrPreview(item);
                            }}
                            onContextMenu={(e) => {
                              e.preventDefault();
                              e.stopPropagation();
                              setSelectedItemId(item.id);
                              setContextMenu({ kind: 'item', item, x: e.clientX, y: e.clientY });
                            }}
                            className={`grid cursor-pointer grid-cols-[minmax(200px,2fr)_140px_90px_140px] items-center gap-3 rounded-[10px] px-3 py-1.5 text-[12.5px] transition-colors select-none ${
                              isSelected
                                ? 'bg-white/[0.12] ring-1 ring-white/20'
                                : 'hover:bg-white/[0.06]'
                            } ${isCut ? 'opacity-55' : ''}`}
                          >
                            <div className="flex min-w-0 items-center gap-2.5">
                              {item.isFolder ? (
                                <img
                                  src={folderIconUrl}
                                  alt=""
                                  draggable={false}
                                  className="h-[17px] w-[20px] shrink-0 object-contain"
                                />
                              ) : (
                                <FileTypeIcon item={item} sizeClass="h-4 w-4" />
                              )}
                              <span className="truncate font-medium text-white/95">
                                {item.name}
                              </span>
                            </div>
                            <span className="truncate text-white/60">
                              {getReadableFileType(item)}
                            </span>
                            <span className="text-white/60">{formatBytes(item.size)}</span>
                            <span className="truncate text-white/60">
                              {item.modifiedTime ? formatRelativeTime(item.modifiedTime) : '—'}
                            </span>
                          </div>
                        );
                      })}
                    </div>
                  </div>
                </div>
              ) : (
                /* Tiles view */
                <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-2 lg:grid-cols-3">
                  {sortedItems.map((item) => {
                    const isSelected = selectedItemId === item.id;
                    const isCut = clipboard?.mode === 'cut' && clipboard.item.id === item.id;
                    return (
                      <div
                        key={item.id}
                        role="button"
                        tabIndex={0}
                        onClick={(e) => {
                          e.stopPropagation();
                          setSelectedItemId(item.id);
                        }}
                        onDoubleClick={(e) => {
                          e.stopPropagation();
                          void handleOpenOrPreview(item);
                        }}
                        onKeyDown={(e) => {
                          if (e.key === 'Enter') void handleOpenOrPreview(item);
                        }}
                        onContextMenu={(e) => {
                          e.preventDefault();
                          e.stopPropagation();
                          setSelectedItemId(item.id);
                          setContextMenu({ kind: 'item', item, x: e.clientX, y: e.clientY });
                        }}
                        className={`flex cursor-pointer items-center gap-3 rounded-[14px] px-3 py-2.5 transition-colors select-none ${
                          isSelected
                            ? 'bg-white/[0.12] ring-1 ring-white/20 backdrop-blur-sm'
                            : 'hover:bg-white/[0.06]'
                        } ${isCut ? 'opacity-55' : ''}`}
                      >
                        {item.isFolder ? (
                          <img
                            src={folderIconUrl}
                            alt=""
                            draggable={false}
                            className="h-[41px] w-[48px] shrink-0 object-contain"
                          />
                        ) : (
                          <div className="flex h-[42px] w-[38px] shrink-0 items-center justify-center rounded-[10px] bg-white/[0.05]">
                            <FileTypeIcon item={item} sizeClass="h-6 w-6" />
                          </div>
                        )}
                        <div className="min-w-0 flex-1">
                          <p className="truncate text-[13px] font-medium text-white/95">
                            {item.name}
                          </p>
                          {!item.isFolder && (
                            <p className="mt-0.5 truncate text-[11px] text-white/50">
                              {getReadableFileType(item)} · {formatBytes(item.size)}
                              {item.modifiedTime ? ` · ${formatRelativeTime(item.modifiedTime)}` : ''}
                            </p>
                          )}
                        </div>
                      </div>
                    );
                  })}
                </div>
              )}
            </div>
          )}
        </div>
      </section>

      <DriveContextMenu
        target={contextMenu}
        clipboard={clipboard}
        onAction={handleContextAction}
        onClose={() => setContextMenu(null)}
      />

      {/* Preview Modal */}
      {previewItem &&
        createPortal(
          <div
            className="fixed inset-0 z-[9990] flex items-center justify-center bg-black/60 p-6 backdrop-blur-md"
            onClick={() => setPreviewItem(null)}
          >
            <div
              onClick={(e) => e.stopPropagation()}
              className="flex max-h-[80vh] w-full max-w-2xl flex-col overflow-hidden rounded-[22px] border border-white/20 bg-[#141B25]/95 shadow-2xl backdrop-blur-xl"
            >
              <div className="flex items-center justify-between border-b border-white/10 px-5 py-3">
                <span className="truncate text-[14px] font-semibold text-white">
                  {previewItem.item.name}
                </span>
                <button
                  type="button"
                  onClick={() => setPreviewItem(null)}
                  className="cursor-pointer rounded-full p-1 text-white/60 hover:bg-white/10 hover:text-white"
                >
                  <X className="h-4 w-4" />
                </button>
              </div>
              <pre className="nexus-scroll flex-1 overflow-auto p-5 text-[12.5px] whitespace-pre-wrap text-white/85">
                {previewItem.content}
              </pre>
            </div>
          </div>,
          document.body
        )}

      {/* Get Info Glass Modal */}
      {infoItem &&
        createPortal(
          <div
            className="fixed inset-0 z-[9990] flex items-center justify-center bg-black/60 p-6 backdrop-blur-md"
            onClick={() => setInfoItem(null)}
          >
            <div
              onClick={(e) => e.stopPropagation()}
              className="w-full max-w-md rounded-[22px] border border-white/20 bg-[#161D29]/90 p-5 shadow-2xl backdrop-blur-xl"
            >
              <div className="flex items-start justify-between gap-3">
                <div className="flex items-center gap-3">
                  {infoItem.isFolder ? (
                    <img
                      src={folderIconUrl}
                      alt=""
                      draggable={false}
                      className="h-10 w-12 shrink-0 object-contain"
                    />
                  ) : (
                    <div className="flex h-11 w-11 items-center justify-center rounded-[12px] border border-white/15 bg-white/[0.06]">
                      <FileTypeIcon item={infoItem} sizeClass="h-5 w-5" />
                    </div>
                  )}
                  <div className="min-w-0">
                    <h3 className="truncate text-[15px] font-semibold text-white">
                      {infoItem.name}
                    </h3>
                    <p className="text-[11.5px] text-white/55">
                      {getReadableFileType(infoItem)}
                    </p>
                  </div>
                </div>
                <button
                  type="button"
                  onClick={() => setInfoItem(null)}
                  className="cursor-pointer rounded-full p-1 text-white/55 hover:bg-white/10 hover:text-white"
                >
                  <X className="h-4 w-4" />
                </button>
              </div>

              <div className="mt-4 space-y-2 rounded-[14px] border border-white/10 bg-black/25 p-3.5 text-[12.5px]">
                <div className="flex justify-between gap-3">
                  <span className="text-white/50">Kind</span>
                  <span className="text-right text-white/90">
                    {getReadableFileType(infoItem)}
                  </span>
                </div>
                <div className="flex justify-between gap-3">
                  <span className="text-white/50">Size</span>
                  <span className="text-right text-white/90">{formatBytes(infoItem.size)}</span>
                </div>
                <div className="flex justify-between gap-3">
                  <span className="text-white/50">Modified</span>
                  <span className="text-right text-white/90">
                    {infoItem.modifiedTime
                      ? `${new Date(infoItem.modifiedTime).toLocaleString()} (${formatRelativeTime(infoItem.modifiedTime)})`
                      : '—'}
                  </span>
                </div>
                <div className="flex justify-between gap-3">
                  <span className="text-white/50">Location</span>
                  <span className="truncate text-right text-white/90">{currentLocationPath}</span>
                </div>
                <div className="flex justify-between gap-3">
                  <span className="text-white/50">Drive ID</span>
                  <span className="truncate font-mono text-[11px] text-white/65">{infoItem.id}</span>
                </div>
              </div>

              <div className="mt-4 flex justify-end">
                <button
                  type="button"
                  onClick={() => setInfoItem(null)}
                  className="cursor-pointer rounded-full bg-white/15 px-4 py-1.5 text-[12px] font-medium text-white hover:bg-white/25"
                >
                  Done
                </button>
              </div>
            </div>
          </div>,
          document.body
        )}

      {/* Rename Glass Modal */}
      {renamingItem &&
        createPortal(
          <div
            className="fixed inset-0 z-[9990] flex items-center justify-center bg-black/60 p-6 backdrop-blur-md"
            onClick={() => setRenamingItem(null)}
          >
            <div
              onClick={(e) => e.stopPropagation()}
              className="w-full max-w-md rounded-[22px] border border-white/20 bg-[#161D29]/90 p-5 shadow-2xl backdrop-blur-xl"
            >
              <h3 className="text-[15px] font-semibold text-white">Rename Item</h3>
              <input
                type="text"
                autoFocus
                value={renameDraft}
                onChange={(e) => setRenameDraft(e.target.value)}
                onKeyDown={async (e) => {
                  if (e.key === 'Escape') setRenamingItem(null);
                  if (e.key === 'Enter' && renameDraft.trim() && !busy) {
                    setBusy(true);
                    try {
                      await nexusApi.renameDriveItem(renamingItem.id, renameDraft.trim());
                      setRenamingItem(null);
                      await loadFolder(currentFolderId);
                      onNotify('Item renamed');
                    } catch (err) {
                      onNotify(getErrorMessage(err));
                    } finally {
                      setBusy(false);
                    }
                  }
                }}
                className="mt-3 w-full rounded-[12px] border border-white/15 bg-[#222834] px-3 py-2 text-[13px] text-white focus:border-white/30 focus:outline-none"
              />
              <div className="mt-4 flex justify-end gap-2">
                <button
                  type="button"
                  onClick={() => setRenamingItem(null)}
                  className="cursor-pointer rounded-full bg-white/10 px-3.5 py-1.5 text-[12px] text-white/80 hover:bg-white/15"
                >
                  Cancel
                </button>
                <button
                  type="button"
                  disabled={busy || !renameDraft.trim()}
                  onClick={async () => {
                    setBusy(true);
                    try {
                      await nexusApi.renameDriveItem(renamingItem.id, renameDraft.trim());
                      setRenamingItem(null);
                      await loadFolder(currentFolderId);
                      onNotify('Item renamed');
                    } catch (err) {
                      onNotify(getErrorMessage(err));
                    } finally {
                      setBusy(false);
                    }
                  }}
                  className="cursor-pointer rounded-full bg-white/20 px-4 py-1.5 text-[12px] font-medium text-white hover:bg-white/30 disabled:opacity-50"
                >
                  Save
                </button>
              </div>
            </div>
          </div>,
          document.body
        )}

      {/* Move Modal */}
      {movingItem &&
        createPortal(
          <div
            className="fixed inset-0 z-[9990] flex items-center justify-center bg-black/60 p-6 backdrop-blur-md"
            onClick={() => setMovingItem(null)}
          >
            <div
              onClick={(e) => e.stopPropagation()}
              className="w-full max-w-md rounded-[22px] border border-white/20 bg-[#161D29]/90 p-5 shadow-2xl backdrop-blur-xl"
            >
              <h3 className="text-[15px] font-semibold text-white">
                Move &ldquo;{movingItem.name}&rdquo;
              </h3>
              <div className="mt-3 flex flex-col gap-2">
                {availableMoveTargets.map((target) => (
                  <button
                    key={target.id}
                    type="button"
                    onClick={async () => {
                      try {
                        await nexusApi.moveDriveItem(movingItem.id, target.id);
                        setMovingItem(null);
                        await loadFolder(currentFolderId);
                        onNotify(`Moved "${movingItem.name}"`);
                      } catch (err) {
                        onNotify(getErrorMessage(err));
                      }
                    }}
                    className="flex cursor-pointer items-center gap-2.5 rounded-[12px] border border-white/10 bg-[#222834] px-3 py-2 text-left text-[13px] text-white hover:border-white/25"
                  >
                    <img
                      src={folderIconUrl}
                      alt=""
                      draggable={false}
                      className="h-5 w-6 shrink-0 object-contain"
                    />
                    <span>{target.name}</span>
                  </button>
                ))}
              </div>
              <div className="mt-4 flex justify-end">
                <button
                  type="button"
                  onClick={() => setMovingItem(null)}
                  className="cursor-pointer rounded-full bg-white/10 px-3.5 py-1.5 text-[12px] text-white/80 hover:bg-white/15"
                >
                  Cancel
                </button>
              </div>
            </div>
          </div>,
          document.body
        )}

      {/* Delete Confirmation Glass Modal */}
      {confirmDeleteItem &&
        createPortal(
          <div
            className="fixed inset-0 z-[9995] flex items-center justify-center bg-black/65 p-6 backdrop-blur-md"
            onClick={() => setConfirmDeleteItem(null)}
          >
            <div
              onClick={(e) => e.stopPropagation()}
              className="w-full max-w-md rounded-[22px] border border-white/20 bg-[#161D29]/92 p-5 shadow-[0_24px_60px_rgba(0,0,0,0.6)] backdrop-blur-xl"
            >
              <div className="flex items-center gap-2.5">
                <div className="flex h-9 w-9 items-center justify-center rounded-full border border-red-400/35 bg-red-500/20 text-red-300">
                  <Trash2 className="h-4 w-4" />
                </div>
                <h3 className="text-[15.5px] font-semibold text-white">
                  Delete &ldquo;{confirmDeleteItem.name}&rdquo;?
                </h3>
              </div>
              <p className="mt-2.5 text-[13px] leading-relaxed text-white/70">
                This will move{' '}
                <span className="font-medium text-white">
                  {confirmDeleteItem.name}
                </span>{' '}
                to your Google Drive Trash. You can still recover it from Google
                Drive Trash if needed.
              </p>
              <div className="mt-5 flex justify-end gap-2">
                <button
                  type="button"
                  onClick={() => setConfirmDeleteItem(null)}
                  className="cursor-pointer rounded-full border border-white/15 bg-white/10 px-4 py-1.5 text-[12px] text-white/85 hover:bg-white/15"
                >
                  Cancel
                </button>
                <button
                  type="button"
                  disabled={busy}
                  onClick={async () => {
                    setBusy(true);
                    try {
                      await nexusApi.deleteDriveItem(confirmDeleteItem.id);
                      if (clipboard?.item.id === confirmDeleteItem.id) {
                        setClipboard(null);
                      }
                      if (selectedItemId === confirmDeleteItem.id) {
                        setSelectedItemId(null);
                      }
                      setConfirmDeleteItem(null);
                      await loadFolder(currentFolderId);
                      onNotify('Moved to Google Drive Trash');
                    } catch (err) {
                      const msg = getErrorMessage(err);
                      setError(msg);
                      onNotify(msg);
                    } finally {
                      setBusy(false);
                    }
                  }}
                  className="cursor-pointer rounded-full border border-red-400/40 bg-red-500/25 px-4 py-1.5 text-[12px] font-medium text-red-200 hover:bg-red-500/40 disabled:opacity-50"
                >
                  Delete
                </button>
              </div>
            </div>
          </div>,
          document.body
        )}
    </div>
  );
}
