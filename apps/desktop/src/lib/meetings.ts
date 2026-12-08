import { useEffect, useState, useSyncExternalStore } from "react";
import { invoke } from "@tauri-apps/api/core";
import ICAL from "ical.js";
import { isNativeDesktop } from "./native";
export interface MeetingEvent {
  uid: string;
  title: string;
  url: string;
  startMs: number;
  endMs: number;
}
export type MeetingMode = "local" | "participant";
export interface MeetingPlan {
  key: string;
  event: MeetingEvent;
  mode: MeetingMode;
  phase: string;
  source: string;
  server: string;
  remote: string | null;
  transcript: string;
  notes: string;
  error: string | null;
  adhoc?: boolean;
  title?: string;
  mine?: string;
  startedMs?: number;
  durationMs?: number;
  notesError?: string | null;
}
export interface ParticipantProfile {
  name: string;
  server: string;
  source: string;
  image: string | null;
  /** AI notes are written when a note ends, without being asked for. */
  autoNotes?: boolean;
}
export interface MeetingView {
  profile: ParticipantProfile;
  avatar: string;
  sources: [string, string][];
  plans: MeetingPlan[];
  active?: string | null;
  writing?: string[];
  ready?: boolean;
  writer?: boolean;
}
/** A transcript line the live view shows before the saved transcript has it. */
export interface LiveLine {
  who: string;
  /** Time into the recording, written as in the saved transcript. */
  time: string;
  text: string;
  /** Still being said. The saved line for the same moment replaces it. */
  soft: boolean;
  /** How many saved lines of this speaker and time come before this one. Almost always 0. */
  nth: number;
}
/** The capture in progress, shared by the sidebar, the note view and the floating pill. */
export interface LiveNotes {
  key: string;
  title: string;
  phase: string;
  elapsedMs: number;
  paused: boolean;
  me: number;
  them: number;
  backlog: number;
  warning: string | null;
  /** Only the microphone is being recorded: the call's audio could not be captured. */
  micOnly: boolean;
  /** The newest lines: the last few saved ones, then what each speaker is saying now. */
  lines: LiveLine[];
}
export const meetings = () => invoke<MeetingView>("meeting_list");
export const startNotes = (title?: string, event?: MeetingEvent) =>
  invoke<string>("meeting_start", { title: title ?? null, event: event ?? null }).finally(refreshLive);
export const pauseNotes = (paused: boolean) =>
  invoke<void>("meeting_pause", { paused }).finally(refreshLive);
export const stopNotes = () => invoke<void>("meeting_stop_active").finally(refreshLive);
export const updateNote = (key: string, changes: { title?: string; mine?: string }) =>
  invoke<void>("meeting_update", { key, title: changes.title ?? null, mine: changes.mine ?? null });
export const writeNotes = (key: string) => invoke<void>("meeting_summarize", { key });
/** Chooses whether a note that ends gets AI notes without being asked. */
export const setAutoNotes = (on: boolean) => invoke<void>("meeting_auto_notes", { on });
export const askMeeting = (key: string, question: string) =>
  invoke<string>("meeting_ask", { key, question });
export const upcomingMeetings = (prompt: boolean) =>
  invoke<MeetingEvent[]>("meeting_upcoming", { prompt });
export const focusMeeting = (key: string | null) => invoke<void>("meeting_focus", { key });
/** One note and what its page needs, without the other notes. The floating notes read it every second. */
export const meetingNote = (key: string) => invoke<MeetingView>("meeting_note", { key });
/** Opens one note in its own window, which floats above the call and can be moved anywhere. */
export const openNotePanel = (key: string) => invoke<void>("meeting_panel", { key });
/** Keeps the floating notes above other windows and on every desktop, or lets them go behind. */
export const pinNotePanel = (on: boolean) => invoke<void>("meeting_panel_pin", { on });
/**
 * Starts notes and opens them in the floating notes window. If that window can't open, the main
 * window shows the note instead.
 */
export async function beginNotes(title?: string, event?: MeetingEvent) {
  const key = await startNotes(title, event);
  try {
    await openNotePanel(key);
  } catch {
    window.location.hash = `/meetings/${key}`;
  }
  return key;
}
export const openMeetingLink = (url: string) => invoke<void>("meeting_open_link", { url });
/** Has macOS ask again for system audio, then opens the setting. Clears a stale entry first. */
export const repairSystemAudio = () => invoke<void>("meeting_repair_audio");
export type PrivacyPane = "screen" | "microphone";
export const openPrivacySettings = (pane: PrivacyPane) =>
  invoke<void>("meeting_open_settings", { pane });
