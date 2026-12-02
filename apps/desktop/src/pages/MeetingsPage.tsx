import { useCallback, useEffect, useRef, useState } from "react";
import {
  Calendar,
  CalendarPlus,
  CalendarDays,
  ExternalLink,
  FileUp,
  LoaderCircle,
  NotebookPen,
  Pause,
  Play,
  Search,
  Settings2,
  Square,
  X,
} from "lucide-react";
import { invoke } from "@tauri-apps/api/core";
import { Button, EmptyState, InlineNotice, PageHeader } from "../components/ui";
import { QuietIcon } from "../components/QuietIcon";
import { MeetingNote } from "../components/MeetingNote";
import { SystemAudioFix } from "../components/SystemAudioFix";
import { isNativeDesktop } from "../lib/native";
import { installModel, message, panelSound, useDictation } from "../lib/dictation";
import {
  calendarCalls,
  clock,
  duration,
  focusMeeting,
  isFinal,
  liveLabel,
  meetings,
  noteTitle,
  openMeetingLink,
  pauseNotes,
  phaseName,
  startNotes,
  stopNotes,
  upcomingMeetings,
  useLiveNotes,
  useSystemAudioAccess,
  type MeetingEvent,
  type MeetingMode,
  type MeetingPlan,
  type MeetingView,
} from "../lib/meetings";
const field =
  "w-full rounded-control border border-line bg-canvas-subtle p-2 text-sm text-ink";
const when = (time: number) =>
  new Date(time).toLocaleString(undefined, {
    month: "short",
    day: "numeric",
    hour: "numeric",
    minute: "2-digit",
  });
const time = (ms: number) =>
  new Date(ms).toLocaleTimeString(undefined, { hour: "numeric", minute: "2-digit" });
function AddMeeting({
  view,
  done,
}: {
  view: MeetingView;
  done: () => Promise<void>;
}) {
  const [items, setItems] = useState<MeetingEvent[]>([]),
    [pick, setPick] = useState(""),
    [owner, setOwner] = useState(""),
    [file, setFile] = useState(""),
    [loaded, setLoaded] = useState(false),
    [mode, setMode] = useState<MeetingMode>(view.sources.length ? "local" : "participant"),
    [consent, setConsent] = useState(false),
    [busy, setBusy] = useState(false),
    [error, setError] = useState("");
  const input = useRef<HTMLInputElement>(null);
  const mac = view.sources.some(([id]) => id === "com.apple.Safari");
  const localSource = view.sources.find(
    ([id]) => id === view.profile.source,
  )?.[1];
  const show = (events: MeetingEvent[]) => {
    setLoaded(true);
    const available = events.filter((e) => e.startMs > Date.now());
    setItems(available);
    setPick(available[0]?.uid ?? "");
    setConsent(false);
  };
  async function run(f: () => Promise<void>) {
    setError("");
    setBusy(true);
    try {
      await f();
    } catch (e) {
      setError(message(e));
    } finally {
      setBusy(false);
    }
  }
  return (
    <form
      className="quiet-panel space-y-4 rounded-control border border-line bg-surface p-4"
      onSubmit={(e) => {
        e.preventDefault();
        const event = items.find((i) => i.uid === pick);
        if (event && consent)
          void run(async () => {
            await invoke("meeting_schedule", { event, mode });
            await done();
          });
      }}
    >
      <p className="text-sm leading-6 text-ink-soft">
        Schedule notes ahead of time. Vyrra opens the call at its start and takes notes until it ends, or sends your self-hosted participant.
      </p>
      <div className="flex items-center gap-2">
        {mac && (
          <Button
            variant="secondary"
            disabled={busy}
            onClick={() =>
              void run(async () => {
                setFile("");
                show(await invoke<MeetingEvent[]>("meeting_calendar"));
              })
            }
          >
            <Calendar size={15} />
            Choose from Calendar
          </Button>
        )}
        <Button
          variant="quiet"
          disabled={busy}
          onClick={() => input.current?.click()}
        >
          <FileUp size={15} />
          Import .ics
        </Button>
        <input
          type="file"
          ref={input}
          className="hidden"
          accept=".ics,text/calendar"
          aria-label="Calendar file"
          onChange={(e) => {
            const chosen = e.target.files?.[0];
            if (chosen)
              void run(async () => {
                if (chosen.size > 2_000_000)
                  throw new Error("Choose a calendar file under 2 MB.");
                const text = await chosen.text();
                setFile(text);
                show(calendarCalls(text, owner));
              });
            e.target.value = "";
          }}
        />
      </div>
      {file && (
        <label className="block text-xs text-ink-soft">
          Your calendar email
          <input
            type="email"
            className={field}
            placeholder="For invitations with an RSVP"
            value={owner}
            onChange={(e) => {
              setOwner(e.target.value);
              try {
                show(calendarCalls(file, e.target.value));
              } catch (err) {
                setError(message(err));
              }
            }}
          />
        </label>
      )}
      {items.length > 0 ? (
        <>
          <label className="block text-xs text-ink-soft">
            Meeting
            <select
              className={field}
              value={pick}
              onChange={(e) => {
                setPick(e.target.value);
                setConsent(false);
              }}
            >
              {items.map((e) => (
                <option value={e.uid} key={e.uid}>
                  {e.title} · {when(e.startMs)}
                </option>
              ))}
            </select>
          </label>
          <label className="block text-xs text-ink-soft">
            Join with
            <select
              className={field}
              value={mode}
              onChange={(e) => {
                setMode(e.target.value as MeetingMode);
                setConsent(false);
              }}
            >
              {view.sources.length > 0 && <option value="local">This computer</option>}
              <option value="participant">
                {view.profile.name} · self-hosted participant
              </option>
            </select>
          </label>
          <label className="flex items-start gap-2 text-sm text-ink">
            <input
              type="checkbox"
              className="mt-1"
              checked={consent}
              onChange={(e) => setConsent(e.target.checked)}
            />
            {mode === "local"
              ? `Open this call at its start and take notes from my microphone and ${localSource ?? "meeting audio"}. I’ll let everyone know.`
              : `Send this call, participant name, and picture to my server. The participant will announce that it takes notes.`}
          </label>
          {mode === "participant" && !view.profile.server ? (
            <a className="text-sm underline" href="#/settings/meetings">
              Set up participant server
            </a>
          ) : (
            <Button type="submit" disabled={busy || !consent}>
              Schedule
            </Button>
          )}
        </>
      ) : (
        loaded && (
          <p role="status" className="text-sm text-ink-soft">
            No upcoming accepted calls found.
          </p>
        )
      )}
      {error && (
        <p role="alert" className="text-sm text-ink-soft">
          {error}
        </p>
      )}
    </form>
  );
}

