import { useEffect, useState, type MouseEvent, type ReactNode } from "react";
import { Copy, Minus, Square, X } from "lucide-react";

import { useApp } from "../../hooks/useApp";
import { cn } from "../../shared/cn";
import {
  closeWindow,
  isWindowMaximized,
  minimizeWindow,
  onWindowResized,
  toggleMaximizeWindow,
} from "../../services/window";
import { LogoMark } from "../brand/LogoMark";

interface CaptionButtonProps {
  label: string;
  onClick: () => void;
  danger?: boolean;
  children: ReactNode;
}

function CaptionButton({ label, onClick, danger = false, children }: CaptionButtonProps) {
  return (
    <button
      type="button"
      aria-label={label}
      title={label}
      onClick={onClick}
      className={cn(
        "flex h-full w-[46px] items-center justify-center transition-colors duration-150 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-[var(--focus-ring)]",
        danger
          ? "text-muted hover:bg-[#e81123] hover:text-white active:bg-[#c50f1f]"
          : "text-muted hover:bg-hover hover:text-ink",
      )}
    >
      {children}
    </button>
  );
}

/**
 * Custom frameless title bar. Drag regions use Tauri's `data-tauri-drag-region`
 * and the right-hand controls call the native window APIs.
 */
export function TitleBar() {
  const { bootstrap } = useApp();
  const [maximized, setMaximized] = useState(false);

  useEffect(() => {
    let active = true;
    let unlisten: (() => void) | undefined;

    const sync = async () => {
      try {
        const value = await isWindowMaximized();
        if (active) setMaximized(value);
      } catch {
        // Window APIs are unavailable when the UI is opened in a plain browser.
      }
    };

    void sync();
    onWindowResized(() => void sync())
      .then((off) => {
        if (active) unlisten = off;
        else off();
      })
      .catch(() => {
        // Non-Tauri preview: skip native resize events.
      });

    return () => {
      active = false;
      unlisten?.();
    };
  }, []);

  const handleToggleMaximize = async () => {
    try {
      await toggleMaximizeWindow();
      setMaximized(await isWindowMaximized());
    } catch (cause) {
      console.warn("Could not toggle maximize state.", cause);
    }
  };

  const handleDoubleClick = (event: MouseEvent<HTMLElement>) => {
    if ((event.target as HTMLElement).closest("button")) return;
    void handleToggleMaximize();
  };

  const runWindowAction = (action: () => Promise<void>) => {
    action().catch((cause: unknown) => console.warn("Window action failed.", cause));
  };

  return (
    <header
      onDoubleClick={handleDoubleClick}
      className="glass relative z-50 flex h-11 shrink-0 items-center border-b border-line bg-titlebar"
    >
      <div
        data-tauri-drag-region
        className="flex h-full w-[232px] shrink-0 items-center gap-2.5 pl-5"
      >
        <span data-tauri-drag-region className="pointer-events-none flex">
          <LogoMark size={22} />
        </span>
        <span
          data-tauri-drag-region
          className="pointer-events-none text-[15px] font-[650] tracking-[-0.025em] text-ink"
        >
          Nerf
        </span>
      </div>

      <div
        data-tauri-drag-region
        className="pointer-events-none flex h-full flex-1 items-center justify-center"
      >
        <span className="rounded-full border border-line bg-hover px-2.5 py-[3px] text-[10.5px] font-semibold tracking-[0.01em] text-muted">
          {bootstrap ? `Nerf ${bootstrap.app.version} · Direct transfer` : "Direct transfer"}
        </span>
      </div>

      <div className="flex h-full shrink-0 items-stretch">
        <CaptionButton label="Minimize" onClick={() => runWindowAction(minimizeWindow)}>
          <Minus size={14} strokeWidth={1.6} />
        </CaptionButton>
        <CaptionButton
          label={maximized ? "Restore" : "Maximize"}
          onClick={() => void handleToggleMaximize()}
        >
          {maximized ? (
            <Copy size={12} strokeWidth={1.5} />
          ) : (
            <Square size={11} strokeWidth={1.6} />
          )}
        </CaptionButton>
        <CaptionButton label="Close" danger onClick={() => runWindowAction(closeWindow)}>
          <X size={15} strokeWidth={1.6} />
        </CaptionButton>
      </div>
    </header>
  );
}