/** The macOS privacy setting a capture warning is about, named in the warning itself. */
export function warningPane(text: string): PrivacyPane | null {
  if (text.includes("Screen & System Audio Recording")) return "screen";
  if (text.includes("Microphone")) return "microphone";
  return null;
}
/**
 * Whether macOS lets Vyrra record the Mac’s audio. "restart" means macOS reports access that this
 * copy can’t use yet: it was without it earlier, or macOS has just refused a capture, and a running
 * app gets the access when it is reopened. "not_granted" also covers captures that macOS went on
 * refusing after Vyrra was reopened.
 */
export type AudioAccess = "unsupported" | "not_granted" | "restart" | "granted";
export const systemAudioAccess = (): Promise<AudioAccess> =>
  isNativeDesktop() ? invoke<AudioAccess>("meeting_audio_access") : Promise.resolve("unsupported");
/**
 * What a note says about system audio. `about` is whether the note is missing the call’s audio.
 * The repair clears Vyrra’s entry in System Settings, so it is offered only while Vyrra has no
 * access. A finished note is told the problem is gone. A running one can’t pick the audio up.
 */
export function systemAudioAdvice(access: AudioAccess | null, about: boolean, live: boolean) {
  if (!about) return null;
  if (access === "not_granted") return "repair";
  if (access === "restart") return "restart";
  return access === "granted" && !live ? "fixed" : null;
}
/**
 * macOS’s answer about system audio, or null until it has given one. Checked again whenever the
 * window comes back to the front, which is when the user returns from System Settings, and
 * whenever `after` changes, because a capture that starts or is refused changes the answer.
 */
export function useSystemAudioAccess(after: string) {
  const [access, setAccess] = useState<AudioAccess | null>(null);
  useEffect(() => {
    let mounted = true;
    const check = () =>
      void systemAudioAccess()
        .then((answer) => {
          if (mounted) setAccess(answer);
        })
        .catch(() => {});
    check();
    window.addEventListener("focus", check);
    return () => {
      mounted = false;
      window.removeEventListener("focus", check);
    };
  }, [after]);
  return access;
}
export const meetingAction = (key: string, action: "stop" | "delete" | "refresh") =>
  invoke<void>("meeting_action", { key, action });

let live: LiveNotes | null = null;
let liveTimer: ReturnType<typeof setTimeout> | undefined;
let liveGeneration = 0;
const liveListeners = new Set<() => void>();
/**
 * The last live lines of notes that have just stopped. They stay for a moment, so the final words
 * don't blink out between the capture ending and the finished transcript arriving.
 */
let lingering: { key: string; lines: LiveLine[] } | null = null;
let lingerTimer: ReturnType<typeof setTimeout> | undefined;
function notifyLive() {
  for (const notify of liveListeners) notify();
}
async function refreshLive() {
  if (!isNativeDesktop()) return;
  try {
    const next = await invoke<LiveNotes | null>("meeting_active");
    if (JSON.stringify(next) === JSON.stringify(live)) return;
    // The clock moves on every read. The lines stay the same array until a word of them changes.
    if (next && live && JSON.stringify(next.lines) === JSON.stringify(live.lines)) next.lines = live.lines;
    if (live && live.key !== next?.key && live.lines.length) {
      lingering = { key: live.key, lines: live.lines };
      clearTimeout(lingerTimer);
      lingerTimer = setTimeout(() => {
        lingering = null;
        notifyLive();
      }, 1500);
    }
    live = next;
  } catch {
    live = null;
  }
  notifyLive();
}
async function pollLive(gate: number) {
  await refreshLive();
  // Often enough that a provisional line reaches the page about as soon as it is decoded.
  if (liveListeners.size && gate === liveGeneration)
    liveTimer = setTimeout(() => void pollLive(gate), live ? 300 : 1500);
}
function subscribeLive(notify: () => void) {
  if (!isNativeDesktop()) return () => {};
  liveListeners.add(notify);
  if (liveListeners.size === 1) void pollLive(++liveGeneration);
  return () => {
    liveListeners.delete(notify);
    if (!liveListeners.size) {
      liveGeneration++;
      clearTimeout(liveTimer);
    }
  };
}
/** Notes being taken right now, or null. */
export function useLiveNotes() {
  return useSyncExternalStore(subscribeLive, () => live);
}
const noLines: LiveLine[] = [];
/** The live lines of one note: those of its capture in progress, or the last ones of a capture that has just stopped. */
export function useLiveLines(key: string) {
  return useSyncExternalStore(subscribeLive, () =>
    live?.key === key ? live.lines : lingering?.key === key ? lingering.lines : noLines,
  );
}

