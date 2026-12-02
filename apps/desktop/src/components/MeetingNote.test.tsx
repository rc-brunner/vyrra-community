import { act, render, screen } from "@testing-library/react";
import { invoke } from "@tauri-apps/api/core";
import { beforeEach, describe, expect, it, vi } from "vitest";

import type { AudioAccess } from "../lib/meetings";
import { Warning } from "./MeetingNote";

vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn(),
  isTauri: () => true,
}));

const mockedInvoke = vi.mocked(invoke);
const refused =
  "Vyrra can only hear your microphone, so the other people on this call are missing from these notes. macOS isn’t letting Vyrra record your Mac’s audio, even if Screen & System Audio Recording looks switched on.";
const repair = () => screen.queryByRole("button", { name: "Turn on system audio" });
const restart = () => screen.queryByText(/Vyrra has to restart to use it/);
const fixed = () => screen.queryByText(/new notes will include everyone/);

/** Renders the warning once the fake backend has answered about system-audio access. */
async function shown(access: AudioAccess, props: { text: string; live: boolean; micOnly: boolean }) {
  mockedInvoke.mockImplementation(async (command) => (command === "meeting_audio_access" ? access : undefined));
  render(<Warning {...props} />);
  await vi.waitFor(() => expect(mockedInvoke).toHaveBeenCalledWith("meeting_audio_access"));
  // Let the answer reach the component, so a test that expects nothing isn't passing early.
  await act(async () => {
    await new Promise((resolve) => setTimeout(resolve, 0));
  });
  expect(screen.getByText(props.text)).toBeInTheDocument();
}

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
    await shown("not_granted", { text: refused, live: false, micOnly: false });

    expect(repair()).toBeInTheDocument();
  });

  it("asks for Vyrra to be reopened once access is granted, instead of the repair", async () => {
    await shown("restart", { text: refused, live: true, micOnly: true });

    expect(restart()).toBeInTheDocument();
    expect(repair()).not.toBeInTheDocument();
    expect(fixed()).not.toBeInTheDocument();
  });

  it("tells a finished note the problem is gone, and says nothing to notes still running", async () => {
    await shown("granted", { text: refused, live: false, micOnly: false });

    expect(fixed()).toBeInTheDocument();
    expect(repair()).not.toBeInTheDocument();
  });

  it("says nothing more while notes run with access", async () => {
    await shown("granted", { text: refused, live: true, micOnly: true });

    expect(repair()).not.toBeInTheDocument();
    expect(restart()).not.toBeInTheDocument();
    expect(fixed()).not.toBeInTheDocument();
  });

  it("leaves a warning about something else alone", async () => {
    await shown("not_granted", { text: "The speech model stopped responding.", live: true, micOnly: false });

    expect(repair()).not.toBeInTheDocument();
  });
});
