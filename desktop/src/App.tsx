import { MotionConfig } from "framer-motion";

import { AppShell } from "./components/layout/AppShell";
import { SplashScreen } from "./components/layout/SplashScreen";
import { TitleBar } from "./components/layout/TitleBar";
import { AppProvider, useApp } from "./hooks/useApp";
import { ToastProvider } from "./hooks/useToast";
import { useThemeSync } from "./hooks/useThemeSync";

function Root() {
  const { status, bootstrap, error, reload } = useApp();
  useThemeSync(bootstrap?.settings.appearance);

  const reduceMotion = bootstrap?.settings.appearance.reduceMotion ?? false;

  return (
    <MotionConfig reducedMotion={reduceMotion ? "always" : "user"}>
      <div className="flex h-full min-h-0 flex-col overflow-hidden bg-canvas text-ink">
        <TitleBar />
        {status === "ready" && bootstrap ? (
          <AppShell />
        ) : (
          <SplashScreen
            error={status === "error" ? error : null}
            onRetry={() => void reload()}
          />
        )}
      </div>
    </MotionConfig>
  );
}

export default function App() {
  return (
    <ToastProvider>
      <AppProvider>
        <Root />
      </AppProvider>
    </ToastProvider>
  );
}
