import type { ReactNode } from "react";
import { motion } from "framer-motion";

import { riseItem } from "../../animations/motion";

interface RiseProps {
  children: ReactNode;
  className?: string;
  as?: "div" | "section";
}

/**
 * Staggered entrance item. Reads its animation state from the nearest motion
 * page parent, so pages only need to set up the parent variants once.
 */
export function Rise({ children, className, as = "div" }: RiseProps) {
  const Component = as === "section" ? motion.section : motion.div;
  return (
    <Component variants={riseItem} className={className}>
      {children}
    </Component>
  );
}
