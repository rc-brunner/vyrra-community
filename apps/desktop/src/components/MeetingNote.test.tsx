import { act, fireEvent, render, renderHook, screen } from "@testing-library/react";
import { invoke } from "@tauri-apps/api/core";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { useLiveLines, type AudioAccess, type LiveLine, type MeetingPlan, type MeetingView } from "../lib/meetings";
import { MeetingNote, Transcript, Warning } from "./MeetingNote";

vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn(),
  isTauri: () => true,
}));

const mockedInvoke = vi.mocked(invoke);
const refused =
  "Vyrra can only hear your microphone, so the other people on this call are missing from these notes. macOS isn’t letting Vyrra record your Mac’s audio, even if Screen & System Audio Recording looks switched on.";
const repair = () => screen.queryByRole("button", { name: "Turn on system audio" });
const restart = () => screen.queryByText("Reopen Vyrra to record system audio.");
const fixed = () => screen.queryByText("System audio is on now.");

/** Renders the warning once the fake backend has answered about system-audio access. `says` is what the page shows for it. */
async function shown(access: AudioAccess, props: { text: string; live: boolean; micOnly: boolean }, says = props.text) {
  mockedInvoke.mockImplementation(async (command) => (command === "meeting_audio_access" ? access : undefined));
  render(<Warning {...props} />);
  await vi.waitFor(() => expect(mockedInvoke).toHaveBeenCalledWith("meeting_audio_access"));
  // Let the answer reach the component, so a test that expects nothing isn't passing early.
  await act(async () => {
    await new Promise((resolve) => setTimeout(resolve, 0));
  });
  expect(screen.getByText(says)).toBeInTheDocument();
}
const live = "Mic only. The call’s audio isn’t being recorded.";
const ended = "Mic only. The call’s audio wasn’t recorded.";

describe("what a capture warning offers", () => {
  beforeEach(() => {
    mockedInvoke.mockReset();
  });

  it("keeps the repair in reach while notes record the microphone alone", async () => {
    // A later warning has replaced the one that named the setting.
    await shown("not_granted", { text: "The speech model stopped responding.", live: true, micOnly: true });

    expect(repair()).toBeInTheDocument();
    expect(restart()).not.toBeInTheDocument();
    expect(fixed()).not.toBeInTheDocument();
  });

  it("offers the repair on a finished note that macOS refused", async () => {
    await shown("not_granted", { text: refused, live: false, micOnly: false }, ended);

    expect(repair()).toBeInTheDocument();
    // The long explanation stays out of the way, for anyone who points at the line.
    expect(screen.getByRole("note")).toHaveAttribute("title", refused);
    expect(screen.queryByText(/Screen & System Audio Recording/)).not.toBeInTheDocument();
  });

  it("still says why notes stopped", async () => {
    await shown(
      "not_granted",
      { text: `${refused} Notes stopped after 20 minutes of silence.`, live: false, micOnly: false },
      `${ended} Notes stopped after 20 minutes of silence.`,
    );
  });

  it("asks for Vyrra to be reopened once access is granted, instead of the repair", async () => {
    await shown("restart", { text: refused, live: true, micOnly: true }, live);

    expect(restart()).toBeInTheDocument();
    expect(repair()).not.toBeInTheDocument();
    expect(fixed()).not.toBeInTheDocument();
  });

  it("tells a finished note the problem is gone, and says nothing to notes still running", async () => {
    await shown("granted", { text: refused, live: false, micOnly: false }, ended);

    expect(fixed()).toBeInTheDocument();
    expect(repair()).not.toBeInTheDocument();
  });

  it("says nothing more while notes run with access", async () => {
    await shown("granted", { text: refused, live: true, micOnly: true }, live);

    expect(repair()).not.toBeInTheDocument();
    expect(restart()).not.toBeInTheDocument();
    expect(fixed()).not.toBeInTheDocument();
  });

  it("leaves a warning about something else alone", async () => {
    await shown("not_granted", { text: "The speech model stopped responding.", live: true, micOnly: false });

    expect(repair()).not.toBeInTheDocument();
  });
});

