import { convertFileSrc } from "@tauri-apps/api/core";
import { useEffect, useState } from "react";
import type { MouseEvent } from "react";
import clsx from "clsx";
import {
  Camera,
  Check,
  Copy,
  Eye,
  Film,
  FileText,
  Image as ImageIcon,
  Pencil,
  Pin,
  Search,
  Trash2,
} from "lucide-react";
import { api, AppError } from "../../lib/bridge";
import {
  CAPTURE_ACCELERATOR,
  formatShortcut,
  RECORD_ACCELERATOR,
} from "../../lib/keys";
import {
  fileName,
  formatBytes,
  formatClock,
  formatDimensions,
  formatDuration,
  relativeTime,
} from "../../lib/format";
import { useDebounced } from "../../lib/hooks";
import type { CaptureKind, CaptureSummary } from "../../lib/types";
import { Button } from "../../components/ui/Button";
import { Segmented } from "../../components/ui/Segmented";
import { Kbd } from "../../components/ui/Kbd";
import { CaptureViewer } from "./CaptureViewer";

type KindFilter = CaptureKind | "all";

const KIND_OPTIONS: ReadonlyArray<{ value: KindFilter; label: string }> = [
  { value: "all", label: "All" },
  { value: "image", label: "Images" },
  { value: "video", label: "Video" },
];

function KindIcon({ kind }: { kind: CaptureKind }) {
  const Icon = kind === "video" || kind === "gif" ? Film : kind === "file" ? FileText : ImageIcon;
  return <Icon className="size-3.5" strokeWidth={1.75} aria-hidden />;
}

function Thumb({ item }: { item: CaptureSummary }) {
  return (
    <div
      className={clsx(
        "relative flex h-11 w-[68px] shrink-0 items-center justify-center overflow-hidden rounded-[7px] border border-line",
        "bg-[linear-gradient(135deg,var(--color-raised),var(--color-surface))]",
      )}
      aria-hidden
    >
      {item.thumbPath ? (
        <img
          src={convertFileSrc(item.thumbPath)}
          alt=""
          className="size-full object-cover"
          draggable={false}
        />
      ) : (
        <span className="text-subtle">
          <KindIcon kind={item.kind} />
        </span>
      )}
      {item.durationMs != null ? (
        <span className="absolute right-1 bottom-1 rounded-[3px] bg-canvas/80 px-1 font-mono text-[9px] text-fg">
          {formatDuration(item.durationMs)}
        </span>
      ) : null}
    </div>
  );
}

