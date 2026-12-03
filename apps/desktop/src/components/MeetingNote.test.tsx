import { act, render, screen } from "@testing-library/react";
import { invoke } from "@tauri-apps/api/core";
import { beforeEach, describe, expect, it, vi } from "vitest";

import type { AudioAccess, LiveLine, MeetingPlan } from "../lib/meetings";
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
});