describe("the live transcript", () => {
  const plan = (transcript: string, phase = "taking_notes") =>
    ({ key: "k", transcript, phase, notes: "", event: { uid: "", title: "", url: "", startMs: 0, endMs: 0 } }) as unknown as MeetingPlan;
  const line = (who: string, time: string, text: string, soft: boolean): LiveLine => ({ who, time, text, soft, nth: 0 });
  const words = () => [...document.querySelectorAll(".transcript-line")].map((el) => `${el.hasAttribute("data-soft") ? "~" : ""}${el.textContent}`);

  it("shows what is being said under the saved lines, and each line once", () => {
    const saved = "[00:01] Me: Hello there.\n[00:09] Them: Good, thanks.";
    const lines = [line("Them", "00:09", "Good, thanks.", false), line("Them", "00:15", "Shall we", true)];
    const { rerender } = render(<Transcript plan={plan(saved)} live lines={lines} />);

    expect(words()).toEqual(["00:01Hello there.", "00:09Good, thanks.", "~00:15Shall we"]);
    // The words carry on under the same speaker, without a second label.
    expect(screen.getAllByText("Them")).toHaveLength(1);

    // The chunk is saved. Until the page reloads the transcript, the capture's own copy stands in.
    const settled = [line("Them", "00:09", "Good, thanks.", false), line("Them", "00:15", "Shall we start?", false)];
    rerender(<Transcript plan={plan(saved)} live lines={settled} />);
    expect(words()).toEqual(["00:01Hello there.", "00:09Good, thanks.", "00:15Shall we start?"]);

    rerender(<Transcript plan={plan(`${saved}\n[00:15] Them: Shall we start?`)} live lines={settled} />);
    expect(words()).toEqual(["00:01Hello there.", "00:09Good, thanks.", "00:15Shall we start?"]);
  });

  it("shows the first words before anything is saved, and says when there is nothing", () => {
    const { rerender } = render(<Transcript plan={plan("")} live lines={[]} />);
    expect(screen.getByText("Listening…")).toBeInTheDocument();

    rerender(<Transcript plan={plan("")} live lines={[line("Me", "00:00", "Good morning", true)]} />);
    expect(words()).toEqual(["~00:00Good morning"]);
    expect(screen.getByText("Me")).toBeInTheDocument();

    rerender(<Transcript plan={plan("", "ended")} live={false} lines={[]} />);
    expect(screen.getByText("No speech captured.")).toBeInTheDocument();
  });

  /**
   * jsdom lays nothing out, so this stands in for a layout. The view is `room.px` tall and
   * `room.wide` wide, over text that is 10 taller for each letter, and it can't be scrolled past
   * either end. Once the text is taller than the view, a scrollbar takes `room.bar` of its width.
   * `room.moved` counts how often the view's place was set.
   */
  function laidOut(view: HTMLElement) {
    const room = { px: 300, wide: 400, bar: 0, moved: 0 };
    let top = 0;
    const height = () => 1000 + 10 * (view.textContent ?? "").length;
    const within = (y: number) => Math.max(0, Math.min(y, height() - room.px));
    Object.defineProperty(view, "scrollHeight", { configurable: true, get: height });
    Object.defineProperty(view, "clientHeight", { configurable: true, get: () => room.px });
    Object.defineProperty(view, "clientWidth", {
      configurable: true,
      get: () => room.wide - (height() > room.px ? room.bar : 0),
    });
    Object.defineProperty(view, "scrollTop", {
      configurable: true,
      get: () => (top = within(top)),
      set: (y: number) => {
        top = within(y);
        room.moved++;
      },
    });
    return room;
  }

  it("follows new words until the reader scrolls up, and again once they are back at the end", () => {
    const saved = "[00:01] Me: Hello there.";
    const { rerender } = render(<Transcript plan={plan(saved)} live lines={[]} />);
    const say = (text: string) =>
      rerender(<Transcript plan={plan(saved)} live lines={[line("Them", "00:09", text, true)]} />);
    const view = document.querySelector<HTMLElement>(".transcript-scroll")!;
    const room = laidOut(view);
    const end = () => view.scrollHeight - view.clientHeight;
    /** The reader scrolls, and the page is told. */
    const scrollTo = (y: number) => {
      view.scrollTop = y;
      fireEvent.scroll(view);
    };
    say("Shall");
    expect(view.scrollTop).toBe(end());

    // The reader scrolls up a little to read a line again. New words leave the view where it is.
    scrollTo(end() - 20);
    let at = view.scrollTop;
    say("Shall we");
    expect(view.scrollTop).toBe(at);

    // Back at the end, they are followed again.
    scrollTo(end());
    say("Shall we start");
    expect(view.scrollTop).toBe(end());

    // A line that gets shorter pulls the view up with it. That is not the reader scrolling.
    say("Shall we");
    fireEvent.scroll(view);
    say("Shall we start?");
    expect(view.scrollTop).toBe(end());

    // The reader scrolls up in the moment new words moved the view down. That counts too.
    scrollTo(end() - 30);
    at = view.scrollTop;
    say("Shall we start? Yes.");
    expect(view.scrollTop).toBe(at);

    // The other order: the reader scrolls up, and new words arrive before the page is told.
    scrollTo(end());
    view.scrollTop = end() - 120;
    at = view.scrollTop;
    say("Shall we start? Yes, let's.");
    expect(view.scrollTop).toBe(at);
    fireEvent.scroll(view);
    say("Shall we start? Yes, let's go.");
    expect(view.scrollTop).toBe(at);

    // Coming back to the end can go untold as well. The words are followed from there.
    view.scrollTop = end();
    say("Shall we start? Yes, let's go. First");
    expect(view.scrollTop).toBe(end());
    fireEvent.scroll(view);
    say("Shall we start? Yes, let's go. First the");
    expect(view.scrollTop).toBe(end());

    // A few pixels up are not the reader leaving. A trackpad settles like that at the end.
    view.scrollTop = end() - 3;
    say("Shall we start? Yes, let's go. First the plan");
    expect(view.scrollTop).toBe(end());
    fireEvent.scroll(view);
    say("Shall we start? Yes, let's go. First the plan for");
    expect(view.scrollTop).toBe(end());

    // A view that grows taller is moved up to stay at its end. That is not the reader either.
    at = view.scrollTop;
    room.px = 350;
    expect(view.scrollTop).toBe(at - 50);
    say("Shall we start? Yes, let's go. First the plan for this");
    expect(view.scrollTop).toBe(end());
    fireEvent.scroll(view);

    // Nor is a line that got shorter in one change, with new words in the next and nothing told.
    say("Shall we start?");
    say("Shall we start? Yes, let's go. First the plan for this week.");
    expect(view.scrollTop).toBe(end());
  });

  it("follows a view that is put on the page after the reader scrolled up in an earlier one", () => {
    const said = (text: string) => [line("Them", "00:09", text, true)];
    const { rerender } = render(<Transcript plan={plan("")} live lines={said("Shall")} />);
    const first = document.querySelector<HTMLElement>(".transcript-scroll")!;
    laidOut(first);
    first.scrollTop = first.scrollHeight;
    fireEvent.scroll(first);
    first.scrollTop = 200;
    fireEvent.scroll(first);
    rerender(<Transcript plan={plan("")} live lines={said("Shall we")} />);
    expect(first.scrollTop).toBe(200);

    // Nothing to show takes the view off the page. The next one starts at its top, unscrolled.
    rerender(<Transcript plan={plan("")} live lines={[]} />);
    expect(screen.getByText("Listening…")).toBeInTheDocument();
    const grow = vi.spyOn(HTMLElement.prototype, "scrollHeight", "get").mockReturnValue(2000);
    const tall = vi.spyOn(HTMLElement.prototype, "clientHeight", "get").mockReturnValue(300);
    rerender(<Transcript plan={plan("")} live lines={said("Shall we")} />);
    const second = document.querySelector<HTMLElement>(".transcript-scroll")!;
    expect(second).not.toBe(first);
    expect(second.scrollTop).toBe(2000);
    grow.mockRestore();
    tall.mockRestore();
  });

  /** A live transcript over the fake layout, with what happens to it while notes run. */
  function running() {
    const saved = "[00:01] Me: Hello there.";
    let lines: LiveLine[] = [];
    const { rerender } = render(<Transcript plan={plan(saved)} live lines={lines} />);
    const view = document.querySelector<HTMLElement>(".transcript-scroll")!;
    const room = laidOut(view);
    /** The note's clock moves: the page is drawn again around the same words. */
    const tick = () => rerender(<Transcript plan={plan(saved)} live lines={lines} />);
    return {
      view,
      room,
      tick,
      end: () => view.scrollHeight - view.clientHeight,
      say(text: string) {
        lines = [line("Them", "00:09", text, true)];
        tick();
      },
      /** The reader scrolls, and the page is told. */
      scrollTo(y: number) {
        view.scrollTop = y;
        fireEvent.scroll(view);
      },
    };
  }

  it("leaves the view where it is while only the note's clock moves", () => {
    const { view, room, tick, end, say, scrollTo } = running();
    say("Shall we");
    expect(view.scrollTop).toBe(end());

    // In WebKit, setting the view's place cancels a key scroll that has just begun, even at the end.
    const moved = room.moved;
    for (let i = 0; i < 3; i++) tick();
    expect(room.moved).toBe(moved);

    // A slow scroll gets away from the end, a few pixels from one tick to the next.
    for (const up of [6, 12, 18]) {
      scrollTo(end() - up);
      tick();
      expect(view.scrollTop).toBe(end() - up);
    }
    const at = view.scrollTop;
    say("Shall we start");
    expect(view.scrollTop).toBe(at);
  });

  it("keeps following when a window that changes size moves the view", () => {
    const { view, room, end, say, scrollTo } = running();
    say("Shall we");
    expect(view.scrollTop).toBe(end());

    // Wider and shorter: lines above wrap anew, and the browser moves the view up to keep its place.
    room.wide = 520;
    room.px = 250;
    view.scrollTop -= 40;
    expect(end() - view.scrollTop).toBe(90);
    fireEvent.scroll(view);
    say("Shall we start");
    expect(view.scrollTop).toBe(end());

    // The same, with new words arriving before the page is told.
    room.wide = 400;
    room.px = 200;
    view.scrollTop -= 30;
    say("Shall we start?");
    expect(view.scrollTop).toBe(end());
    fireEvent.scroll(view);
    say("Shall we start? Yes.");
    expect(view.scrollTop).toBe(end());

    // After that a scroll up is the reader's again.
    scrollTo(end() - 50);
    const at = view.scrollTop;
    say("Shall we start? Yes, let's.");
    expect(view.scrollTop).toBe(at);
  });

  it("takes a scroll up for the reader's after new words brought the view its scrollbar", () => {
    const { view, room, end, say, scrollTo } = running();
    // Everything fits, so there is no scrollbar yet.
    room.bar = 15;
    room.px = view.scrollHeight + 100;
    expect(view.clientWidth).toBe(400);

    // The words that no longer fit make the view narrower. No window changed size for that.
    say("Shall we start with the plan?");
    expect(view.clientWidth).toBe(385);
    expect(view.scrollTop).toBe(end());
    scrollTo(end() - 60);
    const at = view.scrollTop;
    say("Shall we start with the plan? Yes.");
    expect(view.scrollTop).toBe(at);
  });

  it("keeps following when the browser takes back a pixel after a window changed size", () => {
    const { view, room, end, say, scrollTo } = running();
    say("Shall we");
    expect(view.scrollTop).toBe(end());

    // Narrower and shorter, so the end is 50 further away. WebKit puts the view a pixel down with that.
    const before = view.scrollTop;
    room.wide = 390;
    room.px = 250;
    scrollTo(before + 1);
    // A frame later it takes the pixel back, and the size no longer changes.
    scrollTo(before);
    expect(end() - view.scrollTop).toBe(50);
    say("Shall we start");
    expect(view.scrollTop).toBe(end());

    // The pixel stays counted: a reader who scrolls a pixel at a time gets away with the second.
    room.px = 200;
    scrollTo(view.scrollTop);
    scrollTo(view.scrollTop - 1);
    scrollTo(view.scrollTop - 1);
    const at = view.scrollTop;
    expect(end() - at).toBe(52);
    say("Shall we start?");
    expect(view.scrollTop).toBe(at);
  });

  it("keeps the same lines while only the clock moves", async () => {
    vi.useFakeTimers();
    let elapsedMs = 0;
    let text = "Shall we";
    mockedInvoke.mockImplementation(async (command) =>
      command === "meeting_active"
        ? { key: "k", title: "", phase: "taking_notes", elapsedMs: (elapsedMs += 300), lines: [line("Them", "00:09", text, true)] }
        : undefined,
    );
    const { result, unmount } = renderHook(() => useLiveLines("k"));
    await act(() => vi.advanceTimersByTimeAsync(0));
    const first = result.current;
    expect(first.map((l) => l.text)).toEqual(["Shall we"]);

    // Every read brings a new copy. The transcript is only drawn again for new words.
    await act(() => vi.advanceTimersByTimeAsync(300));
    expect(elapsedMs).toBeGreaterThan(300);
    expect(result.current).toBe(first);

    text = "Shall we start";
    await act(() => vi.advanceTimersByTimeAsync(300));
    expect(result.current.map((l) => l.text)).toEqual(["Shall we start"]);
    unmount();
    vi.useRealTimers();
  });
});

