import { act, render, screen } from "@testing-library/react";
import { invoke } from "@tauri-apps/api/core";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import type { MeetingView } from "../lib/meetings";
import { MeetingsPage } from "./MeetingsPage";

vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn(),
  isTauri: () => true,
}));

const mockedInvoke = vi.mocked(invoke);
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
const answers: Record<string, unknown> = {
  meeting_list: view,
  meeting_active: null,
  meeting_upcoming: [],
  meeting_audio_access: "granted",
};
const reads = () => mockedInvoke.mock.calls.filter(([command]) => command === "meeting_list").length;
/** The window is covered or uncovered, as when the user switches to the call and back. */
function becomes(state: DocumentVisibilityState) {
  vi.spyOn(document, "visibilityState", "get").mockReturnValue(state);
  document.dispatchEvent(new Event("visibilitychange"));
}

describe("the notes on the Meetings page", () => {
  beforeEach(() => {
    mockedInvoke.mockReset();
    mockedInvoke.mockImplementation(async (command) => answers[command] ?? null);
    window.location.hash = "/meetings";
  });
  afterEach(() => vi.restoreAllMocks());

  it("are read again the moment the window is looked at", async () => {
    render(<MeetingsPage />);
    await screen.findByText("Press Start notes when a meeting begins.");
    const before = reads();

    // A hidden window skips its reads, so a transcript on screen falls behind the live lines.
    becomes("hidden");
    expect(reads()).toBe(before);

    // No waiting for the next tick of the timer: the transcript catches up as the window appears.
    await act(async () => becomes("visible"));
    expect(reads()).toBe(before + 1);
  });
});