export function noteTitle(plan: Pick<MeetingPlan, "title" | "event" | "adhoc">) {
  return plan.title?.trim() || plan.event.title.trim() || (plan.adhoc ? "Meeting notes" : "Meeting");
}
export function clock(ms: number) {
  const s = Math.max(0, Math.floor(ms / 1000));
  const two = (n: number) => String(n).padStart(2, "0");
  return s >= 3600
    ? `${Math.floor(s / 3600)}:${two(Math.floor(s / 60) % 60)}:${two(s % 60)}`
    : `${two(Math.floor(s / 60))}:${two(s % 60)}`;
}
export function duration(ms: number) {
  const minutes = Math.round(ms / 60000);
  if (minutes < 1) return "under a minute";
  return minutes < 60 ? `${minutes} min` : `${Math.floor(minutes / 60)} h ${minutes % 60} min`;
}

/** The short status of notes in progress, shared by the pill, the sidebar and the start card. */
export function liveLabel(live: LiveNotes) {
  if (live.phase === "opening") return "Starting…";
  if (live.phase === "processing") return "Finishing…";
  if (live.paused) return "Paused";
  return live.micOnly ? "Mic only" : "Taking notes";
}

export interface TranscriptLine {
  time: string | null;
  text: string;
  /** Still being said, so its words may change. */
  soft?: boolean;
}
/** Consecutive lines from one speaker. */
export interface TranscriptTurn {
  who: string;
  mine: boolean;
  lines: TranscriptLine[];
}
const speakers: Record<string, string> = { Microphone: "Me", "Meeting audio": "Them" };
/** Parses saved `[mm:ss] Me: text` lines into speaker turns. Each saved line stays its own paragraph. */
export function transcriptTurns(text: string): TranscriptTurn[] {
  const out: TranscriptTurn[] = [];
  for (const raw of text.split("\n")) {
    const line = raw.trim();
    if (!line) continue;
    const match = /^(?:\[(\d{1,2}(?::\d{2}){1,2})\]\s+)?([^:]{1,40}):\s+(.*)$/.exec(line);
    const time = match?.[1] ?? null;
    const label = match?.[2] ?? "";
    const who = speakers[label] ?? label;
    const body = match?.[3] ?? line;
    const last = out.at(-1);
    if (last && last.who === who) last.lines.push({ time, text: body });
    else out.push({ who, mine: who === "Me", lines: [{ time, text: body }] });
  }
  return out;
}

/**
 * The live lines the saved transcript doesn't hold yet, as the turns that follow it. A live line
 * gives way to the saved line of the same speaker and time, so nothing shows twice and nothing
 * goes missing while the saved transcript is a reload behind.
 */
export function unsavedTurns(saved: TranscriptTurn[], lines: LiveLine[]): TranscriptTurn[] {
  // Live lines are never older than the newest saved ones, so those are all that need counting.
  const have = new Map<string, number>();
  for (const turn of saved.slice(-24))
    for (const line of turn.lines) {
      const at = `${turn.who} ${line.time}`;
      have.set(at, (have.get(at) ?? 0) + 1);
    }
  const out: TranscriptTurn[] = [];
  for (const { who, time, text, soft, nth } of lines) {
    // The transcript holds this line once it has more lines of this speaker and time than come
    // before it. Two such lines are rare: a pause can cut one short and start the next at once.
    if ((have.get(`${who} ${time}`) ?? 0) > nth) continue;
    const last = out.at(-1);
    if (last && last.who === who) last.lines.push({ time, text, soft });
    else out.push({ who, mine: who === "Me", lines: [{ time, text, soft }] });
  }
  return out;
}
/** What a capture warning says after the part about the macOS setting, such as why notes stopped. */
export function afterRefusal(text: string) {
  const setting = "Screen & System Audio Recording";
  const at = text.indexOf(setting);
  if (at < 0) return text;
  const end = text.indexOf(".", at + setting.length);
  return end < 0 ? "" : text.slice(end + 1).trim();
}