function SpeechSetup() {
  const state = useDictation();
  const [error, setError] = useState("");
  const preparing = state.model === "checking" || state.model === "installing";
  return (
    <div className="space-y-3">
      <p className="text-sm leading-6 text-ink-soft">
        {preparing
          ? state.model === "installing"
            ? "Downloading the speech model. Notes can start as soon as it’s ready."
            : "Getting the speech model ready…"
          : "First, download the on-device speech model (Whisper Base · 148 MB). Audio never leaves this Mac."}
      </p>
      <Button
        disabled={preparing}
        onClick={() => {
          setError("");
          installModel(false).catch((e: unknown) => setError(message(e)));
        }}
      >
        {preparing ? <LoaderCircle size={15} className="animate-spin" /> : <NotebookPen size={15} />}
        {preparing ? "Preparing…" : "Download speech model"}
      </Button>
      {error && (
        <p role="alert" className="text-sm text-ink-soft">
          {error}
        </p>
      )}
    </div>
  );
}

function StartCard({ view, onStarted }: { view: MeetingView | undefined; onStarted: () => void }) {
  const live = useLiveNotes();
  const native = isNativeDesktop();
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const access = useSystemAudioAccess(live ? `${live.key} ${live.micOnly}` : "");
  if (live)
    return (
      <section className="start-card" aria-label="Notes in progress">
        <div className="flex min-w-0 flex-1 items-center gap-3">
          <span className="notes-dot" data-paused={live.paused} data-warn={live.micOnly} aria-hidden="true" />
          <div className="min-w-0">
            <p className="truncate text-base font-semibold text-ink">{live.title || "Meeting notes"}</p>
            <p className="text-sm text-ink-soft">
              {liveLabel(live)} · <span className="font-mono tabular-nums">{clock(live.elapsedMs)}</span>
            </p>
          </div>
        </div>
        <div className="flex items-center gap-1">
          <QuietIcon
            icon={live.paused ? Play : Pause}
            label={live.paused ? "Resume notes" : "Pause notes"}
            onClick={() => void pauseNotes(!live.paused).catch((e: unknown) => setError(message(e)))}
          />
          <QuietIcon icon={Square} label="Stop notes" onClick={() => void stopNotes().catch((e: unknown) => setError(message(e)))} />
          <a className="vyrra-button recorder-primary" href={`#/meetings/${live.key}`}>
            Open notes
          </a>
        </div>
      </section>
    );
  return (
    <section className="start-card" aria-label="Start notes">
      <div className="min-w-0 flex-1 space-y-1">
        <h2 className="text-base font-semibold text-ink">Take notes on any call</h2>
        <p className="text-sm leading-6 text-ink-soft">
          Vyrra transcribes your microphone and your Mac’s audio — Zoom, Meet, Teams, or anything else — then writes the notes when you’re done. Everything stays on this Mac.
        </p>
      </div>
      <div className="shrink-0">
        {native && view && !view.ready ? (
          <SpeechSetup />
        ) : (
          <Button
            className="start-button"
            disabled={!native || !view || busy}
            onClick={() => {
              setBusy(true);
              setError("");
              startNotes()
                .then((key) => {
                  onStarted();
                  window.location.hash = `/meetings/${key}`;
                })
                .catch((e: unknown) => setError(message(e)))
                .finally(() => setBusy(false));
            }}
          >
            {busy ? <LoaderCircle size={16} className="animate-spin" /> : <NotebookPen size={16} />}
            Start notes
          </Button>
        )}
      </div>
      {/* Said before the first note rather than after it, when a call has already gone unheard. */}
      {native && view?.ready && access === "not_granted" && (
        <div className="basis-full">
          <InlineNotice tone="warning" title="Vyrra can’t hear your Mac’s audio yet">
            <p>
              Notes would only include your microphone, not the other people on the call. Vyrra only uses the audio, never the screen.
            </p>
            <SystemAudioFix />
          </InlineNotice>
        </div>
      )}
      {native && view?.ready && access === "restart" && (
        <div className="basis-full">
          <InlineNotice tone="warning" title="Reopen Vyrra to hear your Mac’s audio">
            <p>
              System audio is switched on, but Vyrra has to restart to use it. Quit Vyrra and open it again before your next notes.
            </p>
          </InlineNotice>
        </div>
      )}
      {error && (
        <p role="alert" className="basis-full text-sm text-ink-soft">
          {error}
        </p>
      )}
    </section>
  );
}