function Row({
  item,
  selected,
  onPreview,
  onDeleted,
}: {
  item: CaptureSummary;
  selected: boolean;
  onPreview: () => void;
  onDeleted: () => void;
}) {
  const [copied, setCopied] = useState(false);
  const [confirmDelete, setConfirmDelete] = useState(false);

  useEffect(() => {
    if (!copied) return;
    const timer = window.setTimeout(() => setCopied(false), 1400);
    return () => window.clearTimeout(timer);
  }, [copied]);

  useEffect(() => {
    if (!confirmDelete) return;
    const timer = window.setTimeout(() => setConfirmDelete(false), 3000);
    return () => window.clearTimeout(timer);
  }, [confirmDelete]);

  async function copyPath(event: MouseEvent<HTMLButtonElement>) {
    event.stopPropagation();
    try {
      await navigator.clipboard.writeText(item.path);
      setCopied(true);
    } catch {
      setCopied(false);
    }
  }

  async function remove(event: MouseEvent<HTMLButtonElement>) {
    event.stopPropagation();
    if (!confirmDelete) {
      setConfirmDelete(true);
      return;
    }
    await api.deleteCapture(item.id);
    onDeleted();
  }

  return (
    <div
      role="button"
      tabIndex={0}
      aria-pressed={selected}
      aria-label={`${fileName(item.path)}, ${formatDimensions(item.width, item.height)}`}
      onClick={onPreview}
      onDoubleClick={() => {
        if (item.kind === "image") void api.editorOpen(item.id).catch(() => undefined);
      }}
      onKeyDown={(event) => {
        if (event.key === "Enter" || event.key === " ") {
          event.preventDefault();
          onPreview();
        }
      }}
      className={clsx(
        "group flex cursor-default items-center gap-3 px-4 py-2.5 outline-none transition-colors",
        selected ? "bg-raised" : "hover:bg-raised/60 focus-visible:bg-raised/60",
      )}
    >
      <Thumb item={item} />

      <div className="min-w-0 flex-1">
        <div className="flex min-w-0 items-center gap-1.5">
          <span className="truncate text-[13px] font-medium text-fg">
            {item.title ?? fileName(item.path)}
          </span>
          {item.pinned ? <Pin className="size-3 shrink-0 text-subtle" aria-label="Pinned" /> : null}
        </div>
        <div className="mt-0.5 flex items-center gap-1.5 truncate text-[11.5px] text-subtle">
          <span className="font-mono">{formatDimensions(item.width, item.height)}</span>
          <span aria-hidden>·</span>
          <span>{formatBytes(item.bytes)}</span>
          <span aria-hidden>·</span>
          <span className="font-mono">{formatClock(item.createdAt)}</span>
          {item.appName ? (
            <>
              <span aria-hidden>·</span>
              <span className="truncate">{item.appName}</span>
            </>
          ) : null}
        </div>
      </div>

      <div className="flex items-center gap-3">
        <span className="w-16 text-right text-[11.5px] text-subtle">
          {relativeTime(item.createdAt)}
        </span>
        <div
          className={clsx(
            "flex items-center gap-1 transition-opacity",
            copied || confirmDelete || selected
              ? "opacity-100"
              : "opacity-0 group-hover:opacity-100 group-focus-visible:opacity-100",
          )}
        >
          <Button
            variant="ghost"
            size="sm"
            onClick={(event) => {
              event.stopPropagation();
              onPreview();
            }}
            aria-label="Preview capture"
            title="Preview"
          >
            <Eye className="size-3.5" />
          </Button>
          {item.kind === "image" ? (
            <Button
              variant="ghost"
              size="sm"
              onClick={(event) => {
                event.stopPropagation();
                void api.editorOpen(item.id).catch(() => undefined);
              }}
              aria-label="Annotate capture"
              title="Annotate"
            >
              <Pencil className="size-3.5" />
            </Button>
          ) : null}
          {item.kind === "image" ? (
            <Button
              variant="ghost"
              size="sm"
              onClick={(event) => {
                event.stopPropagation();
                void api.pinCapture(item.id).catch(() => undefined);
              }}
              aria-label="Pin capture"
              title="Pin"
            >
              <Pin className="size-3.5" />
            </Button>
          ) : null}
          <Button
            variant="ghost"
            size="sm"
            onClick={copyPath}
            aria-label={copied ? "Path copied" : "Copy path"}
            title="Copy path"
          >
            {copied ? <Check className="size-3.5 text-ok" /> : <Copy className="size-3.5" />}
          </Button>
          <Button
            variant="ghost"
            size="sm"
            onClick={remove}
            aria-label={confirmDelete ? "Confirm delete" : "Delete capture"}
            title={confirmDelete ? "Click again to delete" : "Delete"}
            className={confirmDelete ? "text-danger" : undefined}
          >
            <Trash2 className="size-3.5" />
            {confirmDelete ? <span className="text-[11px]">Delete?</span> : null}
          </Button>
        </div>
      </div>
    </div>
  );
}

