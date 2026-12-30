import { useEffect, useLayoutEffect, useRef, useState, type ReactNode } from 'react';
import { createPortal } from 'react-dom';
import {
  ClipboardPaste,
  Copy,
  Download,
  Edit3,
  Eye,
  FolderOpen,
  FolderPlus,
  Info,
  RefreshCw,
  Scissors,
  Trash2,
  Upload,
} from 'lucide-react';
import type { DriveItem } from '../../types/models';

export interface DriveClipboard {
  mode: 'copy' | 'cut';
  item: DriveItem;
  sourceFolderId?: string;
}

export type DriveContextMenuTarget =
  | { kind: 'item'; item: DriveItem; x: number; y: number }
  | { kind: 'empty'; x: number; y: number };

export type DriveContextAction =
  | 'open'
  | 'copy'
  | 'cut'
  | 'paste'
  | 'rename'
  | 'download'
  | 'info'
  | 'delete'
  | 'new-folder'
  | 'upload'
  | 'refresh';

interface MenuEntry {
  id: DriveContextAction;
  label: string;
  icon: ReactNode;
  danger?: boolean;
  separatorBefore?: boolean;
  disabled?: boolean;
}

interface DriveContextMenuProps {
  target: DriveContextMenuTarget | null;
  clipboard: DriveClipboard | null;
  onAction: (action: DriveContextAction, item?: DriveItem) => void;
  onClose: () => void;
}

