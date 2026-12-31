import { useCallback, useEffect, useRef, useState } from "react";
import { AnimatePresence, motion } from "framer-motion";

import { pageVariants } from "../../animations/motion";
import type { Navigate, NavigationOptions, ScreenId } from "../../shared/types";
import { HistoryPage } from "../../pages/HistoryPage";
import { HomePage } from "../../pages/HomePage";
import { InternetPage } from "../../pages/InternetPage";
import { ReceivePage } from "../../pages/ReceivePage";
import { SendPage } from "../../pages/SendPage";
import { SettingsPage } from "../../pages/SettingsPage";
import { TransfersPage } from "../../pages/TransfersPage";
import { Sidebar } from "./Sidebar";

const PAGE_TITLES: Record<ScreenId, string> = {
  home: "Home",
  send: "Send files",
  internet: "Internet transfer",
  receive: "Receive files",
  transfers: "Transfers",
  history: "History",
  settings: "Settings",
};

export function AppShell() {
  const [screen, setScreen] = useState<ScreenId>("home");
  const [intent, setIntent] = useState<NavigationOptions>({});
  const mainRef = useRef<HTMLElement>(null);

  const navigate = useCallback<Navigate>((next, options) => {
    setIntent(options ?? {});
    setScreen(next);
  }, []);

  useEffect(() => {
    mainRef.current?.scrollTo({ top: 0 });
    document.title = `Nerf — ${PAGE_TITLES[screen]}`;
  }, [screen]);

  const content = (() => {
    switch (screen) {
      case "home":
        return <HomePage onNavigate={navigate} />;
      case "send":
        return (
          <SendPage
            onNavigate={navigate}
            initialDeviceId={intent.deviceId}
            initialPaths={intent.paths}
          />
        );
      case "internet":
        return (
          <InternetPage
            onNavigate={navigate}
            initialTransferId={intent.transferId}
          />
        );
      case "receive":
        return <ReceivePage onNavigate={navigate} />;
      case "transfers":
        return <TransfersPage onNavigate={navigate} />;
      case "history":
        return <HistoryPage onNavigate={navigate} />;
      case "settings":
        return <SettingsPage />;
    }
  })();

  return (
    <div className="flex min-h-0 flex-1">
      <Sidebar active={screen} onNavigate={navigate} />
      <main
        ref={mainRef}
        className="scroll-area relative min-w-0 flex-1 overflow-y-auto overflow-x-hidden"
      >
        <div className="mx-auto w-full max-w-[1120px] px-8 pb-16 pt-9 xl:px-10">
          <AnimatePresence mode="wait" initial={false}>
            <motion.div
              key={screen}
              variants={pageVariants}
              initial="initial"
              animate="animate"
              exit="exit"
            >
              {content}
            </motion.div>
          </AnimatePresence>
        </div>
      </main>
    </div>
  );
}