function ComingUp({ view }: { view: MeetingView }) {
  const [calendar, setCalendar] = useState<{ events: MeetingEvent[]; at: number } | null>(null);
  const [blocked, setBlocked] = useState("");
  const [busy, setBusy] = useState("");
  const [error, setError] = useState("");
  const live = useLiveNotes();
  const load = useCallback(async (prompt: boolean) => {
    try {
      const events = await upcomingMeetings(prompt);
      setCalendar({ events, at: Date.now() });
      setBlocked("");
    } catch (e) {
      setBlocked(message(e));
    }
  }, []);
  useEffect(() => {
    let mounted = true;
    const read = () =>
      upcomingMeetings(false)
        .then((items) => {
          if (mounted) {
            setCalendar({ events: items, at: Date.now() });
            setBlocked("");
          }
        })
        .catch((e: unknown) => {
          if (mounted) setBlocked(message(e));
        });
    void read();
    const timer = setInterval(() => void read(), 60_000);
    return () => {
      mounted = false;
      clearInterval(timer);
    };
  }, []);
  const now = calendar?.at ?? 0;
  const soon = (calendar?.events ?? []).filter((e) => e.endMs > now).slice(0, 5);
  const started = new Set(view.plans.map((p) => p.event.uid));
  return (
    <section aria-labelledby="coming-up" className="space-y-2">
      <h2 id="coming-up" className="note-section-title">
        Coming up
      </h2>
      {blocked ? (
        <div className="flex flex-wrap items-center gap-3 rounded-control border border-dashed border-line p-3">
          <CalendarDays size={16} className="text-ink-faint" aria-hidden="true" />
          <p className="flex-1 text-sm text-ink-soft">
            {/Allow Calendar/.test(blocked) ? "See today’s meetings here and start notes in one click." : blocked}
          </p>
          {/Allow Calendar/.test(blocked) && (
            <>
              <Button variant="secondary" onClick={() => void load(true)}>
                Connect Calendar
              </Button>
              <button
                type="button"
                className="text-xs text-ink-soft underline underline-offset-4"
                onClick={() => void invoke("meeting_open_settings", { pane: "calendar" }).catch(() => {})}
              >
                Privacy settings
              </button>
            </>
          )}
        </div>
      ) : calendar === null ? (
        <p role="status" className="text-sm text-ink-soft">
          Checking your calendar…
        </p>
      ) : soon.length === 0 ? (
        <p className="text-sm text-ink-soft">Nothing else on your calendar in the next two days.</p>
      ) : (
        <ul className="vyrra-transcript-list">
          {soon.map((e) => {
            const happening = e.startMs <= now;
            return (
              <li key={e.uid} className="upcoming-row">
                <span className="upcoming-time" data-now={happening}>
                  {happening ? "Now" : new Date(e.startMs).toDateString() === new Date(now).toDateString() ? time(e.startMs) : when(e.startMs)}
                </span>
                <span className="min-w-0 flex-1 truncate text-sm font-medium text-ink">{e.title}</span>
                {e.url && (
                  <QuietIcon icon={ExternalLink} label={`Join ${e.title}`} onClick={() => void openMeetingLink(e.url).catch((err: unknown) => setError(message(err)))} />
                )}
                <Button
                  variant={happening ? "primary" : "secondary"}
                  disabled={Boolean(live) || busy === e.uid || !view.ready}
                  onClick={() => {
                    setBusy(e.uid);
                    setError("");
                    startNotes(undefined, e)
                      .then((key) => {
                        window.location.hash = `/meetings/${key}`;
                      })
                      .catch((err: unknown) => setError(message(err)))
                      .finally(() => setBusy(""));
                  }}
                >
                  {started.has(e.uid) ? "Start again" : "Start notes"}
                </Button>
              </li>
            );
          })}
        </ul>
      )}
      {error && (
        <p role="alert" className="text-sm text-ink-soft">
          {error}
        </p>
      )}
    </section>
  );
}