export type NoteBlock =
  | { kind: "heading"; text: string }
  | { kind: "item"; text: string; checked: boolean | null; depth: number }
  | { kind: "text"; text: string };
/** A small Markdown subset for generated notes: headings, bullets, checkboxes and paragraphs. */
export function noteBlocks(markdown: string): NoteBlock[] {
  const blocks: NoteBlock[] = [];
  for (const raw of markdown.split("\n")) {
    if (!raw.trim()) continue;
    const heading = /^\s*#{1,6}\s+(.*)$/.exec(raw);
    const item = /^(\s*)(?:[-*•]|\d+[.)])\s+(?:\[([ xX])\]\s+)?(.*)$/.exec(raw);
    if (heading) blocks.push({ kind: "heading", text: (heading[1] ?? "").replace(/\*\*/g, "").trim() });
    else if (item)
      blocks.push({
        kind: "item",
        text: (item[3] ?? "").trim(),
        checked: item[2] === undefined ? null : item[2].toLowerCase() === "x",
        depth: Math.min(2, Math.floor((item[1] ?? "").replace(/\t/g, "  ").length / 2)),
      });
    else blocks.push({ kind: "text", text: raw.trim() });
  }
  return blocks;
}
/** Plain text for copying or exporting a meeting. */
export function noteText(plan: MeetingPlan, includeTranscript = false) {
  const when = new Date(plan.startedMs || plan.event.startMs).toLocaleString(undefined, {
    dateStyle: "medium",
    timeStyle: "short",
  });
  return [
    `# ${noteTitle(plan)}`,
    when,
    plan.notes.trim(),
    plan.mine?.trim() ? `## My notes\n${plan.mine.trim()}` : "",
    includeTranscript && plan.transcript.trim() ? `## Transcript\n${plan.transcript.trim()}` : "",
  ]
    .filter(Boolean)
    .join("\n\n");
}
export const isFinal = (phase: string) =>
  [
    "ended",
    "missed",
    "canceled",
    "interrupted",
    "failed",
    "fatal_error",
    "data_deleted",
  ].includes(phase);
const phaseNames: Record<string, string> = {
  scheduled: "Scheduled",
  paused: "Paused",
  processing: "Finishing transcript",
  staged: "Ready to join",
  scheduling: "Scheduling",
  opening: "Opening call",
  taking_notes: "Taking notes",
  waiting_room: "Waiting for the host",
  joining: "Joining",
  ready: "Ready to join",
  joined_not_recording: "In the call",
  joined_recording: "Taking notes",
  joined_recording_paused: "Notes paused",
  joined_recording_permission_denied: "Host declined recording",
  post_processing: "Finishing notes",
  leaving: "Leaving",
  ended: "Finished",
  interrupted: "Interrupted",
  fatal_error: "Couldn’t join",
  failed: "Couldn’t take notes",
  missed: "Missed",
  canceled: "Canceled",
  data_deleted: "Removed",
};
export const phaseName = (phase: string) =>
  phaseNames[phase] ?? phase.replaceAll("_", " ");
