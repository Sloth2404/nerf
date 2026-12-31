import type { ReactNode } from "react";

import { cn } from "../../shared/cn";

interface SettingsGroupProps {
  title: string;
  children: ReactNode;
  footer?: ReactNode;
}

/** iOS-style grouped card: a quiet uppercase heading plus divided rows. */
export function SettingsGroup({ title, children, footer }: SettingsGroupProps) {
  return (
    <section aria-label={title}>
      <h2 className="mb-2 px-1 text-[11px] font-semibold uppercase tracking-[0.09em] text-faint">
        {title}
      </h2>
      <div className="overflow-hidden rounded-[20px] border border-line bg-surface shadow-[var(--shadow-sm)]">
        <div className="divide-y divide-line">{children}</div>
        {footer ? (
          <div className="border-t border-line bg-surface-2/50 px-5 py-3.5">{footer}</div>
        ) : null}
      </div>
    </section>
  );
}

interface SettingRowProps {
  title: string;
  description?: ReactNode;
  children?: ReactNode;
  align?: "center" | "start";
}

export function SettingRow({
  title,
  description,
  children,
  align = "center",
}: SettingRowProps) {
  return (
    <div
      className={cn(
        "flex flex-col gap-3 px-5 py-4 sm:flex-row sm:justify-between sm:gap-6",
        align === "center" ? "sm:items-center" : "sm:items-start",
      )}
    >
      <div className="min-w-0 max-w-[340px]">
        <p className="text-[13.5px] font-semibold tracking-[-0.005em] text-ink">{title}</p>
        {description ? (
          <p className="mt-0.5 text-[12px] leading-[1.5] text-muted">{description}</p>
        ) : null}
      </div>
      {children ? (
        <div className="flex min-w-0 shrink-0 flex-col items-start sm:items-end">
          {children}
        </div>
      ) : null}
    </div>
  );
}
