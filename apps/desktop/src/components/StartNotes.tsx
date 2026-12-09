import { useState } from "react";
import { NotebookPen } from "lucide-react";
import { cn } from "../lib/cn";
import { message } from "../lib/dictation";
import { clock, liveLabel, openNotePanel, startNotes, useLiveNotes } from "../lib/meetings";
import { isNativeDesktop } from "../lib/native";

/** One click from anywhere: starts notes, or brings back the floating notes being taken. */
export function StartNotes({ compact = false }: { compact?: boolean }) {
  const live = useLiveNotes();
  const native = isNativeDesktop();
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  if (live)
    return (
      <a
        href={`#/meetings/${live.key}`}
        className={cn("notes-live", compact && "notes-live-compact")}
        aria-label={`${liveLabel(live)}, ${clock(live.elapsedMs)}. Open notes`}
        onClick={(event) => {
          if (!native) return;
          event.preventDefault();
          void openNotePanel(live.key).catch(() => {
            window.location.hash = `/meetings/${live.key}`;
          });
        }}
      >
        <span className="notes-dot" data-paused={live.paused} data-warn={live.micOnly} aria-hidden="true" />
        {!compact && <span className="min-w-0 flex-1 truncate">{liveLabel(live)}</span>}
        <span className="font-mono tabular-nums">{clock(live.elapsedMs)}</span>
      </a>
    );
  return (
    <div className={compact ? "" : "space-y-1"}>
      <button
        type="button"
        className={cn("vyrra-button recorder-primary", compact ? "px-3" : "w-full")}
        disabled={!native || busy}
        title={native ? undefined : "Open Vyrra Desktop to take notes"}
        onClick={() => {
          setBusy(true);
          setError("");
          startNotes()
            .catch((e: unknown) => {
              setError(message(e));
              window.location.hash = "/meetings";
            })
            .finally(() => setBusy(false));
        }}
      >
        <NotebookPen size={15} aria-hidden="true" />
        {compact ? <span className="sr-only">Start notes</span> : "Start notes"}
      </button>
      {error && !compact && (
        <p role="alert" className="px-1 text-xs leading-5 text-ink-soft">
          {error}
        </p>
      )}
    </div>
  );
}
