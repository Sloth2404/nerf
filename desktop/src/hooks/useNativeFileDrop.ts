import { useEffect, useRef } from "react";
import { getCurrentWebview } from "@tauri-apps/api/webview";

/**
 * Subscribes to Tauri's native OS file-drop events.
 *
 * Tauri intercepts file drops before the webview's DOM sees them, so this hook
 * is the only reliable way to receive real paths in the Send screen.
 */
export function useNativeFileDrop(
  onDrop: (paths: string[]) => void,
  onHoverChange: (hovering: boolean) => void,
): void {
  const dropRef = useRef(onDrop);
  const hoverRef = useRef(onHoverChange);

  useEffect(() => {
    dropRef.current = onDrop;
    hoverRef.current = onHoverChange;
  }, [onDrop, onHoverChange]);

  useEffect(() => {
    let disposed = false;
    let unlisten: (() => void) | undefined;

    getCurrentWebview()
      .onDragDropEvent((event) => {
        if (disposed) return;
        const payload = event.payload;

        if (payload.type === "enter" || payload.type === "over") {
          hoverRef.current(true);
        } else if (payload.type === "leave") {
          hoverRef.current(false);
        } else if (payload.type === "drop") {
          hoverRef.current(false);
          dropRef.current(payload.paths);
        }
      })
      .then((off) => {
        if (disposed) off();
        else unlisten = off;
      })
      .catch((cause: unknown) => {
        console.warn("Native file drop events are unavailable.", cause);
      });

    return () => {
      disposed = true;
      unlisten?.();
    };
  }, []);
}
