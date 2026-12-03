import { fireEvent, render, screen } from "@testing-library/react";
import { invoke } from "@tauri-apps/api/core";
import { beforeEach, describe, expect, it, vi } from "vitest";

import type { MeetingView } from "../lib/meetings";
import { MeetingProfile } from "./MeetingProfile";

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

describe("meeting settings", () => {
  /** What the app has saved. A profile from before the setting existed has none. */
  let saved: boolean | undefined;
  beforeEach(() => {
    saved = undefined;
    mockedInvoke.mockReset();
    mockedInvoke.mockImplementation(async (command, args) => {
      if (command === "meeting_auto_notes") saved = (args as { on: boolean }).on;
      if (command !== "meeting_list") return null;
      return saved === undefined ? view : { ...view, profile: { ...view.profile, autoNotes: saved } };
    });
  });

  it("leave AI notes to be asked for until the switch is turned on", async () => {
    render(<MeetingProfile />);
    const auto = await screen.findByRole("switch", { name: "Write AI notes automatically" });
    expect(auto).toHaveAttribute("aria-checked", "false");

    // The switch saves by itself. A name being typed is not saved with it, and is not lost.
    const name = screen.getByLabelText("Participant name");
    fireEvent.change(name, { target: { value: "Nova" } });
    fireEvent.click(auto);
    await vi.waitFor(() => expect(auto).toHaveAttribute("aria-checked", "true"));
    expect(mockedInvoke).toHaveBeenCalledWith("meeting_auto_notes", { on: true });
    expect(mockedInvoke).not.toHaveBeenCalledWith("meeting_profile", expect.anything());
    expect(name).toHaveValue("Nova");

    await vi.waitFor(() => expect(auto).toBeEnabled());
    fireEvent.click(auto);
    await vi.waitFor(() => expect(auto).toHaveAttribute("aria-checked", "false"));
    expect(mockedInvoke).toHaveBeenLastCalledWith("meeting_list");
    expect(saved).toBe(false);
  });
});
