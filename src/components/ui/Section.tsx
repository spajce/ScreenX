import type { ReactNode } from "react";
import clsx from "clsx";

interface SectionProps {
  id?: string;
  title: string;
  description?: string;
  action?: ReactNode;
  children: ReactNode;
  className?: string;
}

export function Section({ id, title, description, action, children, className }: SectionProps) {
  return (
    <section
      id={id}
      className={clsx("overflow-hidden rounded-panel border border-line bg-surface", className)}
    >
      <header className="flex items-start justify-between gap-4 border-b border-line px-4 py-3">
        <div className="min-w-0">
          <h2 className="text-[13px] font-semibold tracking-[-0.01em]">{title}</h2>
          {description ? <p className="mt-0.5 text-[12px] text-muted">{description}</p> : null}
        </div>
        {action ? <div className="shrink-0">{action}</div> : null}
      </header>
      <div className="divide-y divide-line">{children}</div>
    </section>
  );
}

interface RowProps {
  label: string;
  hint?: string;
  children?: ReactNode;
}

export function Row({ label, hint, children }: RowProps) {
  return (
    <div className="flex flex-wrap items-center justify-between gap-x-6 gap-y-2 px-4 py-3">
      <div className="min-w-0 flex-1">
        <div className="text-[13px] text-fg">{label}</div>
        {hint ? <div className="mt-0.5 text-[12px] leading-relaxed text-subtle">{hint}</div> : null}
      </div>
      <div className="flex shrink-0 items-center gap-2">{children}</div>
    </div>
  );
}
