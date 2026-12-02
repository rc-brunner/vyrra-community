import { useEffect, useRef, useState } from "react";
import {
  ArrowLeft,
  ClipboardCopy,
  Download,
  ExternalLink,
  LoaderCircle,
  Pause,
  Play,
  RefreshCw,
  Send,
  Sparkles,
  Square,
  Trash2,
  X,
} from "lucide-react";
import { invoke } from "@tauri-apps/api/core";
import { Button, InlineNotice } from "./ui";
import { QuietIcon } from "./QuietIcon";
import { NoteText } from "./NoteText";
import { SystemAudioFix } from "./SystemAudioFix";
import { message } from "../lib/dictation";
import { formatSize, writer as writerModel, writerStatus } from "../lib/models";
import {
  askMeeting,
  clock,
  duration,
  isFinal,
  meetingAction,
  noteText,
  noteTitle,
  openMeetingLink,
  openPrivacySettings,
  pauseNotes,
  phaseName,
  stopNotes,
  systemAudioAdvice,
  transcriptTurns,
  updateNote,
  useLiveNotes,
  useSystemAudioAccess,
  warningPane,
  writeNotes,
  type MeetingPlan,
  type MeetingView,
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
 * A capture warning, with the way out when the call’s audio is missing. `micOnly` is set while
 * these notes record the microphone alone, because a later warning can replace the one that says so.
 */
export function Warning({ text, live, micOnly }: { text: string; live: boolean; micOnly: boolean }) {
  const pane = warningPane(text);
  const access = useSystemAudioAccess(`${live} ${micOnly}`);
  const advice = systemAudioAdvice(access, micOnly || pane === "screen", live);
  return (
    <InlineNotice tone="warning" title="Heads up">
      <p>{text}</p>
      {advice === "repair" && <SystemAudioFix live={live} />}
      {advice === "restart" && (
        <p className="mt-2 text-ink">
          System audio is switched on now, but Vyrra has to restart to use it. Quit and reopen Vyrra, then start new
          notes to include everyone.
        </p>
      )}
      {advice === "fixed" && (
        <p className="mt-2 text-ink">
          Since then, system audio has been switched on, so new notes will include everyone.
        </p>
      )}
      {pane === "microphone" && (
        <button
          type="button"
          className="mt-2 text-sm font-semibold text-ink underline underline-offset-4"
          onClick={() => void openPrivacySettings(pane).catch(() => {})}
        >
          Open System Settings
        </button>
      )}
    </InlineNotice>
  );
}

/** Saves what the user types shortly after they pause, and once more when the view closes. */
function MyNotes({ plan, live }: { plan: MeetingPlan; live: boolean }) {
  const [text, setText] = useState(plan.mine ?? "");
  const [status, setStatus] = useState("");
  const saved = useRef(plan.mine ?? "");
  const latest = useRef(text);
  useEffect(() => {
    latest.current = text;
    if (text === saved.current) return;
    const timer = setTimeout(() => {
      updateNote(plan.key, { mine: text })
        .then(() => {
          saved.current = text;
          setStatus("Saved");
        })
        .catch((e: unknown) => setStatus(message(e)));
    }, 600);
    return () => clearTimeout(timer);
  }, [text, plan.key]);
  useEffect(
    () => () => {
      if (latest.current !== saved.current) void updateNote(plan.key, { mine: latest.current }).catch(() => {});
    },
    [plan.key],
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
        placeholder={
          live
            ? "Type anything you want to remember. Vyrra is listening and will turn the whole meeting into notes when you’re done."
            : "Add your own notes…"
        }
        value={text}
        onChange={(e) => {
          setText(e.target.value);
          setStatus("");
        }}
      />
    </section>
  );
}

function Transcript({ plan, live }: { plan: MeetingPlan; live: boolean }) {
  const turns = transcriptTurns(plan.transcript);
  const scroller = useRef<HTMLDivElement>(null);
  // Follow new words only while the reader is at the bottom, so scrolling back to read isn't interrupted.
  const following = useRef(true);
  useEffect(() => {
    const el = scroller.current;
    if (live && el && following.current) el.scrollTop = el.scrollHeight;
  }, [plan.transcript, live]);
  if (!turns.length)
    return (
      <p className="p-4 text-sm leading-6 text-ink-soft">
        {live
          ? "Listening… Words appear here a few seconds after they’re spoken."
          : plan.phase === "processing"
            ? "Finishing the transcript…"
            : "No speech was captured."}
      </p>
    );
  return (
    <div
      ref={scroller}
      className="transcript-scroll"
      aria-live={live ? "polite" : "off"}
      onScroll={(e) => {
        const el = e.currentTarget;
        following.current = el.scrollHeight - el.scrollTop - el.clientHeight < 48;
      }}
    >
      {turns.map((turn, i) => (
        <div key={i} className="transcript-turn" data-mine={turn.mine}>
          <p className="transcript-who">{turn.who || "Speaker"}</p>
          {turn.lines.map((line, j) => (
            <p key={j} className="transcript-line">
              <span className="transcript-time">{line.time ?? ""}</span>
              <span>{line.text}</span>
            </p>
          ))}
        </div>
      ))}
    </div>
  );
}

function Ask({ plan, writer }: { plan: MeetingPlan; writer: boolean }) {
  const [question, setQuestion] = useState("");
  const [answers, setAnswers] = useState<{ q: string; a: string }[]>([]);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  if (!writer)
    return (
      <p className="p-4 text-sm leading-6 text-ink-soft">
        Download the on-device writing model to ask questions about this meeting.
      </p>
    );
  return (
    <div className="flex h-full flex-col">
      <div className="min-h-0 flex-1 space-y-4 overflow-y-auto p-4">
        {!answers.length && !busy && (
          <p className="text-sm leading-6 text-ink-soft">
            Ask anything about this meeting — “What did we decide about pricing?” or “What do I need to do next?” Answers stay on this Mac.
          </p>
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
            Thinking on this Mac…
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

function AiNotes({ plan, view, reload }: { plan: MeetingPlan; view: MeetingView; reload: () => Promise<void> }) {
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
          Writing your notes on this Mac…
        </p>
        <p className="mt-1 text-sm text-ink-soft">This can take a minute for longer meetings. You can keep working.</p>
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
            Vyrra can write a summary, decisions and action items from this meeting, privately on this Mac. One-time download: {writerModel.name} · {formatSize(writerModel.bytes)}.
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
  return (
    <section className="ai-card space-y-3">
      <p className="text-sm leading-6 text-ink-soft">
        {plan.notesError ?? "AI notes haven’t been written for this meeting yet."}
      </p>
      <Button variant="secondary" disabled={busy} onClick={() => void write()}>
        <Sparkles size={15} />
        {plan.notesError ? "Try again" : "Write AI notes"}
      </Button>
      {error && (
        <p role="alert" className="text-sm text-ink-soft">
          {error}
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
          : rec.micOnly
            ? "Taking notes (mic only)"
            : "Taking notes"
    : writing
      ? "Writing notes…"
      : final
        ? plan.durationMs
          ? duration(plan.durationMs)
          : phaseName(plan.phase)
        : phaseName(plan.phase);
  return (
    <article className="mx-auto max-w-6xl space-y-5" aria-label={noteTitle(plan)}>
      <div className="flex flex-wrap items-center justify-between gap-2">
        <a href="#/meetings" className="model-route">
          <ArrowLeft size={14} aria-hidden="true" />
          Meetings
        </a>
        <div className="flex items-center gap-1">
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
                Done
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
                    icon={ClipboardCopy}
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
      {/* The title and any warning sit in the notes column, so the transcript starts at the top and fits the window. */}
      <div className="note-grid">
        <div className="note-main min-w-0 space-y-5">
          <header className="space-y-1.5">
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
          </header>
          {confirmDelete && (
            <div className="quiet-panel flex flex-wrap items-center gap-2 rounded-control border border-line bg-surface p-3">
              <p className="flex-1 text-sm text-ink">Delete these notes and transcript from this Mac? This can’t be undone.</p>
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
              <Transcript plan={plan} live={Boolean(rec)} />
            ) : (
              <Ask plan={plan} writer={view.writer ?? false} />
            )}
          </div>
        </aside>
      </div>
    </article>
  );
}
