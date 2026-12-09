import { useCallback, useEffect, useState } from "react";
import { AppWindow, Copy, Pause, Pin, PinOff, Play, Square } from "lucide-react";
import { Button } from "./ui";
import { QuietIcon } from "./QuietIcon";
import { AiNotes, Ask, MyNotes, Transcript, Warning } from "./MeetingNote";
import { message } from "../lib/dictation";
import {
  clock,
  duration,
  focusMeeting,
  isFinal,
  liveLabel,
  meetingNote,
  noteText,
  pauseNotes,
  phaseName,
  pinNotePanel,
  stopNotes,
  updateNote,
  useLiveLines,
  useLiveNotes,
  type MeetingPlan,
  type MeetingView,
} from "../lib/meetings";

const panelKey = () => /^#\/note-panel\/([0-9a-f]{64})$/.exec(window.location.hash)?.[1] ?? null;
function usePanelKey() {
  const [key, setKey] = useState(panelKey);
  useEffect(() => {
    const change = () => setKey(panelKey());
    window.addEventListener("hashchange", change);
    return () => window.removeEventListener("hashchange", change);
  }, []);
  return key;
}

/**
 * The floating notes window: one note on its own, above the call and anywhere on the desktop.
 * The transcript fills it. Your notes, questions and the AI notes sit underneath.
 */
export function NotePanel() {
  const key = usePanelKey();
  const [view, setView] = useState<MeetingView>();
  const [error, setError] = useState("");
  const live = useLiveNotes();
  const busy = Boolean(live) || Boolean(view?.writing?.length);
  const reload = useCallback(async () => {
    if (!key) return;
    setView(await meetingNote(key));
    setError("");
  }, [key]);
  useEffect(() => {
    if (!key) return;
    let mounted = true;
    const read = () =>
      meetingNote(key)
        .then((data) => {
          if (mounted) {
            setView(data);
            setError("");
          }
        })
        .catch((e: unknown) => {
          if (mounted) setError(message(e));
        });
    void read();
    // A hidden window skips the reads and catches up the moment it shows again.
    const visible = () => {
      if (document.visibilityState === "visible") void read();
    };
    const timer = setInterval(visible, busy ? 1000 : 3500);
    document.addEventListener("visibilitychange", visible);
    return () => {
      mounted = false;
      clearInterval(timer);
      document.removeEventListener("visibilitychange", visible);
    };
  }, [key, busy]);
  const plan = key ? view?.plans.find((p) => p.key === key) : undefined;
  if (view && plan) return <PanelNote key={plan.key} plan={plan} view={view} reload={reload} />;
  return (
    <main className="note-panel">
      <p role="status" className="p-4 text-sm text-ink-soft">
        {error || (view ? "These notes were deleted." : "Opening notes…")}
      </p>
    </main>
  );
}

type Tab = "ai" | "mine" | "ask";