export function meetingLink(value: string) {
  try {
    const u = new URL(value);
    if (u.protocol !== "https:" || u.username || u.password || u.port)
      return false;
    if (u.hostname === "meet.google.com")
      return /^\/[a-z]{3}-[a-z]{4}-[a-z]{3}\/?$/.test(u.pathname);
    if (/(^|\.)zoom(gov\.com|\.us)$/.test(u.hostname))
      return /^\/(j|w|my)\/[^/]+$/.test(u.pathname);
    return (
      [
        "teams.microsoft.com",
        "teams.live.com",
        "teams.cloud.microsoft",
      ].includes(u.hostname) && /^\/(l\/meetup-join|meet)\/.+/.test(u.pathname)
    );
  } catch {
    return false;
  }
}
// Calendar exports sometimes name an IANA timezone without embedding VTIMEZONE.
function calendarTime(t: InstanceType<typeof ICAL.Time>, tzid: unknown): number {
  if(t.zone.tzid !== "floating") return t.toUnixTime()*1000;
  if(!tzid) return new Date(t.year,t.month-1,t.day,t.hour,t.minute,t.second).getTime();
  const local=Date.UTC(t.year,t.month-1,t.day,t.hour,t.minute,t.second);
  let instant=local;
  try {
    const format=new Intl.DateTimeFormat("en-US",{timeZone:String(tzid),timeZoneName:"longOffset"});
    for(let i=0;i<3;i++) {
      const offset=format.formatToParts(instant).find(p=>p.type==="timeZoneName")?.value??"GMT";
      const match=/GMT([+-])(\d{2}):(\d{2})/.exec(offset);
      const delta=match?(match[1]==="+"?1:-1)*(Number(match[2])*60+Number(match[3]))*60000:0;
      const next=local-delta;if(next===instant)break;instant=next;
    }
  } catch {throw new Error("This file uses an unknown time zone. Export it with time zone information or use Calendar.");}
  return instant;
}
/** Import a bounded preview. Recurrence exceptions and timezone components apply only to this file. */
export function calendarCalls(
  text: string,
  owner: string,
  now = Date.now(),
): MeetingEvent[] {
  if (text.length > 2_000_000)
    throw new Error("Choose a calendar file under 2 MB.");
  const root = new ICAL.Component(ICAL.parse(text));
  if (root.name !== "vcalendar")
    throw new Error("Choose an iCalendar (.ics) file.");
  if(String(root.getFirstPropertyValue("method")).toUpperCase()==="CANCEL") return [];
  let budget=50000;
  const horizon = now + 90 * 86400000,
    calls = new Map<string, MeetingEvent>();
  const email = owner.trim().toLowerCase();
  const components = root.getAllSubcomponents("vevent");
  for (const component of components) {
    if (
      component.hasProperty("recurrence-id") ||
      !component.hasProperty("dtstart")
    )
      continue;
    const event = new ICAL.Event(component, {
      exceptions: components.filter(
        (c) =>
          c.hasProperty("recurrence-id") &&
          c.getFirstPropertyValue("uid") ===
            component.getFirstPropertyValue("uid"),
      ),
    });
    if (event.startDate.isDate) continue;
    const iterator = event.iterator();
    for (let i = 0; i < 20000; i++) {
      if(--budget<0) throw new Error("Choose a smaller calendar export for this date range.");
      const date = iterator.next();
      if (!date || calendarTime(date,component.getFirstProperty("dtstart")?.getParameter("tzid"))>horizon) break;
      const single=event.getOccurrenceDetails(date), item=single.item.component;
      const tz=(name:string)=>item.getFirstProperty(name)?.getParameter("tzid") ?? component.getFirstProperty(name)?.getParameter("tzid");
      const start=calendarTime(single.startDate,tz("dtstart")),end=calendarTime(single.endDate,tz("dtend")??tz("dtstart"));
      if (start >= now && end > start) {
        const item = single.item.component,
          value = (name: string) =>
            String(
              item.getFirstPropertyValue(name) ??
                component.getFirstPropertyValue(name) ??
                "",
            );
        const guests = item.hasProperty("attendee")
          ? item.getAllProperties("attendee")
          : component.getAllProperties("attendee");
        const norm = (s: unknown) =>
          String(s ?? "")
            .toLowerCase()
            .replace(/^mailto:/, "");
        const self = guests.find((p) => norm(p.getFirstValue()) === email);
        const status = String(
          self?.getParameter("partstat") ?? "",
        ).toUpperCase();
        if (
          value("status").toUpperCase() !== "CANCELLED" &&
          (guests.length === 0 ||
            (email &&
              (status === "ACCEPTED" || norm(value("organizer")) === email)))
        ) {
          const fields = [
            "conference",
            "x-google-conference",
            "x-microsoft-skypeteamsmeetingurl",
            "url",
            "location",
            "description",
          ];
          const urls = fields.flatMap(
            (name) => value(name).match(/https:\/\/[^\s<>"\])]+/gi) ?? [],
          );
          const url = urls
            .map((s) => s.replace(/[.,;]+$/, ""))
            .find(meetingLink);
          if (url) {
            const uid = `ics:${event.uid}/${event.isRecurring() ? date.toString() : "single"}`;
            calls.set(uid, {
              uid,
              title: single.item.summary || event.summary || "Meeting",
              url,
              startMs: start,
              endMs: end,
            });
          }
        }
      }
      if (!event.isRecurring() || calls.size >= 250) break;
    }
    if (calls.size >= 250) break;
  }
  return [...calls.values()].sort((a, b) => a.startMs - b.startMs);
}
