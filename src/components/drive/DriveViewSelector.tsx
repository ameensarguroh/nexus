import { useEffect, useLayoutEffect, useRef, useState, type ReactNode } from 'react';
import { createPortal } from 'react-dom';
import {
  AlignJustify,
  Check,
  ChevronDown,
  Grid2x2,
  Grid3x3,
  LayoutGrid,
  LayoutList,
  Maximize2,
  TableProperties,
} from 'lucide-react';

export type DriveViewMode =
  | 'extra-large'
  | 'large'
  | 'medium'
  | 'small'
  | 'list'
  | 'details'
  | 'tiles';

export const DRIVE_VIEW_OPTIONS: {
  id: DriveViewMode;
  label: string;
  tooltip: string;
  icon: ReactNode;
}[] = [
  {
    id: 'extra-large',
    label: 'Extra Large Icons',
    tooltip: 'Extra large folder and file icons (112px)',
    icon: <Maximize2 className="h-3.5 w-3.5" />,
  },
  {
    id: 'large',
    label: 'Large Icons',
    tooltip: 'Large folder and file icons (88px)',
    icon: <LayoutGrid className="h-3.5 w-3.5" />,
  },
  {
    id: 'medium',
    label: 'Medium Icons',
    tooltip: 'Medium folder and file icons (56px)',
    icon: <Grid2x2 className="h-3.5 w-3.5" />,
  },
  {
    id: 'small',
    label: 'Small Icons',
    tooltip: 'Compact small icons (28px)',
    icon: <Grid3x3 className="h-3.5 w-3.5" />,
  },
  {
    id: 'list',
    label: 'List',
    tooltip: 'Compact vertical list of filenames',
    icon: <AlignJustify className="h-3.5 w-3.5" />,
  },
  {
    id: 'details',
    label: 'Details',
    tooltip: 'Sortable columns: Name, Type, Size, Date Modified',
    icon: <TableProperties className="h-3.5 w-3.5" />,
  },
  {
    id: 'tiles',
    label: 'Tiles',
    tooltip: 'Horizontal tiles with icon and metadata',
    icon: <LayoutList className="h-3.5 w-3.5" />,
  },
];

interface DriveViewSelectorProps {
  value: DriveViewMode;
  onChange: (mode: DriveViewMode) => void;
}

export function DriveViewSelector({ value, onChange }: DriveViewSelectorProps) {
  const [open, setOpen] = useState(false);
  const btnRef = useRef<HTMLButtonElement>(null);
  const menuRef = useRef<HTMLDivElement>(null);
  const [pos, setPos] = useState<{ top: number; left: number }>({ top: 0, left: 0 });

  const activeOption =
    DRIVE_VIEW_OPTIONS.find((o) => o.id === value) ?? DRIVE_VIEW_OPTIONS[1];

  useLayoutEffect(() => {
    if (!open || !btnRef.current) return;
    const rect = btnRef.current.getBoundingClientRect();
    const menuWidth = 216;
    const left = Math.min(
      Math.max(10, rect.right - menuWidth),
      window.innerWidth - menuWidth - 10
    );
    setPos({
      top: Math.min(rect.bottom + 6, window.innerHeight - 280),
      left,
    });
  }, [open]);

  useEffect(() => {
    if (!open) return;
    const onDown = (e: MouseEvent) => {
      if (
        menuRef.current &&
        !menuRef.current.contains(e.target as Node) &&
        btnRef.current &&
        !btnRef.current.contains(e.target as Node)
      ) {
        setOpen(false);
      }
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') setOpen(false);
    };
    window.addEventListener('mousedown', onDown, true);
    window.addEventListener('keydown', onKey);
    return () => {
      window.removeEventListener('mousedown', onDown, true);
      window.removeEventListener('keydown', onKey);
    };
  }, [open]);

  return (
    <>
      <button
        ref={btnRef}
        type="button"
        title={`View: ${activeOption.label}`}
        aria-haspopup="menu"
        aria-expanded={open}
        onClick={() => setOpen((v) => !v)}
        className="flex cursor-pointer items-center gap-1.5 rounded-full border border-white/15 bg-white/[0.08] px-3 py-1 text-[12px] text-white/90 transition-colors hover:bg-white/15"
      >
        <span className="text-[#A9BCE1]">{activeOption.icon}</span>
        <span className="hidden sm:inline">{activeOption.label}</span>
        <ChevronDown
          className={`h-3 w-3 text-white/60 transition-transform ${open ? 'rotate-180' : ''}`}
        />
      </button>

      {open &&
        createPortal(
          <div
            ref={menuRef}
            role="menu"
            aria-label="Explorer view modes"
            style={{
              position: 'fixed',
              top: `${pos.top}px`,
              left: `${pos.left}px`,
              zIndex: 9998,
              background: 'rgba(20, 26, 36, 0.88)',
              border: '1px solid rgba(255, 255, 255, 0.14)',
              backdropFilter: 'blur(26px) saturate(160%)',
              WebkitBackdropFilter: 'blur(26px) saturate(160%)',
              boxShadow: '0 18px 46px rgba(0, 0, 0, 0.52)',
            }}
            className="w-[216px] rounded-[14px] p-1.5 text-[12.5px] text-white/90 select-none"
          >
            {DRIVE_VIEW_OPTIONS.map((opt, idx) => {
              const isActive = opt.id === value;
              const sep = idx === 4; // Separate icon sizes from list/details/tiles
              return (
                <div key={opt.id}>
                  {sep && <div className="my-1 h-px bg-white/10" role="separator" />}
                  <button
                    type="button"
                    role="menuitemradio"
                    aria-checked={isActive}
                    title={opt.tooltip}
                    onClick={() => {
                      onChange(opt.id);
                      setOpen(false);
                    }}
                    className={`flex w-full cursor-pointer items-center justify-between gap-2 rounded-[9px] px-2.5 py-1.5 text-left transition-colors ${
                      isActive
                        ? 'bg-white/15 font-medium text-white'
                        : 'text-white/80 hover:bg-white/10 hover:text-white'
                    }`}
                  >
                    <span className="flex items-center gap-2.5">
                      <span className="text-[#A9BCE1]">{opt.icon}</span>
                      <span>{opt.label}</span>
                    </span>
                    {isActive && <Check className="h-3.5 w-3.5 text-[#A9BCE1]" />}
                  </button>
                </div>
              );
            })}
          </div>,
          document.body
        )}
    </>
  );
}
