import { PureComponent, createRef, memo, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import {
  ArrowLeft,
  Copy,
  Download,
  ExternalLink,
  LoaderCircle,
  Pause,
  PictureInPicture2,
  Play,
  RefreshCw,
  Send,
  Sparkles,
  Square,
  Trash2,
  X,
} from "lucide-react";
import { invoke } from "@tauri-apps/api/core";
import { Button } from "./ui";
import { QuietIcon } from "./QuietIcon";
import { NoteText } from "./NoteText";
import { SystemAudioFix } from "./SystemAudioFix";
import { message } from "../lib/dictation";
import { isNativeDesktop } from "../lib/native";
import { formatSize, writer as writerModel, writerStatus } from "../lib/models";
import {
  afterRefusal,
  askMeeting,
  clock,
  duration,
  isFinal,
  meetingAction,
  noteText,
  noteTitle,
  openMeetingLink,
  openNotePanel,
  openPrivacySettings,
  pauseNotes,
  phaseName,
  stopNotes,
  systemAudioAdvice,
  transcriptTurns,
  unsavedTurns,
  updateNote,
  useLiveLines,
  useLiveNotes,
  useSystemAudioAccess,
  warningPane,
  writeNotes,
  type LiveLine,
  type MeetingPlan,
  type MeetingView,
  type TranscriptTurn,
} from "../lib/meetings";

const when = (ms: number) =>
  new Date(ms).toLocaleString(undefined, {
    weekday: "short",
    month: "short",
    day: "numeric",
    hour: "numeric",
    minute: "2-digit",
  });

/**
 * A capture warning as one quiet line, with the way out when the call’s audio is missing. `micOnly`
 * is set while these notes record the microphone alone, because a later warning can replace the one
 * that says so.
 */
export function Warning({ text, live, micOnly }: { text: string; live: boolean; micOnly: boolean }) {
  const pane = warningPane(text);
  const access = useSystemAudioAccess(`${live} ${micOnly}`);
  const advice = systemAudioAdvice(access, micOnly || pane === "screen", live);
  // The saved sentence explains the macOS setting at length. The page says it in a few words and
  // keeps the rest for anyone who points at it.
  const refused = pane === "screen";
  const said = refused
    ? [live ? "Mic only. The call’s audio isn’t being recorded." : "Mic only. The call’s audio wasn’t recorded.", afterRefusal(text)]
        .filter(Boolean)
        .join(" ")
    : text;
  return (
    <p className="quiet-warning" role="note" title={refused ? text : undefined}>
      <span>{said}</span>
      {advice === "repair" && <SystemAudioFix live={live} />}
      {advice === "restart" && <span>Reopen Vyrra to record system audio.</span>}
      {advice === "fixed" && <span>System audio is on now.</span>}
      {pane === "microphone" && (
        <button type="button" className="quiet-link" onClick={() => void openPrivacySettings(pane).catch(() => {})}>
          Open Settings
        </button>
      )}
    </p>
  );
}

/**
 * Saves what the user types shortly after they pause, and once more when the view closes. Notes
 * typed in the other window replace these while nothing typed here is waiting to be saved.
 * `compact` leaves out the heading, for the floating notes, where the tab already says what it is.
 */
export function MyNotes({ plan, live, compact = false }: { plan: MeetingPlan; live: boolean; compact?: boolean }) {
  const [text, setText] = useState(plan.mine ?? "");
  const [status, setStatus] = useState("");
  // The stored notes as this view last read them.
  const stored = plan.mine ?? "";
  const [seen, setSeen] = useState(stored);
  if (stored !== seen) {
    setSeen(stored);
    // Nothing typed here is waiting to be saved, so show what the other window saved.
    if (text === seen) setText(stored);
  }
  const saved = useRef(plan.mine ?? "");
  const latest = useRef(text);
  useEffect(() => {
    latest.current = text;
    if (text === saved.current) return;
    // Already stored, by this view or the other window.
    if (text === seen) {
      saved.current = text;
      return;
    }
    const timer = setTimeout(() => {
      updateNote(plan.key, { mine: text })
        .then(() => {
          saved.current = text;
          setStatus("Saved");
        })
        .catch((e: unknown) => setStatus(message(e)));
    }, 600);
    return () => clearTimeout(timer);
  }, [text, plan.key, seen]);
  useEffect(
    () => () => {
      if (latest.current !== saved.current) void updateNote(plan.key, { mine: latest.current }).catch(() => {});
    },
    [plan.key],
  );
  if (compact)
    return (
      <section className="my-notes my-notes-compact" data-live={live}>
        <textarea
          aria-label="My notes"
          className="notepad"
          autoFocus={live}
          placeholder="Your notes…"
          value={text}
          onChange={(e) => {
            setText(e.target.value);
            setStatus("");
          }}
        />
        {status && status !== "Saved" && (
          <p role="status" className="text-xs text-ink-soft">
            {status}
          </p>
        )}
      </section>
    );
  return (
    <section aria-labelledby="my-notes" className="my-notes space-y-2" data-live={live}>
      <div className="flex items-center justify-between">
        <h2 id="my-notes" className="note-section-title">
          My notes
        </h2>
        {status && (
          <span role="status" className="text-xs text-ink-faint">
            {status}
          </span>
        )}
      </div>
      <textarea
        aria-labelledby="my-notes"
        className="notepad"
        autoFocus={live}
        placeholder="Your notes…"
        value={text}
        onChange={(e) => {
          setText(e.target.value);
          setStatus("");
        }}
      />
    </section>
  );
}

function Turn({ turn, live = false, continues = false }: { turn: TranscriptTurn; live?: boolean; continues?: boolean }) {
  return (
    // Live lines are read out once they are saved, not every time their words change.
    <div className="transcript-turn" data-mine={turn.mine} data-continues={continues || undefined} aria-hidden={live || undefined}>
      {!continues && <p className="transcript-who">{turn.who || "Speaker"}</p>}
      {turn.lines.map((line, i) => (
        <p key={i} className="transcript-line" data-soft={line.soft || undefined}>
          <span className="transcript-time">{line.time ?? ""}</span>
          <span>{line.text}</span>
        </p>
      ))}
    </div>
  );
}
/** The saved transcript. It renders again when a line is saved, not each time the live lines under it change. */
const SavedTurns = memo(function SavedTurns({ turns }: { turns: TranscriptTurn[] }) {
  return turns.map((turn, i) => <Turn key={i} turn={turn} />);
});

/** How near its end, in pixels, a view still counts as being there. */
const AT_END = 8;

/**
 * The scrolling view of the transcript. While `on`, it keeps to its end as words arrive, until
 * the reader scrolls up, and again once they are back at the end.
 *
 * A class, because React shows only a class the page as it is before a change. A scroll can
 * show in the view before its event arrives. New words then move the end away, and how far
 * from it the reader was can no longer be told.
 *
 * Pure, and handed the same children until a word changes, so it is drawn again for new words
 * and not for the note's clock. A view put at its end three times a second can't be left by
 * scrolling slowly.
 */
class Following extends PureComponent<{ on: boolean; children: ReactNode }> {
  private view = createRef<HTMLDivElement>();
  private following = true;
  /** Where the view was when it was last looked at. A view that got shorter has not moved up. */
  private top = 0;
  /** How wide and how tall the view was when its size was last taken in. */
  private width = 0;
  private height = 0;

  /** Takes in where the reader is: when they scroll, and before the page changes under them. */
  private look = () => {
    const el = this.view.current;
    if (!el) return;
    // A window that changes size wraps the lines anew, and the browser moves the view to keep its place.
    const resized = this.sized(el);
    const top = el.scrollTop;
    // A line that gets shorter moves the view up too, but leaves it at the end.
    if (el.scrollHeight - top - el.clientHeight < AT_END) this.following = true;
    else if (top < this.top && !resized) {
      // WebKit takes a pixel back a frame after it moved the view for a new size. A lone pixel up
      // is not the reader's. It stays counted, so the next one adds to it.
      if (this.top - top <= 1) return;
      this.following = false;
    }
    this.top = top;
  };

  /** Takes in the view's size, and says whether it changed. */
  private sized(el: HTMLDivElement) {
    const changed = el.clientWidth !== this.width || el.clientHeight !== this.height;
    this.width = el.clientWidth;
    this.height = el.clientHeight;
    return changed;
  }

  private keepUp() {
    const el = this.view.current;
    if (!el) return;
    // New words change the view's size as well when they bring its scrollbar. No window did that.
    this.sized(el);
    if (!this.props.on || !this.following) return;
    el.scrollTop = el.scrollHeight;
    // The scroll that follows is measured from here, not from where the view was before.
    this.top = el.scrollTop;
  }

  componentDidMount() {
    this.keepUp();
  }

  getSnapshotBeforeUpdate() {
    this.look();
    return null;
  }

  componentDidUpdate() {
    this.keepUp();
  }

  render() {
    return (
      <div
        ref={this.view}
        className="transcript-scroll"
        aria-live={this.props.on ? "polite" : "off"}
        onScroll={this.look}
      >
        {this.props.children}
      </div>
    );
  }
}

/** The saved transcript, followed while notes run by the lines that are still being said. */
export function Transcript({ plan, live, lines }: { plan: MeetingPlan; live: boolean; lines: LiveLine[] }) {
  const turns = useMemo(() => transcriptTurns(plan.transcript), [plan.transcript]);
  // The same words stay the same children, so the view isn't drawn again while only the clock moves.
  const said = useMemo(() => {
    const unsaved = unsavedTurns(turns, lines);
    if (!turns.length && !unsaved.length) return null;
    return (
      <>
        <SavedTurns turns={turns} />
        {unsaved.map((turn, i) => (
          <Turn key={i} turn={turn} live continues={i === 0 && turns.at(-1)?.who === turn.who} />
        ))}
      </>
    );
  }, [turns, lines]);
  if (!said)
    return (
      <p className="p-4 text-sm leading-6 text-ink-soft">
        {live ? "Listening…" : plan.phase === "processing" ? "Finishing…" : "No speech captured."}
      </p>
    );
  return <Following on={live}>{said}</Following>;
}

export function Ask({ plan, writer }: { plan: MeetingPlan; writer: boolean }) {
  const [question, setQuestion] = useState("");
  const [answers, setAnswers] = useState<{ q: string; a: string }[]>([]);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  if (!writer)
    return (
      <p className="p-4 text-sm leading-6 text-ink-soft">Asking needs the on-device writing model.</p>
    );
  return (
    <div className="flex h-full flex-col">
      <div className="min-h-0 flex-1 space-y-4 overflow-y-auto p-4">
        {!answers.length && !busy && (
          <p className="text-sm leading-6 text-ink-soft">Ask anything about this meeting.</p>
        )}
        {answers.map((item, i) => (
          <div key={i} className="space-y-1">
            <p className="text-sm font-semibold text-ink">{item.q}</p>
            <p className="whitespace-pre-wrap text-sm leading-6 text-ink">{item.a}</p>
          </div>
        ))}
        {busy && (
          <p role="status" className="flex items-center gap-2 text-sm text-ink-soft">
            <LoaderCircle size={14} className="animate-spin" aria-hidden="true" />
            Thinking…
          </p>
        )}
        {error && (
          <p role="alert" className="text-sm text-ink-soft">
            {error}
          </p>
        )}
      </div>
      <form
        className="flex items-center gap-1 border-t border-line p-2"
        onSubmit={(e) => {
          e.preventDefault();
          const q = question.trim();
          if (!q || busy) return;
          setBusy(true);
          setError("");
          askMeeting(plan.key, q)
            .then((a) => {
              setAnswers((list) => [...list, { q, a }]);
              setQuestion("");
            })
            .catch((err: unknown) => setError(message(err)))
            .finally(() => setBusy(false));
        }}
      >
        <input
          aria-label="Ask about this meeting"
          className="min-w-0 flex-1 bg-transparent px-2 py-1.5 text-sm text-ink outline-none"
          placeholder="Ask about this meeting…"
          maxLength={500}
          value={question}
          onChange={(e) => setQuestion(e.target.value)}
        />
        <QuietIcon icon={Send} label="Ask" type="submit" disabled={busy || !question.trim()} />
      </form>
    </div>
  );
}

export function AiNotes({ plan, view, reload }: { plan: MeetingPlan; view: MeetingView; reload: () => Promise<void> }) {
  const writing = view.writing?.includes(plan.key) ?? false;
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [progress, setProgress] = useState<number | null>(null);
  const hasContent = Boolean(plan.transcript.trim() || plan.mine?.trim());
  async function write() {
    setError("");
    setBusy(true);
    try {
      await writeNotes(plan.key);
    } catch (e) {
      setError(message(e));
    } finally {
      setBusy(false);
      await reload();
    }
  }
  async function install() {
    setError("");
    setBusy(true);
    const timer = setInterval(() => {
      void writerStatus()
        .then((s) => setProgress(s.bytes ? s.received / s.bytes : null))
        .catch(() => {});
    }, 700);
    try {
      await invoke("writing_install", { offline: false });
      clearInterval(timer);
      setProgress(null);
      await reload();
      if (hasContent) await writeNotes(plan.key);
    } catch (e) {
      setError(message(e));
    } finally {
      clearInterval(timer);
      setProgress(null);
      setBusy(false);
      await reload();
    }
  }
  if (writing || (busy && progress === null && view.writer))
    return (
      <section className="ai-card" aria-live="polite">
        <p className="flex items-center gap-2 text-sm font-medium text-ink">
          <LoaderCircle size={15} className="animate-spin" aria-hidden="true" />
          Writing notes…
        </p>
      </section>
    );
  if (plan.notes.trim())
    return (
      <section aria-labelledby="ai-notes" className="ai-card">
        <div className="mb-3 flex items-center justify-between gap-2">
          <h2 id="ai-notes" className="note-section-title flex items-center gap-1.5">
            <Sparkles size={14} aria-hidden="true" />
            AI notes
          </h2>
          <QuietIcon icon={RefreshCw} label="Rewrite notes, including your latest notes" disabled={busy} onClick={() => void write()} />
        </div>
        <NoteText text={plan.notes} />
        {error && (
          <p role="alert" className="mt-2 text-sm text-ink-soft">
            {error}
          </p>
        )}
      </section>
    );
  if (!isFinal(plan.phase)) return null;
  if (!view.writer)
    return (
      <section className="ai-card space-y-3">
        <div>
          <h2 className="note-section-title flex items-center gap-1.5">
            <Sparkles size={14} aria-hidden="true" />
            Get AI notes
          </h2>
          <p className="mt-1 text-sm leading-6 text-ink-soft">
            A summary, decisions and action items, written on this Mac. One download: {writerModel.name} · {formatSize(writerModel.bytes)}.
          </p>
        </div>
        <Button disabled={busy} onClick={() => void install()}>
          {busy ? <LoaderCircle size={15} className="animate-spin" /> : <Download size={15} />}
          {busy ? (progress === null ? "Downloading…" : `Downloading… ${Math.round(progress * 100)}%`) : "Download and write notes"}
        </Button>
        {error && (
          <p role="alert" className="text-sm text-ink-soft">
            {error}
          </p>
        )}
      </section>
    );
  if (!hasContent) return null;
  // A failure the note keeps is told once, not again as the answer to this click.
  const refused = error !== plan.notesError ? error : "";
  const ask = (
    <Button variant="secondary" disabled={busy} onClick={() => void write()}>
      <Sparkles size={15} />
      {plan.notesError ? "Try again" : "Write AI notes"}
    </Button>
  );
  // With nothing to say, the offer is the button alone, no wider than its words.
  if (!plan.notesError && !refused) return <div>{ask}</div>;
  return (
    <section className="ai-card space-y-3">
      {plan.notesError && <p className="text-sm leading-6 text-ink-soft">{plan.notesError}</p>}
      {ask}
      {refused && (
        <p role="alert" className="text-sm text-ink-soft">
          {refused}
        </p>
      )}
    </section>
  );
}

export function MeetingNote({
  plan,
  view,
  reload,
}: {
  plan: MeetingPlan;
  view: MeetingView;
  reload: () => Promise<void>;
}) {
  const live = useLiveNotes();
  const rec = live?.key === plan.key ? live : null;
  const lines = useLiveLines(plan.key);
  const final = isFinal(plan.phase);
  const [titleDraft, setTitleDraft] = useState<string | null>(null);
  const [tab, setTab] = useState<"transcript" | "ask">("transcript");
  const [confirmDelete, setConfirmDelete] = useState(false);
  const [notice, setNotice] = useState("");
  const [busy, setBusy] = useState(false);
  async function act(f: () => Promise<unknown>, done?: string) {
    setBusy(true);
    setNotice("");
    try {
      await f();
      if (done) setNotice(done);
    } catch (e) {
      setNotice(message(e));
    } finally {
      setBusy(false);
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
    ? rec.phase === "opening"
      ? "Starting…"
      : rec.phase === "processing"
        ? "Finishing transcript…"
        : rec.paused
          ? "Paused"
          : "Taking notes"
    : writing
      ? "Writing notes…"
      : final
        ? plan.durationMs
          ? duration(plan.durationMs)
          : phaseName(plan.phase)
        : phaseName(plan.phase);
  return (
    <article className="mx-auto max-w-6xl" aria-label={noteTitle(plan)}>
      {/* Pause and Stop stay in reach however far the notes scroll. */}
      <div className="note-bar">
        <a href="#/meetings" className="model-route">
          <ArrowLeft size={14} aria-hidden="true" />
          Meetings
        </a>
        <div className="flex items-center gap-1">
          {isNativeDesktop() && (
            <QuietIcon
              icon={PictureInPicture2}
              label="Open in a floating window"
              onClick={() => void act(() => openNotePanel(plan.key))}
            />
          )}
          {rec && rec.phase !== "processing" ? (
            <>
              <Button
                variant="secondary"
                disabled={busy || rec.phase === "opening"}
                onClick={() => void act(() => pauseNotes(!rec.paused))}
              >
                {rec.paused ? <Play size={15} /> : <Pause size={15} />}
                {rec.paused ? "Resume" : "Pause"}
              </Button>
              <Button className="recorder-primary" disabled={busy} onClick={() => void act(stopNotes)}>
                <Square size={13} fill="currentColor" />
                Stop
              </Button>
            </>
          ) : (
            <>
              {plan.event.url && !final && (
                <QuietIcon icon={ExternalLink} label="Join the call" onClick={() => void act(() => openMeetingLink(plan.event.url))} />
              )}
              {plan.mode === "participant" && !final && (
                <QuietIcon icon={RefreshCw} label="Refresh participant" disabled={busy} onClick={() => void act(() => meetingAction(plan.key, "refresh"))} />
              )}
              {!final && !rec && (
                <QuietIcon
                  icon={Square}
                  label={plan.phase === "scheduled" ? "Cancel scheduled meeting" : "Stop meeting notes"}
                  disabled={busy}
                  onClick={() => void act(() => meetingAction(plan.key, "stop"))}
                />
              )}
              {final && (
                <>
                  <QuietIcon
                    icon={Copy}
                    label="Copy notes"
                    onClick={() =>
                      void act(() => navigator.clipboard.writeText(noteText(plan)), "Copied to the clipboard.")
                    }
                  />
                  <QuietIcon
                    icon={Download}
                    label="Export notes and transcript"
                    onClick={() => void act(() => invoke("dictation_export", { text: noteText(plan, true) }))}
                  />
                  <QuietIcon icon={Trash2} label="Delete meeting notes" onClick={() => setConfirmDelete(true)} />
                </>
              )}
            </>
          )}
        </div>
      </div>
      {/* While notes run the transcript is the page: the wide column, or first in a single one. */}
      <div className="note-grid" data-live={Boolean(rec)}>
        <header className="note-head space-y-3">
          <div className="space-y-1.5">
            <input
              aria-label="Meeting title"
              className="note-title"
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
            <p className="flex flex-wrap items-center gap-x-2 gap-y-1 text-sm text-ink-soft">
              {rec && <span className="notes-dot" data-paused={rec.paused} data-warn={rec.micOnly} aria-hidden="true" />}
              <span role="status">{status}</span>
              {rec && <span className="font-mono tabular-nums text-ink">{clock(rec.elapsedMs)}</span>}
              <span aria-hidden="true">·</span>
              <span>{when(plan.startedMs || plan.event.startMs)}</span>
            </p>
          </div>
          {confirmDelete && (
            <div className="quiet-panel flex flex-wrap items-center gap-2 rounded-control border border-line bg-surface p-3">
              <p className="flex-1 text-sm text-ink">Delete these notes and the transcript? This can’t be undone.</p>
              <Button
                variant="danger"
                disabled={busy}
                onClick={() =>
                  void act(async () => {
                    await meetingAction(plan.key, "delete");
                    window.location.hash = "/meetings";
                  })
                }
              >
                Delete
              </Button>
              <QuietIcon icon={X} label="Keep notes" onClick={() => setConfirmDelete(false)} />
            </div>
          )}
          {warning && <Warning text={warning} live={Boolean(rec)} micOnly={Boolean(rec?.micOnly)} />}
          {notice && (
            <p role="status" className="text-sm text-ink-soft">
              {notice}
            </p>
          )}
        </header>
        <div className="note-main min-w-0 space-y-5">
          <AiNotes plan={plan} view={view} reload={reload} />
          <MyNotes plan={plan} live={Boolean(rec)} />
        </div>
        <aside className="note-side" aria-label="Transcript and questions">
          <div className="note-tabs" role="tablist" aria-label="Meeting record">
            <button type="button" role="tab" aria-selected={tab === "transcript"} onClick={() => setTab("transcript")}>
              Transcript
            </button>
            <button type="button" role="tab" aria-selected={tab === "ask"} onClick={() => setTab("ask")}>
              Ask
            </button>
          </div>
          <div className="min-h-0 flex-1" role="tabpanel">
            {tab === "transcript" ? (
              <Transcript plan={plan} live={Boolean(rec)} lines={lines} />
            ) : (
              <Ask plan={plan} writer={view.writer ?? false} />
            )}
          </div>
        </aside>
      </div>
    </article>
  );
}