export function HistoryPage({
  onOpenFolder,
  refreshKey = 0,
}: {
  onOpenFolder?: () => void;
  refreshKey?: number;
}) {
  const [query, setQuery] = useState("");
  const [kind, setKind] = useState<KindFilter>("all");
  const [items, setItems] = useState<CaptureSummary[] | null>(null);
  const [error, setError] = useState<AppError | null>(null);
  const [selected, setSelected] = useState<string | null>(null);
  const [viewer, setViewer] = useState<CaptureSummary | null>(null);
  const [changed, setChanged] = useState(0);
  const debounced = useDebounced(query, 120);

  async function load(kindValue: KindFilter, queryValue: string) {
    setError(null);
    try {
      const list = await api.history({ query: queryValue, kind: kindValue });
      setItems(list);
    } catch (cause) {
      setError(
        cause instanceof AppError
          ? cause
          : new AppError({ code: "UNKNOWN", message: String(cause) }),
      );
    }
  }

  useEffect(() => {
    let cancelled = false;
    const openFromHash = () => {
      const previewId = new URLSearchParams(window.location.hash.slice(1)).get("preview");
      if (!previewId) return;
      api
        .history({ query: "", limit: 200 })
        .then((list) => {
          const found = list.find((entry) => entry.id === previewId);
          if (!cancelled && found) {
            setSelected(found.id);
            setViewer(found);
          }
        })
        .catch(() => undefined);
    };
    openFromHash();
    window.addEventListener("hashchange", openFromHash);
    return () => {
      cancelled = true;
      window.removeEventListener("hashchange", openFromHash);
    };
  }, []);

  useEffect(() => {
    let cancelled = false;
    setError(null);
    api
      .history({ query: debounced, kind })
      .then((list) => {
        if (!cancelled) setItems(list);
      })
      .catch((cause: unknown) => {
        if (!cancelled) {
          setError(
            cause instanceof AppError
              ? cause
              : new AppError({ code: "UNKNOWN", message: String(cause) }),
          );
        }
      });
    return () => {
      cancelled = true;
    };
  }, [debounced, kind, refreshKey, changed]);

  const totalBytes = (items ?? []).reduce((sum, item) => sum + item.bytes, 0);

  return (
    <div className="flex h-full min-h-0 flex-col">
      <header className="flex items-center gap-3 px-5 pb-3 pt-4">
        <div>
          <h1 className="text-[17px] font-semibold tracking-[-0.02em]">History</h1>
          <p className="mt-0.5 text-[12px] text-muted">
            Every capture lands here — searchable, recent first.
          </p>
        </div>
        <div className="ml-auto flex items-center gap-2">
          <label className="relative">
            <Search
              className="pointer-events-none absolute left-2.5 top-1/2 size-3.5 -translate-y-1/2 text-subtle"
              aria-hidden
            />
            <input
              value={query}
              onChange={(event) => setQuery(event.target.value)}
              placeholder="Search title, app, filename"
              aria-label="Search captures"
              className="h-8 w-60 rounded-control border border-line bg-surface pl-8 pr-3 text-[12.5px] text-fg placeholder:text-subtle focus:border-line-strong focus:outline-none"
            />
          </label>
          <Segmented
            label="Filter by kind"
            value={kind}
            options={KIND_OPTIONS}
            onChange={setKind}
          />
        </div>
      </header>

      <div className="min-h-0 flex-1 overflow-y-auto border-t border-line">
        {error ? (
          <div className="m-5 rounded-panel border border-danger/30 bg-danger/10 px-4 py-3">
            <p className="text-[13px] font-medium text-danger">{error.message}</p>
            {error.hint ? <p className="mt-1 text-[12px] text-muted">{error.hint}</p> : null}
            <Button className="mt-3" size="sm" onClick={() => void load(kind, debounced)}>
              Try again
            </Button>
          </div>
        ) : items === null ? (
          <div className="space-y-1 p-3" aria-busy>
            {Array.from({ length: 5 }).map((_, index) => (
              <div key={index} className="flex items-center gap-3 px-1 py-2.5">
                <div className="h-11 w-[68px] animate-pulse rounded-[7px] bg-raised" />
                <div className="flex-1 space-y-2">
                  <div className="h-3 w-48 animate-pulse rounded bg-raised" />
                  <div className="h-2.5 w-32 animate-pulse rounded bg-raised" />
                </div>
              </div>
            ))}
          </div>
        ) : items.length === 0 ? (
          <div className="flex h-full flex-col items-center justify-center gap-3 px-6 text-center">
            <div className="flex size-11 items-center justify-center rounded-xl border border-line bg-surface">
              <Camera className="size-5 text-muted" strokeWidth={1.5} aria-hidden />
            </div>
            <div>
              <p className="text-[13px] font-medium">No captures yet</p>
              <p className="mt-1 max-w-xs text-[12px] leading-relaxed text-subtle">
                Press <Kbd>{formatShortcut(CAPTURE_ACCELERATOR)}</Kbd> to grab a region, or capture a
                window with <Kbd>{formatShortcut(RECORD_ACCELERATOR)}</Kbd>.
              </p>
            </div>
            {onOpenFolder ? (
              <Button
                variant="secondary"
                size="sm"
                onClick={onOpenFolder}
                disabled
                title="Arrives in M0.1"
              >
                Open captures folder
              </Button>
            ) : null}
          </div>
        ) : (
          <div className="divide-y divide-line/70">
            {items.map((item) => (
              <Row
                key={item.id}
                item={item}
                selected={selected === item.id}
                onPreview={() => {
                  setSelected(item.id);
                  setViewer(item);
                }}
                onDeleted={() => {
                  setViewer(null);
                  void load(kind, debounced);
                }}
              />
            ))}
          </div>
        )}
      </div>

      <footer className="flex h-8 shrink-0 items-center justify-between border-t border-line px-5 text-[11.5px] text-subtle">
        <span>
          {items === null ? "Loading…" : `${items.length} ${items.length === 1 ? "item" : "items"}`}
          {query.trim() ? ` matching “${query.trim()}”` : ""}
        </span>
        <span className="font-mono">{items?.length ? formatBytes(totalBytes) : "—"}</span>
      </footer>

      {viewer ? (
        <CaptureViewer
          item={viewer}
          onClose={() => setViewer(null)}
          onChanged={() => setChanged((value) => value + 1)}
          onOpenEditor={(id) => {
            setViewer(null);
            void api.editorOpen(id).catch(() => undefined);
          }}
        />
      ) : null}
    </div>
  );
}
