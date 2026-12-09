import { act, fireEvent, render, screen } from "@testing-library/react";
import { invoke } from "@tauri-apps/api/core";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import type { LiveNotes, MeetingPlan, MeetingView } from "../lib/meetings";
import { MyNotes } from "./MeetingNote";
import { NotePanel } from "./NotePanel";
import { RecordingIndicator } from "./RecordingIndicator";
import { StartNotes } from "./StartNotes";

vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn(),
  isTauri: () => true,
}));

const mockedInvoke = vi.mocked(invoke);
const key = "a".repeat(64);
const note = (changes: Partial<MeetingPlan> = {}): MeetingPlan => ({
  key,
  event: { uid: "note:1", title: "", url: "", startMs: 0, endMs: 0 },
  mode: "local",
  phase: "taking_notes",
  source: "system",
  server: "",
  remote: null,
  transcript: "[00:01] Me: Hello there.\n[00:03] Meeting audio: Welcome, everyone.",
  notes: "",
  error: null,
  adhoc: true,
  mine: "",
  ...changes,
});
const viewOf = (plan: MeetingPlan): MeetingView => ({
  profile: { name: "Vyrra Notes", server: "", source: "system", image: null },
  avatar: "",
  sources: [["system", "All system audio"]],
  plans: [plan],
  active: key,
  writing: [],
  ready: true,
  writer: true,
});
const running: LiveNotes = {
  key,
  title: "",
  phase: "capturing",
  elapsedMs: 65_000,
  paused: false,
  me: 0.2,
  them: 0.1,
  backlog: 0,
  warning: null,
  micOnly: false,
  lines: [],
};
let answers: Record<string, unknown>;
const calls = (command: string) => mockedInvoke.mock.calls.filter(([name]) => name === command);

beforeEach(() => {
  mockedInvoke.mockReset();
  answers = { meeting_note: viewOf(note()), meeting_active: running, meeting_audio_access: "granted" };
  mockedInvoke.mockImplementation(async (command) => {
    const answer = answers[command];
    if (answer instanceof Error) throw answer.message;
    return answer ?? null;
  });
  window.location.hash = `#/note-panel/${key}`;
});
afterEach(() => {
  vi.restoreAllMocks();
  window.location.hash = "";
});

describe("the floating notes window", () => {
  it("reads only its own note and puts the transcript first, with Stop in reach", async () => {
    render(<NotePanel />);

    expect(await screen.findByText("Hello there.")).toBeInTheDocument();
    expect(screen.getByText("Welcome, everyone.")).toBeInTheDocument();
    expect(calls("meeting_note")[0]).toEqual(["meeting_note", { key }]);
    // The other notes and the participant picture stay out of a read made every second.
    expect(calls("meeting_list")).toHaveLength(0);

    expect(screen.getByRole("textbox", { name: "My notes" })).toBeInTheDocument();
    fireEvent.click(await screen.findByRole("button", { name: "Stop" }));
    await vi.waitFor(() => expect(calls("meeting_stop_active")).toHaveLength(1));
  });

  it("stays on top until asked not to", async () => {
    render(<NotePanel />);
    const pin = await screen.findByRole("button", { name: "Keep on top" });
    expect(pin).toHaveAttribute("aria-pressed", "true");

    fireEvent.click(pin);
    await vi.waitFor(() => expect(calls("meeting_panel_pin")).toEqual([["meeting_panel_pin", { on: false }]]));
    await vi.waitFor(() => expect(pin).toHaveAttribute("aria-pressed", "false"));
  });

  it("opens a finished note on its AI notes, and copies it", async () => {
    answers.meeting_active = null;
    answers.meeting_note = viewOf(note({ phase: "ended", notes: "## Summary\nShip on Friday." }));
    render(<NotePanel />);

    expect(await screen.findByRole("tab", { name: "AI notes" })).toHaveAttribute("aria-selected", "true");
    expect(screen.getByText("Ship on Friday.")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Stop" })).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Copy notes" }).querySelector("svg")).toHaveClass("lucide-copy");
  });

  it("follows the window to another note", async () => {
    render(<NotePanel />);
    await screen.findByText("Hello there.");
    const other = "b".repeat(64);
    answers.meeting_note = viewOf(note({ key: other, transcript: "[00:02] Me: A different call." }));

    await act(async () => {
      window.location.hash = `#/note-panel/${other}`;
      window.dispatchEvent(new HashChangeEvent("hashchange"));
    });
    expect(await screen.findByText("A different call.")).toBeInTheDocument();
    expect(calls("meeting_note").at(-1)).toEqual(["meeting_note", { key: other }]);
  });
});

describe("the dictation pill", () => {
  it("moves by its body while its buttons still click", async () => {
    answers.dictation_status = {
      phase: "listening",
      model: "ready",
      elapsedMs: 1_000,
      level: 0.3,
      text: "",
      revision: 1,
      error: null,
      delivery: null,
    };
    render(<RecordingIndicator />);
    const finish = await screen.findByRole("button", { name: "Finish dictation" });

    // The whole pill is a drag handle; only its buttons click.
    expect(screen.getByRole("main")).toHaveAttribute("data-tauri-drag-region", "deep");
    expect(screen.getByText("Listening").closest("button")).toBeNull();

    fireEvent.click(finish);
    await vi.waitFor(() =>
      expect(calls("dictation_action")).toEqual([["dictation_action", { action: "finish" }]]),
    );
  });
});

describe("starting notes", () => {
  it("starts them and leaves the main window where it is, for Vyrra to open the floating notes", async () => {
    answers.meeting_active = null;
    answers.meeting_start = key;
    window.location.hash = "#/capture";
    render(<StartNotes />);

    fireEvent.click(await screen.findByRole("button", { name: "Start notes" }));
    await vi.waitFor(() => expect(calls("meeting_start")).toHaveLength(1));
    expect(calls("meeting_panel")).toEqual([]);
    expect(window.location.hash).toBe("#/capture");
  });

  it("brings the floating notes back from the timer while notes run", async () => {
    window.location.hash = "#/capture";
    render(<StartNotes />);

    fireEvent.click(await screen.findByRole("link", { name: /^Taking notes, / }));
    await vi.waitFor(() => expect(calls("meeting_panel")).toEqual([["meeting_panel", { key }]]));
    expect(window.location.hash).toBe("#/capture");
  });

  it("shows the note in the main window when the floating window can't open", async () => {
    answers.meeting_panel = new Error("The notes window could not open.");
    window.location.hash = "#/capture";
    render(<StartNotes />);

    fireEvent.click(await screen.findByRole("link", { name: /^Taking notes, / }));
    await vi.waitFor(() => expect(window.location.hash).toBe(`#/meetings/${key}`));
  });
});

describe("your notes in two windows", () => {
  it("shows what the other window saved, unless something typed here is waiting", () => {
    const { rerender } = render(<MyNotes plan={note({ mine: "" })} live={false} compact />);
    const box = screen.getByRole("textbox", { name: "My notes" });

    rerender(<MyNotes plan={note({ mine: "Typed in the other window" })} live={false} compact />);
    expect(box).toHaveValue("Typed in the other window");

    fireEvent.change(box, { target: { value: "Typed here" } });
    rerender(<MyNotes plan={note({ mine: "Typed there again" })} live={false} compact />);
    expect(box).toHaveValue("Typed here");
  });
});