function PanelNote({ plan, view, reload }: { plan: MeetingPlan; view: MeetingView; reload: () => Promise<void> }) {
  const live = useLiveNotes();
  const rec = live?.key === plan.key ? live : null;
  const lines = useLiveLines(plan.key);
  const final = isFinal(plan.phase);
  const [tab, setTab] = useState<Tab>(() => (final && plan.notes.trim() ? "ai" : "mine"));
  const [pinned, setPinned] = useState(true);
  const [titleDraft, setTitleDraft] = useState<string | null>(null);
  const [notice, setNotice] = useState("");
  const [working, setWorking] = useState(false);
  async function act(f: () => Promise<unknown>, done?: string) {
    setWorking(true);
    setNotice("");
    try {
      await f();
      if (done) setNotice(done);
    } catch (e) {
      setNotice(message(e));
    } finally {
      setWorking(false);
      await reload().catch(() => {});
    }
  }
  function saveTitle() {
    if (titleDraft === null) return;
    const next = titleDraft.trim();
    setTitleDraft(null);
    if (next !== (plan.title ?? "")) void act(() => updateNote(plan.key, { title: next }));
  }
  const warning = rec?.warning ?? plan.error;
  const writing = view.writing?.includes(plan.key) ?? false;
  const status = rec
    ? liveLabel(rec)
    : writing
      ? "Writing notes…"
      : final && plan.durationMs
        ? duration(plan.durationMs)
        : phaseName(plan.phase);
  const shown: Tab = tab === "ai" && !final ? "mine" : tab;
  const tabs: [Tab, string][] = [...(final ? ([["ai", "AI notes"]] as [Tab, string][]) : []), ["mine", "My notes"], ["ask", "Ask"]];
  return (
    <main className="note-panel" aria-label="Meeting notes">
      {/* Pause and Stop stay in reach at the top, however the window is sized. */}
      <header className="note-panel-bar">
        {rec && <span className="notes-dot" data-paused={rec.paused} data-warn={rec.micOnly} aria-hidden="true" />}
        <span role="status" className="min-w-0 truncate text-sm font-semibold text-ink">
          {status}
        </span>
        {rec && <span className="font-mono text-sm tabular-nums text-ink-soft">{clock(rec.elapsedMs)}</span>}
        <span className="flex-1" />
        <QuietIcon icon={AppWindow} label="Open in Vyrra" onClick={() => void act(() => focusMeeting(plan.key))} />
        <QuietIcon
          icon={pinned ? Pin : PinOff}
          label="Keep on top"
          aria-pressed={pinned}
          onClick={() => void act(async () => {
            await pinNotePanel(!pinned);
            setPinned(!pinned);
          })}
        />
        {final && (
          <QuietIcon
            icon={Copy}
            label="Copy notes"
            onClick={() => void act(() => navigator.clipboard.writeText(noteText(plan)), "Copied.")}
          />
        )}
        {rec && rec.phase !== "processing" && (
          <>
            <QuietIcon
              icon={rec.paused ? Play : Pause}
              label={rec.paused ? "Resume notes" : "Pause notes"}
              disabled={working || rec.phase === "opening"}
              onClick={() => void act(() => pauseNotes(!rec.paused))}
            />
            <Button className="recorder-primary" disabled={working} onClick={() => void act(stopNotes)}>
              <Square size={13} fill="currentColor" />
              Stop
            </Button>
          </>
        )}
      </header>
      <div className="note-panel-head">
        <input
          aria-label="Meeting title"
          className="note-title note-panel-title"
          value={titleDraft ?? plan.title ?? ""}
          placeholder={plan.event.title || "Meeting notes"}
          maxLength={200}
          onChange={(e) => setTitleDraft(e.target.value)}
          onBlur={saveTitle}
          onKeyDown={(e) => {
            if (e.key === "Enter") e.currentTarget.blur();
            if (e.key === "Escape") {
              setTitleDraft(null);
              e.currentTarget.blur();
            }
          }}
        />
        {warning && <Warning text={warning} live={Boolean(rec)} micOnly={Boolean(rec?.micOnly)} />}
        {notice && (
          <p role="status" className="text-sm text-ink-soft">
            {notice}
          </p>
        )}
      </div>
      <section className="note-panel-transcript" aria-label="Transcript">
        <Transcript plan={plan} live={Boolean(rec)} lines={lines} />
      </section>
      <section className="note-panel-bottom" aria-label="Your notes and questions">
        <div className="note-tabs" role="tablist" aria-label="Notes">
          {tabs.map(([id, name]) => (
            <button key={id} type="button" role="tab" aria-selected={shown === id} onClick={() => setTab(id)}>
              {name}
            </button>
          ))}
        </div>
        <div role="tabpanel" className="note-panel-tab" data-tab={shown}>
          {shown === "ai" ? (
            <AiNotes plan={plan} view={view} reload={reload} />
          ) : shown === "ask" ? (
            <Ask plan={plan} writer={view.writer ?? false} />
          ) : (
            <MyNotes plan={plan} live={Boolean(rec)} compact />
          )}
        </div>
      </section>
    </main>
  );
}
