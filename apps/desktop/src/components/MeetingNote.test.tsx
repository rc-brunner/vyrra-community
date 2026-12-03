import { act, fireEvent, render, renderHook, screen } from "@testing-library/react";
import { invoke } from "@tauri-apps/api/core";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { useLiveLines, type AudioAccess, type LiveLine, type MeetingPlan } from "../lib/meetings";
import { Transcript, Warning } from "./MeetingNote";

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

  it("follows new words until the reader scrolls up, and again once they are back at the end", () => {
    const saved = "[00:01] Me: Hello there.";
    const said = (text: string) => [line("Them", "00:09", text, true)];
    const { rerender } = render(<Transcript plan={plan(saved)} live lines={said("Shall")} />);
    const view = document.querySelector<HTMLElement>(".transcript-scroll")!;
    // jsdom lays nothing out. The view is 300 tall over `height` of text.
    let height = 1000;
    Object.defineProperty(view, "scrollHeight", { configurable: true, get: () => height });
    Object.defineProperty(view, "clientHeight", { configurable: true, get: () => 300 });
    const end = () => height - 300;
    const scrollTo = (y: number) => {
      view.scrollTop = y;
      fireEvent.scroll(view);
    };
    scrollTo(end());

    // The reader scrolls up a little to read a line again. New words leave the view where it is.
    scrollTo(end() - 20);
    height = 1040;
    rerender(<Transcript plan={plan(saved)} live lines={said("Shall we")} />);
    expect(view.scrollTop).toBe(680);

    // Back at the end, they are followed again.
    scrollTo(end());
    height = 1100;
    rerender(<Transcript plan={plan(saved)} live lines={said("Shall we start")} />);
    expect(view.scrollTop).toBe(height);

    // A line that gets shorter pulls the view up with it. That is not the reader scrolling.
    scrollTo(end());
    height = 1060;
    scrollTo(end());
    height = 1120;
    rerender(<Transcript plan={plan(saved)} live lines={said("Shall we start?")} />);
    expect(view.scrollTop).toBe(height);

    // The reader scrolls up in the moment new words moved the view down. That counts too.
    view.scrollTop = end();
    scrollTo(end() - 30);
    height = 1160;
    rerender(<Transcript plan={plan(saved)} live lines={said("Shall we start? Yes.")} />);
    expect(view.scrollTop).toBe(790);

    // The other order: the reader scrolls up, and new words arrive before the page is told.
    scrollTo(end());
    view.scrollTop = end() - 120;
    height = 1200;
    rerender(<Transcript plan={plan(saved)} live lines={said("Shall we start? Yes, let's.")} />);
    expect(view.scrollTop).toBe(740);
    fireEvent.scroll(view);
    height = 1240;
    rerender(<Transcript plan={plan(saved)} live lines={said("Shall we start? Yes, let's go.")} />);
    expect(view.scrollTop).toBe(740);

    // A line that got shorter pulled the view up, and the page has not been told that either.
    scrollTo(end());
    height = 1180;
    view.scrollTop = end();
    rerender(<Transcript plan={plan(saved)} live lines={said("Shall we start? Yes.")} />);
    expect(view.scrollTop).toBe(height);
  });

  it("follows a view that is put on the page after the reader scrolled an earlier one", () => {
    const said = (text: string) => [line("Them", "00:09", text, true)];
    const sized = (view: HTMLElement, height: () => number) => {
      Object.defineProperty(view, "scrollHeight", { configurable: true, get: height });
      Object.defineProperty(view, "clientHeight", { configurable: true, get: () => 300 });
    };
    const { rerender } = render(<Transcript plan={plan("")} live lines={said("Shall")} />);
    const first = document.querySelector<HTMLElement>(".transcript-scroll")!;
    sized(first, () => 1000);
    first.scrollTop = 700;
    fireEvent.scroll(first);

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