export function DriveContextMenu({
  target,
  clipboard,
  onAction,
  onClose,
}: DriveContextMenuProps) {
  const menuRef = useRef<HTMLDivElement>(null);
  const [coords, setCoords] = useState<{ left: number; top: number }>({ left: 0, top: 0 });
  const [activeIndex, setActiveIndex] = useState<number>(-1);

  const entries: MenuEntry[] = (() => {
    if (!target) return [];
    if (target.kind === 'empty') {
      const list: MenuEntry[] = [
        { id: 'new-folder', label: 'New Folder', icon: <FolderPlus className="h-3.5 w-3.5" /> },
        { id: 'upload', label: 'Upload File', icon: <Upload className="h-3.5 w-3.5" /> },
      ];
      if (clipboard) {
        list.push({
          id: 'paste',
          label: `Paste "${clipboard.item.name}"`,
          icon: <ClipboardPaste className="h-3.5 w-3.5" />,
        });
      }
      list.push({
        id: 'refresh',
        label: 'Refresh',
        icon: <RefreshCw className="h-3.5 w-3.5" />,
        separatorBefore: true,
      });
      return list;
    }

    const item = target.item;
    const canPaste = Boolean(clipboard && clipboard.item.id !== item.id);
    const list: MenuEntry[] = [
      {
        id: 'open',
        label: item.isFolder ? 'Open' : 'Open / Preview',
        icon: item.isFolder ? (
          <FolderOpen className="h-3.5 w-3.5" />
        ) : (
          <Eye className="h-3.5 w-3.5" />
        ),
      },
      {
        id: 'copy',
        label: 'Copy',
        icon: <Copy className="h-3.5 w-3.5" />,
        separatorBefore: true,
      },
      {
        id: 'cut',
        label: 'Cut',
        icon: <Scissors className="h-3.5 w-3.5" />,
      },
    ];
    if (canPaste && clipboard) {
      list.push({
        id: 'paste',
        label: item.isFolder ? `Paste into "${item.name}"` : `Paste "${clipboard.item.name}"`,
        icon: <ClipboardPaste className="h-3.5 w-3.5" />,
      });
    }
    list.push(
      {
        id: 'rename',
        label: 'Rename',
        icon: <Edit3 className="h-3.5 w-3.5" />,
        separatorBefore: true,
      },
      {
        id: 'download',
        label: 'Download',
        icon: <Download className="h-3.5 w-3.5" />,
      },
      {
        id: 'info',
        label: 'Get Info',
        icon: <Info className="h-3.5 w-3.5" />,
      },
      {
        id: 'delete',
        label: 'Delete',
        icon: <Trash2 className="h-3.5 w-3.5" />,
        danger: true,
        separatorBefore: true,
      }
    );
    return list;
  })();

  useLayoutEffect(() => {
    if (!target || !menuRef.current) return;
    const rect = menuRef.current.getBoundingClientRect();
    const pad = 10;
    const maxLeft = Math.max(pad, window.innerWidth - rect.width - pad);
    const maxTop = Math.max(pad, window.innerHeight - rect.height - pad);
    setCoords({
      left: Math.min(Math.max(pad, target.x), maxLeft),
      top: Math.min(Math.max(pad, target.y), maxTop),
    });
    setActiveIndex(-1);
  }, [target]);

  useEffect(() => {
    if (!target) return;

    const handlePointerDown = (e: MouseEvent) => {
      if (menuRef.current && !menuRef.current.contains(e.target as Node)) {
        onClose();
      }
    };

    const handleKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        e.preventDefault();
        onClose();
        return;
      }
      if (entries.length === 0) return;
      if (e.key === 'ArrowDown') {
        e.preventDefault();
        setActiveIndex((prev) => (prev + 1) % entries.length);
      } else if (e.key === 'ArrowUp') {
        e.preventDefault();
        setActiveIndex((prev) => (prev <= 0 ? entries.length - 1 : prev - 1));
      } else if (e.key === 'Enter' && activeIndex >= 0 && entries[activeIndex]) {
        e.preventDefault();
        const chosen = entries[activeIndex];
        if (!chosen.disabled) {
          onAction(chosen.id, target.kind === 'item' ? target.item : undefined);
          onClose();
        }
      }
    };

    const handleScroll = () => onClose();

    window.addEventListener('mousedown', handlePointerDown, true);
    window.addEventListener('keydown', handleKeyDown);
    window.addEventListener('resize', handleScroll);
    return () => {
      window.removeEventListener('mousedown', handlePointerDown, true);
      window.removeEventListener('keydown', handleKeyDown);
      window.removeEventListener('resize', handleScroll);
    };
  }, [target, entries, activeIndex, onAction, onClose]);

  if (!target) return null;

  return createPortal(
    <div
      ref={menuRef}
      role="menu"
      aria-label="Drive context menu"
      onContextMenu={(e) => e.preventDefault()}
      style={{
        position: 'fixed',
        left: `${coords.left}px`,
        top: `${coords.top}px`,
        zIndex: 9999,
        background: 'rgba(20, 26, 36, 0.86)',
        border: '1px solid rgba(255, 255, 255, 0.14)',
        backdropFilter: 'blur(26px) saturate(160%)',
        WebkitBackdropFilter: 'blur(26px) saturate(160%)',
        boxShadow: '0 20px 50px rgba(0, 0, 0, 0.55), inset 0 1px 0 rgba(255, 255, 255, 0.08)',
      }}
      className="min-w-[210px] origin-top-left animate-in fade-in zoom-in-95 rounded-[14px] p-1.5 text-[12.5px] text-white/90 duration-100 select-none"
    >
      {entries.map((entry, idx) => (
        <div key={entry.id}>
          {entry.separatorBefore && (
            <div className="my-1 h-px bg-white/10" role="separator" />
          )}
          <button
            type="button"
            role="menuitem"
            disabled={entry.disabled}
            onMouseEnter={() => setActiveIndex(idx)}
            onClick={() => {
              if (entry.disabled) return;
              onAction(entry.id, target.kind === 'item' ? target.item : undefined);
              onClose();
            }}
            className={`flex w-full cursor-pointer items-center gap-2.5 rounded-[9px] px-2.5 py-1.5 text-left transition-colors ${
              entry.danger
                ? activeIndex === idx
                  ? 'bg-red-500/25 text-red-200'
                  : 'text-red-300/90 hover:bg-red-500/20 hover:text-red-200'
                : activeIndex === idx
                ? 'bg-white/15 text-white'
                : 'text-white/85 hover:bg-white/12 hover:text-white'
            } disabled:cursor-default disabled:opacity-40`}
          >
            <span className={entry.danger ? 'text-red-300' : 'text-[#A9BCE1]'}>
              {entry.icon}
            </span>
            <span className="truncate font-medium">{entry.label}</span>
          </button>
        </div>
      ))}
    </div>,
    document.body
  );
}
