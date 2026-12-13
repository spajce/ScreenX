import clsx from "clsx";
import { History, Settings as SettingsIcon, Wrench } from "lucide-react";
import type { LucideIcon } from "lucide-react";
import { osFamily } from "../../lib/keys";
import type { Page } from "../../lib/types";

const NAV: ReadonlyArray<{ id: Page; label: string; icon: LucideIcon }> = [
  { id: "history", label: "History", icon: History },
  { id: "tools", label: "Tools", icon: Wrench },
  { id: "settings", label: "Settings", icon: SettingsIcon },
];

export function Rail({ page, onNavigate }: { page: Page; onNavigate: (page: Page) => void }) {
  // The macOS overlay title bar puts the traffic lights inside the rail's
  // top-left corner, so the logo starts below them.
  const mac = osFamily() === "mac";
  return (
    <nav
      aria-label="Primary"
      className={clsx(
        "flex w-16 shrink-0 flex-col items-center gap-1 border-r border-line bg-canvas px-2",
        mac ? "pb-3 pt-[52px]" : "py-3",
      )}
    >
      <div
        className="mb-2 flex size-9 items-center justify-center rounded-[10px] bg-accent font-sans text-[13px] font-bold text-accent-ink"
        aria-hidden
        title="ScreenX"
      >
        SX
      </div>

      {NAV.map((item) => {
        const active = page === item.id;
        const Icon = item.icon;
        return (
          <button
            key={item.id}
            type="button"
            aria-current={active ? "page" : undefined}
            aria-label={item.label}
            title={item.label}
            onClick={() => onNavigate(item.id)}
            className={clsx(
              "flex size-10 items-center justify-center rounded-[10px] transition-colors",
              active
                ? "bg-raised text-fg shadow-[inset_0_0_0_1px_var(--color-line)]"
                : "text-subtle hover:bg-raised/60 hover:text-muted",
            )}
          >
            <Icon className="size-[18px]" strokeWidth={1.75} aria-hidden />
          </button>
        );
      })}

      <div className="mt-auto flex flex-col items-center gap-1" aria-hidden>
        <span className="size-1.5 rounded-full bg-ok" />
      </div>
    </nav>
  );
}