function statusOf(plan: MeetingPlan, view: MeetingView) {
  if (view.active === plan.key) return plan.phase === "paused" ? "Paused" : plan.phase === "processing" ? "Finishing" : "Taking notes";
  if (view.writing?.includes(plan.key)) return "Writing notes…";
  if (isFinal(plan.phase)) return plan.durationMs ? duration(plan.durationMs) : phaseName(plan.phase);
  return phaseName(plan.phase);
}
function snippet(plan: MeetingPlan) {
  const summary = /##\s*Summary\s*\n+([^\n#]+)/i.exec(plan.notes)?.[1];
  const text = summary ?? (plan.mine?.trim() || plan.transcript.replace(/^\[[\d:]+\]\s*/gm, "").replace(/^[^:\n]{1,40}:\s*/gm, ""));
  return text.replace(/\s+/g, " ").trim().slice(0, 160);
}

function NotesList({ view }: { view: MeetingView }) {
  const [query, setQuery] = useState("");
  const q = query.trim().toLowerCase();
  const plans = q
    ? view.plans.filter((p) =>
        [noteTitle(p), p.mine ?? "", p.notes, p.transcript].some((t) => t.toLowerCase().includes(q)),
      )
    : view.plans;
  if (!view.plans.length)
    return (
      <EmptyState
        icon={<NotebookPen size={22} />}
        title="No notes yet"
        description="When a meeting starts, press Start notes. Your notes, transcript and summary will appear here."
      />
    );
  return (
    <section aria-labelledby="all-notes" className="space-y-2">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <h2 id="all-notes" className="note-section-title">
          All notes
        </h2>
        <label className="model-search">
          <Search size={14} aria-hidden="true" />
          <input
            type="search"
            aria-label="Search notes"
            placeholder="Search notes"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
          />
        </label>
      </div>
      {plans.length ? (
        <ul className="vyrra-transcript-list">
          {plans.map((p) => {
            const live = view.active === p.key;
            return (
              <li key={p.key}>
                <a className="note-row" href={`#/meetings/${p.key}`}>
                  <span className="flex min-w-0 items-center gap-2">
                    {live && <span className="notes-dot" aria-hidden="true" />}
                    <span className="truncate text-sm font-medium text-ink">{noteTitle(p)}</span>
                  </span>
                  <span className="text-xs text-ink-soft">
                    {when(p.startedMs || p.event.startMs)} · {statusOf(p, view)}
                  </span>
                  {snippet(p) && <span className="note-snippet">{snippet(p)}</span>}
                </a>
              </li>
            );
          })}
        </ul>
      ) : (
        <p role="status" className="text-sm text-ink-soft">
          No notes match “{query}”.
        </p>
      )}
    </section>
  );
}

const noteKey = () => /^#\/meetings\/([0-9a-f]{64})$/.exec(window.location.hash)?.[1] ?? null;
function useMeetingKey() {
  const [key, setKey] = useState(noteKey);
  useEffect(() => {
    const change = () => setKey(noteKey());
    window.addEventListener("hashchange", change);
    return () => window.removeEventListener("hashchange", change);
  }, []);
  return key;
}

