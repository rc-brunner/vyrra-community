import {readFileSync} from "node:fs";
import {resolve} from "node:path";
import {describe,expect,it} from "vitest";
import {calendarCalls,clock,duration,liveLabel,meetingLink,noteBlocks,noteText,noteTitle,systemAudioAdvice,transcriptTurns,warningPane,type LiveNotes,type MeetingPlan} from "./meetings";
const ics=(...props:string[])=>["BEGIN:VCALENDAR","VERSION:2.0","BEGIN:VEVENT","UID:studio-series","SUMMARY:Studio standup","URL:https://meet.google.com/aaa-bbbb-ccc",...props,"END:VEVENT","END:VCALENDAR"].join("\r\n");
const now=Date.parse("2027-03-12T00:00Z");
describe("meeting calendar import",()=>{
  it("only offers the owner’s accepted invitations and preserves local time across DST",()=>{
    const data=ics("DTSTART;TZID=America/New_York:20270313T090000","DTEND;TZID=America/New_York:20270313T093000","RRULE:FREQ=DAILY;COUNT=3","ATTENDEE;PARTSTAT=ACCEPTED:mailto:studio@example.test","ATTENDEE;PARTSTAT=DECLINED:mailto:other@example.test");
    expect(calendarCalls(data,"other@example.test",now)).toEqual([]);expect(calendarCalls(data,"",now)).toEqual([]);
    const calls=calendarCalls(data,"Studio@example.test",now);expect(calls.map(e=>new Date(e.startMs).toISOString())).toEqual(["2027-03-13T14:00:00.000Z","2027-03-14T13:00:00.000Z","2027-03-15T13:00:00.000Z"]);expect(new Set(calls.map(c=>c.uid)).size).toBe(3);
  });
  it("respects exclusions and cancellation, rejects unrelated URLs",()=>{
    const data=ics("DTSTART:20270313T090000Z","DTEND:20270313T093000Z","RRULE:FREQ=DAILY;COUNT=3","EXDATE:20270314T090000Z");expect(calendarCalls(data,"",now)).toHaveLength(2);
    expect(calendarCalls(data.replace("SUMMARY:","STATUS:CANCELLED\r\nSUMMARY:"),"",now)).toEqual([]);
    expect(calendarCalls(data.replace("meet.google.com","meet.google.com.unrelated.test"),"",now)).toEqual([]);
    expect(meetingLink("https://zoom.us@unrelated.test/j/12")).toBe(false);
  });
});

