import { useEffect, useState } from "react";

import type { AppearanceSettings } from "../shared/types";

function prefersDark(): boolean {
  return typeof window !== "undefined" && window.matchMedia("(prefers-color-scheme: dark)").matches;
}

/**
 * Resolves Theme preference (system/light/dark) into the CSS variables used by
 * the entire shell, including while the splash screen is visible.
 */
export function useThemeSync(appearance: AppearanceSettings | undefined): void {
  const [systemDark, setSystemDark] = useState(prefersDark);

  useEffect(() => {
    const media = window.matchMedia("(prefers-color-scheme: dark)");
    const handleChange = (event: MediaQueryListEvent) => setSystemDark(event.matches);
    setSystemDark(media.matches);
    media.addEventListener("change", handleChange);
    return () => media.removeEventListener("change", handleChange);
  }, []);

  useEffect(() => {
    const preference = appearance?.theme ?? "system";
    const resolved = preference === "system" ? (systemDark ? "dark" : "light") : preference;
    const root = document.documentElement;

    root.dataset.theme = resolved;
    root.dataset.themePreference = preference;
    root.dataset.accent = appearance?.accent ?? "blue";
    root.style.colorScheme = resolved;
  }, [appearance?.theme, appearance?.accent, systemDark]);
}