export function MeetingsPage() {
  const [view, setView] = useState<MeetingView>(),
    [adding, setAdding] = useState(false),
    [error, setError] = useState("");
  const native = isNativeDesktop();
  const key = useMeetingKey();
  const live = useLiveNotes();
  const busy = Boolean(live) || Boolean(view?.writing?.length);
  const reload = useCallback(async () => {
    setView(await meetings());
    setError("");
  }, []);
  useEffect(() => {
    if (!native) return;
    let mounted = true;
    const read = () =>
      meetings()
        .then((data) => {
          if (mounted) {
            setView(data);
            setError("");
          }
        })
        .catch((e) => {
          if (mounted) setError(message(e));
        });
    void read();
    const timer = setInterval(() => {
      if (document.visibilityState === "visible") void read();
    }, busy ? 1000 : 3500);
    return () => {
      mounted = false;
      clearInterval(timer);
    };
  }, [native, busy, key]);
  if (key) {
    const plan = view?.plans.find((p) => p.key === key);
    if (view && plan) return <MeetingNote key={plan.key} plan={plan} view={view} reload={reload} />;
    return (
      <div className="space-y-4">
        <a href="#/meetings" className="model-route">
          Meetings
        </a>
        <p role="status" className="text-sm text-ink-soft">
          {error || (view ? "These notes were deleted." : "Opening notes…")}
        </p>
      </div>
    );
  }
  return (
    <div className="mx-auto max-w-4xl space-y-7">
      <PageHeader
        title="Meetings"
        actions={
          <div className="flex items-center gap-1">
            <QuietIcon
              label="Meeting settings"
              icon={Settings2}
              onClick={() => {
                window.location.hash = "/settings/meetings";
              }}
            />
            <QuietIcon
              label={adding ? "Close scheduling" : "Schedule notes ahead"}
              icon={adding ? X : CalendarPlus}
              aria-expanded={adding}
              disabled={!view}
              onClick={() => {
                panelSound(adding);
                setAdding(!adding);
              }}
            />
          </div>
        }
      />
      {error && <p role="alert">{error}</p>}
      {adding && view && (
        <AddMeeting
          view={view}
          done={async () => {
            await reload();
            setAdding(false);
          }}
        />
      )}
      <StartCard view={view} onStarted={() => void reload()} />
      {native && view && <ComingUp view={view} />}
      {view ? (
        <NotesList view={view} />
      ) : native && !error ? (
        <p role="status">Loading meetings…</p>
      ) : (
        <EmptyState
          icon={<NotebookPen size={22} />}
          title="No notes yet"
          description="Open Vyrra Desktop on your Mac to take meeting notes."
        />
      )}
    </div>
  );
}

/** The always-on-top pill shown while notes are being taken. */
export function MeetingIndicator() {
  const live = useLiveNotes();
  const level = live ? Math.max(live.me, live.them) : 0;
  const label = live ? liveLabel(live) : "Notes saved";
  const micOnly = Boolean(live?.micOnly);
  return (
    <main className="meeting-pill">
      <button
        type="button"
        className="meeting-pill-open"
        aria-label={micOnly ? "Open meeting notes. Only your microphone is being recorded." : "Open meeting notes"}
        title={micOnly ? "Vyrra can only hear your microphone. Open the note to see why." : undefined}
        onClick={() => void focusMeeting(live?.key ?? null).catch(() => {})}
      >
        <span className="notes-dot" data-paused={!live || live.paused} data-warn={micOnly} aria-hidden="true" />
        <span role="status" className="min-w-0 truncate text-sm font-semibold">
          {label}
        </span>
        {live && <span className="font-mono text-xs tabular-nums text-ink-soft">{clock(live.elapsedMs)}</span>}
      </button>
      <span aria-hidden="true" className="mini-wave">
        {[0.45, 0.85, 0.58, 1, 0.52].map((weight, i) => (
          <i key={i} style={{ height: `${3 + 18 * weight * Math.sqrt(live?.paused ? 0 : level)}px` }} />
        ))}
      </span>
      {live && live.phase !== "processing" && (
        <>
          <button
            type="button"
            className="meeting-pill-icon"
            aria-label={live.paused ? "Resume notes" : "Pause notes"}
            onClick={() => void pauseNotes(!live.paused).catch(() => {})}
          >
            {live.paused ? <Play size={15} /> : <Pause size={15} />}
          </button>
          <button
            type="button"
            className="meeting-pill-icon meeting-pill-stop"
            aria-label="Stop notes"
            onClick={() => void stopNotes().catch(() => {})}
          >
            <Square size={12} fill="currentColor" />
          </button>
        </>
      )}
    </main>
  );
}
