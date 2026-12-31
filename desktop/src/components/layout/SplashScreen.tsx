import { motion } from "framer-motion";
import { CircleAlert, LoaderCircle, RefreshCw } from "lucide-react";

import { EASE_OUT } from "../../animations/motion";
import { LogoMark } from "../brand/LogoMark";
import { Button } from "../ui/Button";

interface SplashScreenProps {
  error: string | null;
  onRetry: () => void;
}

/** Startup state and the only recovery screen shown before the shell mounts. */
export function SplashScreen({ error, onRetry }: SplashScreenProps) {
  if (error) {
    return (
      <div className="flex min-h-0 flex-1 flex-col items-center justify-center px-8 text-center">
        <motion.div
          initial={{ opacity: 0, scale: 0.94 }}
          animate={{ opacity: 1, scale: 1 }}
          transition={{ duration: 0.3, ease: EASE_OUT }}
          className="flex h-14 w-14 items-center justify-center rounded-[18px] border border-line bg-surface text-danger shadow-[var(--shadow-sm)]"
        >
          <CircleAlert aria-hidden="true" size={24} strokeWidth={1.8} />
        </motion.div>
        <h1 className="mt-5 text-[22px] font-semibold tracking-[-0.03em] text-ink">
          Nerf couldn't start
        </h1>
        <p className="mt-2 max-w-[440px] text-[13.5px] leading-[1.6] text-muted">{error}</p>
        <Button className="mt-6" onClick={onRetry}>
          <RefreshCw aria-hidden="true" size={15} strokeWidth={2} />
          Try again
        </Button>
        <p className="mt-4 max-w-[430px] text-[11.5px] leading-relaxed text-faint">
          If this keeps happening, check that your Windows profile can write to its app data
          folder, then restart Nerf.
        </p>
      </div>
    );
  }

  return (
    <div className="flex min-h-0 flex-1 flex-col items-center justify-center px-8">
      <motion.div
        initial={{ opacity: 0, scale: 0.94, y: 6 }}
        animate={{ opacity: 1, scale: 1, y: 0 }}
        transition={{ duration: 0.45, ease: EASE_OUT }}
        className="flex flex-col items-center"
      >
        <div className="flex h-[72px] w-[72px] items-center justify-center rounded-[22px] border border-line bg-surface shadow-[var(--shadow-md)]">
          <LogoMark size={50} />
        </div>
        <p className="mt-5 text-[22px] font-semibold tracking-[-0.03em] text-ink">Nerf</p>
        <p className="mt-1.5 text-[13px] text-muted">Opening your private space…</p>
        <div className="mt-6 flex items-center gap-2 text-[11.5px] text-faint">
          <LoaderCircle
            aria-hidden="true"
            size={13}
            className="animate-spin motion-reduce:animate-none"
          />
          <span>Preparing settings and device identity</span>
        </div>
      </motion.div>
    </div>
  );
}