describe("a finished note", () => {
  // Its own key: the tests above leave notes "k" running in the shared live state.
  const note = (changes: Partial<MeetingPlan> = {}): MeetingPlan => ({
    key: "done",
    event: { uid: "note:1", title: "", url: "", startMs: 0, endMs: 0 },
    mode: "local",
    phase: "ended",
    source: "system",
    server: "",
    remote: null,
    transcript: "[00:01] Me: We agreed to ship on Friday.",
    notes: "",
    error: null,
    adhoc: true,
    ...changes,
  });
  const view: MeetingView = {
    profile: { name: "Vyrra Notes", server: "", source: "system", image: null },
    avatar: "",
    sources: [["system", "All system audio"]],
    plans: [],
    active: null,
    writing: [],
    ready: true,
    writer: true,
  };
  const shown = (plan: MeetingPlan, reload = async () => {}) => render(<MeetingNote plan={plan} view={view} reload={reload} />);
  const asked = () => mockedInvoke.mock.calls.filter(([command]) => command === "meeting_summarize");

  beforeEach(() => {
    mockedInvoke.mockReset();
    mockedInvoke.mockImplementation(async (command) => (command === "meeting_audio_access" ? "granted" : null));
  });

  it("copies with the icon the rest of the app copies with", async () => {
    shown(note());
    expect((await screen.findByRole("button", { name: "Copy notes" })).querySelector("svg")).toHaveClass("lucide-copy");
  });

  it("writes AI notes when asked, not by itself", async () => {
    const reload = vi.fn(async () => {});
    shown(note(), reload);
    const write = await screen.findByRole("button", { name: "Write AI notes" });
    // The transcript is the note. Nothing more is said about notes nobody asked for.
    expect(screen.queryByText("No AI notes yet.")).not.toBeInTheDocument();
    expect(asked()).toHaveLength(0);

    fireEvent.click(write);
    await vi.waitFor(() => expect(asked()).toEqual([["meeting_summarize", { key: "done" }]]));
    await vi.waitFor(() => expect(reload).toHaveBeenCalled());
  });

  it("says why notes were not written, and offers to try again", async () => {
    const { unmount } = shown(note({ notesError: "The writing model stopped." }));
    expect(await screen.findByRole("button", { name: "Try again" })).toBeInTheDocument();
    expect(screen.getByText("The writing model stopped.")).toBeInTheDocument();
    unmount();

    // A refusal that is not kept on the note shows under the button it answers.
    mockedInvoke.mockImplementation(async (command) => {
      if (command === "meeting_summarize") throw "There is too little here to write notes from.";
      return command === "meeting_audio_access" ? "granted" : null;
    });
    shown(note({ transcript: "[00:00] Me: Hello." }));
    fireEvent.click(await screen.findByRole("button", { name: "Write AI notes" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("There is too little here to write notes from.");
  });
});
