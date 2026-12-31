import {
  ArrowDownCircle,
  Calendar,
  ChevronRight,
  Clock,
  Cloud,
  FileText,
  FolderKanban,
  Globe,
  GraduationCap,
  NotebookPen,
  Sparkles,
  SquareCheck,
  Trash2,
  User,
  Wallet,
} from 'lucide-react';
import type { NavItem, NavSectionId } from '../../types/dashboard';

interface SidebarProps {
  items: NavItem[];
  activeId: NavSectionId;
  fullName: string;
  onSelect: (id: NavSectionId) => void;
}

const NAV_ICONS: Record<NavSectionId, React.ComponentType<{ className?: string; strokeWidth?: number }>> = {
  dashboard: Clock,
  'ai-assistant': Sparkles,
  tasks: SquareCheck,
  calendar: Calendar,
  notes: NotebookPen,
  university: GraduationCap,
  projects: FileText,
  finance: Wallet,
  business: ArrowDownCircle,
  drive: Cloud,
  network: Globe,
  trash: Trash2,
  settings: User,
};

export function Sidebar({ items, activeId, fullName, onSelect }: SidebarProps) {
  const mainItems = items.filter((item) => item.group === 'main');
  const managementItems = items.filter((item) => item.group === 'management');
  const locationItems = items.filter((item) => item.group === 'locations');

  const renderNavRow = (item: NavItem) => {
    const Icon = NAV_ICONS[item.id] ?? FolderKanban;
    const isActive = item.id === activeId;

    return (
      <button
        key={item.id}
        type="button"
        onClick={() => onSelect(item.id)}
        className={`group relative flex h-[36px] w-full shrink-0 cursor-pointer items-center gap-[8px] rounded-[10px] px-[8px] text-left transition-all duration-150 ease-out active:scale-[0.985] focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-white/45 ${
          isActive
            ? 'border border-white/25 bg-white/[0.08] text-white shadow-[inset_0_1px_0_rgba(255,255,255,0.08)]'
            : 'border border-transparent text-white/90 hover:border-white/10 hover:bg-white/[0.07] hover:text-white'
        }`}
      >
        <Icon
          className={`h-[16px] w-[16px] shrink-0 transition-colors ${
            isActive ? 'text-white/90' : 'text-[#999999] group-hover:text-white/80'
          }`}
          strokeWidth={1.85}
        />
        <span className="truncate text-[15px] font-medium leading-[20px]">
          {item.label}
        </span>
      </button>
    );
  };

  return (
    <aside
      aria-label="Primary Navigation"
      className="flex w-[240px] flex-1 min-h-0 flex-col overflow-hidden rounded-[25px]"
      style={{
        background: 'var(--bg-sidebar)',
        border: 'var(--border-card)',
        backdropFilter: 'blur(var(--blur-card))',
        WebkitBackdropFilter: 'blur(var(--blur-card))',
      }}
    >
      {/* Contact Header (92px) */}
      <div
        className="flex h-[92px] w-full shrink-0 flex-col items-center justify-center gap-[6px] py-[7px]"
        style={{ background: 'var(--bg-sidebar-header)' }}
      >
        <div
          className="flex h-[44px] w-[44px] items-center justify-center rounded-full shadow-sm"
          style={{ background: 'var(--bg-avatar)' }}
        >
          <User className="h-[24px] w-[24px] text-white" strokeWidth={2} />
        </div>

        <button
          type="button"
          onClick={() => onSelect('settings')}
          title="Open Settings & Google Integration"
          className={`flex h-[30px] cursor-pointer items-center gap-[4px] rounded-full px-[12px] pr-[8px] transition-all duration-150 ease-out hover:brightness-110 active:scale-[0.98] focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-white/45 ${
            activeId === 'settings' ? 'ring-1 ring-white/45' : ''
          }`}
          style={{
            background: 'var(--bg-pill-glass)',
            boxShadow: 'var(--shadow-pill-glass)',
          }}
        >
          <span className="max-w-[140px] truncate text-[15px] font-semibold leading-[20px] tracking-[-0.23px] text-white">
            {fullName}
          </span>
          <ChevronRight className="h-[13px] w-[13px] text-white/40" strokeWidth={2.4} />
        </button>
      </div>

      {/* Navigation Items */}
      <nav className="nexus-scroll flex flex-1 flex-col overflow-y-auto px-[14px] py-[10px]">
        <div className="flex flex-col gap-[1px]">
          {mainItems.map(renderNavRow)}
        </div>

        <div className="px-[4px] pt-[16px] pb-[7px] text-[13px] font-bold leading-[16px] text-white">
          Management
        </div>
        <div className="flex flex-col gap-[1px]">
          {managementItems.map(renderNavRow)}
        </div>

        <div className="px-[4px] pt-[16px] pb-[7px] text-[13px] font-bold leading-[16px] text-white">
          Locations
        </div>
        <div className="flex flex-col gap-[1px]">
          {locationItems.map(renderNavRow)}
        </div>
      </nav>
    </aside>
  );
}
