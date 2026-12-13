/**
 * The border drawn around the area being recorded.
 *
 * It lives in its own click-through window that the display backend cannot
 * see (WDA_EXCLUDEFROMCAPTURE on Windows), so it guides the eye without
 * landing in the file.
 */
export function RecordingFrame() {
  return (
    <div className="pointer-events-none fixed inset-0">
      <div className="absolute inset-0 rounded-[6px] border-2 border-danger/90" />
      <span className="absolute left-2 top-2 flex items-center gap-1 rounded-md bg-danger px-1.5 py-0.5 font-mono text-[10px] font-semibold text-white shadow-card">
        <span className="h-1.5 w-1.5 rounded-full bg-white" aria-hidden />
        REC
      </span>
    </div>
  );
}