describe("meeting note text", () => {
  it("reads saved transcripts, including older speaker labels, into turns that keep every line", () => {
    expect(
      transcriptTurns("[00:01] Me: Hello there\n[00:04] Me: how are you\n\n[00:09] Them: Good, thanks\n[1:02:03] Meeting audio: Next item\nMicrophone: Time: 5pm"),
    ).toEqual([
      { who: "Me", mine: true, lines: [{ time: "00:01", text: "Hello there" }, { time: "00:04", text: "how are you" }] },
      { who: "Them", mine: false, lines: [{ time: "00:09", text: "Good, thanks" }, { time: "1:02:03", text: "Next item" }] },
      { who: "Me", mine: true, lines: [{ time: null, text: "Time: 5pm" }] },
    ]);
  });

  it("names the live state, including notes that only hear the microphone", () => {
    const live: LiveNotes = { key: "k", title: "", phase: "taking_notes", elapsedMs: 0, paused: false, me: 0, them: 0, backlog: 0, warning: null, micOnly: false };
    expect(liveLabel(live)).toBe("Taking notes");
    expect(liveLabel({ ...live, micOnly: true })).toBe("Mic only");
    expect(liveLabel({ ...live, micOnly: true, paused: true })).toBe("Paused");
    expect(liveLabel({ ...live, phase: "processing" })).toBe("Finishing…");
  });

  it("offers the system-audio repair for the warning macOS causes, and for no other", () => {
    // The sentences the capture code shows. Only the refusal by macOS names the privacy setting.
    const capture = readFileSync(resolve(process.cwd(), "src-tauri/src/meetings/local.rs"), "utf8");
    const refused = /const AUDIO_REFUSED: &str = "([^"]+)";/.exec(capture)?.[1] ?? "";
    expect(refused).toContain("macOS isn’t letting Vyrra record your Mac’s audio");
    expect(warningPane(refused)).toBe("screen");
    const others = [...capture.matchAll(/^\s+"(Vyrra can only hear your microphone[^"]+)"$/gm)].map((m) => m[1] ?? "");
    expect(others).toHaveLength(2);
    for (const text of others) expect(warningPane(text)).toBeNull();
    expect(warningPane("Meeting audio was interrupted.")).toBeNull();
    expect(warningPane("Allow Vyrra Desktop under Privacy & Security → Microphone.")).toBe("microphone");
  });
  it("offers the repair only while macOS reports no access, and never calls running notes fixed", () => {
    // A note that has the call’s audio is told nothing.
    for (const access of ["not_granted", "restart", "granted", "unsupported", null] as const)
      for (const live of [true, false]) expect(systemAudioAdvice(access, false, live)).toBeNull();
    for (const live of [true, false]) {
      // The repair clears Vyrra’s entry in System Settings, so nothing else may offer it.
      expect(systemAudioAdvice("not_granted", true, live)).toBe("repair");
      expect(systemAudioAdvice("restart", true, live)).toBe("restart");
      expect(systemAudioAdvice("unsupported", true, live)).toBeNull();
      expect(systemAudioAdvice(null, true, live)).toBeNull();
    }
    expect(systemAudioAdvice("granted", true, false)).toBe("fixed");
    // Notes in progress can’t pick the audio up, so they aren’t told the problem is gone.
    expect(systemAudioAdvice("granted", true, true)).toBeNull();
  });
  it("reads a small Markdown subset for generated notes", () => {
    expect(noteBlocks("## **Summary**\nWe agreed.\n- Point\n  - Detail\n- [ ] Sam: send deck\n- [x] Done\n1. First")).toEqual([
      { kind: "heading", text: "Summary" },
      { kind: "text", text: "We agreed." },
      { kind: "item", text: "Point", checked: null, depth: 0 },
      { kind: "item", text: "Detail", checked: null, depth: 1 },
      { kind: "item", text: "Sam: send deck", checked: false, depth: 0 },
      { kind: "item", text: "Done", checked: true, depth: 0 },
      { kind: "item", text: "First", checked: null, depth: 0 },
    ]);
  });

  it("copies notes with the user’s own notes, and exports the transcript too", () => {
    const plan: MeetingPlan = {
      key: "k",
      event: { uid: "note:1", title: "", url: "", startMs: 0, endMs: 0 },
      mode: "local",
      phase: "ended",
      source: "system",
      server: "",
      remote: null,
      transcript: "[00:01] Me: Hi",
      notes: "## Summary\nShort.",
      error: null,
      adhoc: true,
      title: "",
      mine: "Remember the budget",
      startedMs: Date.parse("2027-03-12T15:00Z"),
      durationMs: 60_000,
    };
    const copied = noteText(plan);
    expect(copied.startsWith("# Meeting notes\n\n")).toBe(true);
    expect(copied).toContain("## Summary\nShort.\n\n## My notes\nRemember the budget");
    expect(copied).not.toContain("Transcript");
    expect(noteText(plan, true)).toContain("## Transcript\n[00:01] Me: Hi");
    expect(noteTitle({ ...plan, title: "  Weekly sync " })).toBe("Weekly sync");
    expect(noteTitle({ ...plan, adhoc: false })).toBe("Meeting");
  });

  it("formats elapsed time and durations", () => {
    expect(clock(65_000)).toBe("01:05");
    expect(clock(3_725_000)).toBe("1:02:05");
    expect(clock(-5)).toBe("00:00");
    expect(duration(20_000)).toBe("under a minute");
    expect(duration(45 * 60_000)).toBe("45 min");
    expect(duration(125 * 60_000)).toBe("2 h 5 min");
  });
});
