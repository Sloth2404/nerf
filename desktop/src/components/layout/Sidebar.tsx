import { LayoutGroup, motion } from "framer-motion";
import {
  ArrowLeftRight,
  ChevronRight,
  Clock,
  Globe,
  Home,
  Inbox,
  Monitor,
  Send,
  Settings,
  type LucideIcon,
} from "lucide-react";

import { springSoft } from "../../animations/motion";
import { useApp } from "../../hooks/useApp";
import { cn } from "../../shared/cn";
import type { ScreenId } from "../../shared/types";

interface NavItem {
  id: ScreenId;
  label: string;
  icon: LucideIcon;
}

export const PRIMARY_NAV: ReadonlyArray<NavItem> = [
  { id: "home", label: "Home", icon: Home },
  { id: "send", label: "Send", icon: Send },
  { id: "internet", label: "Internet", icon: Globe },
  { id: "receive", label: "Receive", icon: Inbox },
  { id: "transfers", label: "Transfers", icon: ArrowLeftRight },
  { id: "history", label: "History", icon: Clock },
];

const SETTINGS_ITEM: NavItem = { id: "settings", label: "Settings", icon: Settings };

interface SidebarProps {
  active: ScreenId;
  onNavigate: (screen: ScreenId) => void;
}

interface SidebarButtonProps {
  item: NavItem;
  active: boolean;
  onSelect: () => void;
}

function SidebarButton({ item, active, onSelect }: SidebarButtonProps) {
  const Icon = item.icon;
  return (
    <button
      type="button"
      onClick={onSelect}
      aria-current={active ? "page" : undefined}
      className={cn(
        "relative flex h-9 w-full items-center gap-2.5 rounded-[10px] px-3 text-left text-[13.5px] font-medium tracking-[-0.005em] transition-colors duration-150 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--focus-ring)]",
        active ? "text-ink" : "text-muted hover:bg-hover hover:text-ink",
      )}
    >
      {active ? (
        <motion.span
          aria-hidden="true"
          layoutId="sidebar-active-pill"
          transition={springSoft}
          className="absolute inset-0 rounded-[10px] border border-line bg-surface shadow-[var(--shadow-sm)]"
        />
      ) : null}
      <Icon
        aria-hidden="true"
        size={17}
        strokeWidth={active ? 2 : 1.75}
        className={cn(
          "relative z-10 shrink-0 transition-colors",
          active ? "text-accent-ink" : "text-faint",
        )}
      />
      <span className="relative z-10">{item.label}</span>
    </button>
  );
}

export function Sidebar({ active, onNavigate }: SidebarProps) {
  const { bootstrap } = useApp();
  const deviceName = bootstrap?.settings.deviceName ?? "This PC";

  return (
    <aside className="glass flex w-[232px] shrink-0 flex-col border-r border-line bg-sidebar">
      <nav aria-label="Primary" className="flex-1 px-3 pb-3 pt-4">
        <LayoutGroup id="sidebar-navigation">
          <div className="space-y-0.5">
            {PRIMARY_NAV.map((item) => (
              <SidebarButton
                key={item.id}
                item={item}
                active={active === item.id}
                onSelect={() => onNavigate(item.id)}
              />
            ))}
          </div>
          <div className="my-3 h-px bg-line" />
          <div className="space-y-0.5">
            <SidebarButton
              item={SETTINGS_ITEM}
              active={active === SETTINGS_ITEM.id}
              onSelect={() => onNavigate(SETTINGS_ITEM.id)}
            />
          </div>
        </LayoutGroup>
      </nav>

      <div className="p-3">
        <button
          type="button"
          onClick={() => onNavigate("settings")}
          className="group flex w-full items-center gap-2.5 rounded-[14px] border border-line bg-surface p-2 text-left shadow-[var(--shadow-sm)] transition-colors duration-150 hover:bg-surface-2 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--focus-ring)]"
        >
          <span className="flex h-8 w-8 shrink-0 items-center justify-center rounded-[10px] bg-surface-2 text-muted">
            <Monitor aria-hidden="true" size={15} strokeWidth={1.8} />
          </span>
          <span className="min-w-0 flex-1">
            <span className="block truncate text-[12.5px] font-semibold tracking-[-0.005em] text-ink">
              {deviceName}
            </span>
            <span className="block text-[11px] text-faint">This PC · Settings</span>
          </span>
          <ChevronRight
            aria-hidden="true"
            size={14}
            className="shrink-0 text-faint transition-transform duration-150 group-hover:translate-x-0.5"
          />
        </button>
      </div>
    </aside>
  );
}
