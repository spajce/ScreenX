import { useCallback, useEffect, useRef, useState } from "react";
import { convertFileSrc } from "@tauri-apps/api/core";
import { Check, Copy, Loader2, QrCode, ScanLine, ScanText } from "lucide-react";
import { api, inTauri } from "../../lib/bridge";
import { formatDimensions } from "../../lib/format";
import { formatShortcut } from "../../lib/keys";
import type { GeneratedQr, OcrResult, QrDetection, ToolRun } from "../../lib/types";
import { Button } from "../../components/ui/Button";
import { Kbd } from "../../components/ui/Kbd";
import { Section } from "../../components/ui/Section";

const SIZES = [256, 512, 1024] as const;

interface ToolsPageProps {
  run: ToolRun | null;
  onRunHandled: (nonce: number) => void;
}

export function ToolsPage({ run, onRunHandled }: ToolsPageProps) {
  const desktop = inTauri();
  const [text, setText] = useState("");
  const [size, setSize] = useState<(typeof SIZES)[number]>(512);
  const [generating, setGenerating] = useState(false);
  const [generated, setGenerated] = useState<GeneratedQr | null>(null);
  const [copied, setCopied] = useState<"path" | "text" | null>(null);
  const [error, setError] = useState<string | null>(null);

  const [scanning, setScanning] = useState(false);
  const [scanResult, setScanResult] = useState<QrDetection | null>(null);
  const [scanMessage, setScanMessage] = useState<string | null>(null);

  const [reading, setReading] = useState(false);
  const [ocr, setOcr] = useState<OcrResult | null>(null);
  const [ocrMessage, setOcrMessage] = useState<string | null>(null);
  const handledRun = useRef<number | null>(null);

  const copy = useCallback(async (value: string, kind: "path" | "text") => {
    try {
      await navigator.clipboard.writeText(value);
      setCopied(kind);
      window.setTimeout(() => setCopied((current) => (current === kind ? null : current)), 1600);
    } catch {
      setError("The clipboard is not available.");
    }
  }, []);

  const generate = async () => {
    if (!text.trim()) {
      setError("Enter some text or a link first.");
      return;
    }
    setGenerating(true);
    setError(null);
    try {
      setGenerated(await api.qrGenerate(text.trim(), size));
    } catch (reason) {
      setError(reason instanceof Error ? reason.message : "The QR code could not be generated.");
    } finally {
      setGenerating(false);
    }
  };

  const scanLatest = useCallback(async () => {
    setScanning(true);
    setError(null);
    setScanResult(null);
    setScanMessage(null);
    try {
      const history = await api.history({ limit: 20 });
      const image = history.find((item) => item.kind === "image");
      if (!image) {
        setScanMessage("There are no images in history yet.");
        return;
      }
      const detection = await api.qrScan(image.id);
      if (detection) {
        setScanResult(detection);
      } else {
        setScanMessage(`No QR code found in ${image.title ?? "the latest image"}.`);
      }
    } catch (reason) {
      setError(reason instanceof Error ? reason.message : "The capture could not be read.");
    } finally {
      setScanning(false);
    }
  }, []);

  const readLatest = useCallback(async () => {
    setReading(true);
    setError(null);
    setOcr(null);
    setOcrMessage(null);
    try {
      const history = await api.history({ limit: 20 });
      const image = history.find((item) => item.kind === "image");
      if (!image) {
        setOcrMessage("There are no images in history yet.");
        return;
      }
      setOcr(await api.ocrScan(image.id));
    } catch (reason) {
      setError(reason instanceof Error ? reason.message : "The text could not be read.");
    } finally {
      setReading(false);
    }
  }, []);

  useEffect(() => {
    if (!run || handledRun.current === run.nonce) return;
    handledRun.current = run.nonce;
    const section = document.getElementById(run.tool === "ocr" ? "tools-ocr" : "tools-qr");
    window.requestAnimationFrame(() => section?.scrollIntoView({ block: "start" }));
    if (run.tool === "ocr") {
      void readLatest();
    } else {
      void scanLatest();
    }
    onRunHandled(run.nonce);
  }, [onRunHandled, readLatest, run, scanLatest]);

  return (
    <div className="h-full overflow-y-auto">
      <div className="mx-auto flex w-full max-w-[780px] flex-col gap-4 px-6 py-5">
        <div>
          <h1 className="text-[17px] font-semibold tracking-[-0.015em]">Tools</h1>
          <p className="mt-0.5 text-[12.5px] text-muted">
            Small utilities that work on your captures without leaving the app.
          </p>
        </div>

        {!desktop ? (
          <p className="rounded-control border border-line bg-surface px-3 py-2 text-[12px] text-muted">
            QR tools run in the desktop app. Preview mode cannot save or scan files.
          </p>
        ) : null}

        <Section
          title="QR code"
          description="Encode a link or some text and save it as a PNG next to your screenshots."
        >
          <div className="px-4 py-4">
            <label htmlFor="qr-text" className="text-[12px] font-medium text-muted">
              Text or link
            </label>
            <textarea
              id="qr-text"
              value={text}
              onChange={(event) => setText(event.target.value)}
              rows={3}
              spellCheck={false}
              placeholder="https://example.com"
              className="mt-1.5 w-full resize-y rounded-control border border-line bg-canvas px-3 py-2 font-mono text-[12.5px] text-fg outline-none placeholder:text-subtle focus-visible:ring-2 focus-visible:ring-accent/60"
            />

            <div className="mt-3 flex flex-wrap items-center justify-between gap-3">
              <div className="flex items-center gap-1.5" role="group" aria-label="QR size">
                {SIZES.map((option) => (
                  <button
                    key={option}
                    type="button"
                    aria-pressed={size === option}
                    onClick={() => setSize(option)}
                    className={
                      size === option
                        ? "rounded-control border border-accent/50 bg-accent/15 px-2.5 py-1 font-mono text-[11.5px] text-accent"
                        : "rounded-control border border-line px-2.5 py-1 font-mono text-[11.5px] text-muted hover:text-fg"
                    }
                  >
                    {option}px
                  </button>
                ))}
              </div>
              <Button onClick={generate} disabled={!desktop || generating || !text.trim()}>
                {generating ? (
                  <Loader2 className="size-3.5 animate-spin" />
                ) : (
                  <QrCode className="size-3.5" />
                )}
                Generate
              </Button>
            </div>

            {generated ? (
              <div className="mt-4 flex flex-wrap items-center gap-4 rounded-control border border-line bg-canvas p-3">
                <img
                  src={convertFileSrc(generated.previewPath)}
                  alt={`QR code for ${text.trim()}`}
                  className="size-32 rounded-[6px] bg-white object-contain"
                />
                <div className="min-w-0 flex-1">
                  <p className="truncate text-[12.5px] text-fg">{generated.fileName}</p>
                  <p className="mt-0.5 font-mono text-[11px] text-subtle">
                    {formatDimensions(generated.width, generated.height)} · PNG
                  </p>
                  <Button
                    variant="secondary"
                    size="sm"
                    className="mt-2"
                    onClick={() => copy(generated.path, "path")}
                  >
                    {copied === "path" ? (
                      <Check className="size-3.5" />
                    ) : (
                      <Copy className="size-3.5" />
                    )}
                    {copied === "path" ? "Copied" : "Copy file path"}
                  </Button>
                </div>
              </div>
            ) : null}
          </div>
        </Section>

        <Section
          id="tools-qr"
          title="Scan a QR code"
          description="Read the code in your latest image capture. The viewer also scans any single image."
        >
          <div className="px-4 py-4">
            <div className="flex items-center justify-between gap-3">
              <p className="text-[12.5px] text-muted">
                Scans the newest image in history. Use <Kbd>{formatShortcut("CommandOrControl+V")}</Kbd> to
                paste a link instead if you only need the URL.
              </p>
              <Button variant="secondary" onClick={scanLatest} disabled={!desktop || scanning}>
                {scanning ? (
                  <Loader2 className="size-3.5 animate-spin" />
                ) : (
                  <ScanLine className="size-3.5" />
                )}
                Scan latest
              </Button>
            </div>

            {scanResult ? (
              <div className="mt-3 rounded-control border border-line bg-canvas p-3">
                <p className="text-[11px] font-medium uppercase tracking-[0.08em] text-subtle">
                  Decoded {scanResult.format.replace("_", " ")}
                </p>
                <p className="mt-1 break-all font-mono text-[12.5px] leading-relaxed text-fg">
                  {scanResult.text}
                </p>
                <div className="mt-3 flex items-center gap-2">
                  <Button
                    variant="secondary"
                    size="sm"
                    onClick={() => copy(scanResult.text, "text")}
                  >
                    {copied === "text" ? (
                      <Check className="size-3.5" />
                    ) : (
                      <Copy className="size-3.5" />
                    )}
                    {copied === "text" ? "Copied" : "Copy text"}
                  </Button>
                </div>
              </div>
            ) : scanMessage ? (
              <p className="mt-3 text-[12px] text-subtle">{scanMessage}</p>
            ) : null}
          </div>
        </Section>

        <Section
          id="tools-ocr"
          title="Read text"
          description="OCR the newest image capture. The first run downloads 12 MB of local models; later runs work offline."
        >
          <div className="px-4 py-4">
            <div className="flex items-center justify-between gap-3">
              <p className="text-[12.5px] text-muted">
                English and Latin scripts, printed text. Runs on the Rust side, never uploads the
                image.
              </p>
              <Button variant="secondary" onClick={readLatest} disabled={!desktop || reading}>
                {reading ? (
                  <Loader2 className="size-3.5 animate-spin" />
                ) : (
                  <ScanText className="size-3.5" />
                )}
                Read latest
              </Button>
            </div>

            {ocr ? (
              <div className="mt-3 rounded-control border border-line bg-canvas p-3">
                <p className="text-[11px] font-medium uppercase tracking-[0.08em] text-subtle">
                  {ocr.lines.length} lines · {ocr.engine} · {ocr.durationMs} ms
                </p>
                <pre className="mt-2 max-h-64 overflow-auto whitespace-pre-wrap font-mono text-[12.5px] leading-relaxed text-fg">
                  {ocr.text}
                </pre>
                <div className="mt-3 flex items-center gap-2">
                  <Button variant="secondary" size="sm" onClick={() => copy(ocr.text, "text")}>
                    {copied === "text" ? (
                      <Check className="size-3.5" />
                    ) : (
                      <Copy className="size-3.5" />
                    )}
                    {copied === "text" ? "Copied" : "Copy text"}
                  </Button>
                </div>
              </div>
            ) : ocrMessage ? (
              <p className="mt-3 text-[12px] text-subtle">{ocrMessage}</p>
            ) : null}
          </div>
        </Section>

        {error ? (
          <p role="alert" className="text-[12px] text-danger">
            {error}
          </p>
        ) : null}
      </div>
    </div>
  );
}
