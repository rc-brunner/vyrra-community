import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { invoke } from "@tauri-apps/api/core";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { SystemAudioFix } from "./SystemAudioFix";

vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn(),
  isTauri: () => true,
}));

const mockedInvoke = vi.mocked(invoke);
const repairs = () => mockedInvoke.mock.calls.filter(([command]) => command === "meeting_repair_audio");

describe("turning on system audio", () => {
  beforeEach(() => {
    mockedInvoke.mockReset();
  });

  it("asks macOS once, then shows the two steps only the user can take", async () => {
    mockedInvoke.mockResolvedValue(undefined);
    const user = userEvent.setup();
    render(<SystemAudioFix />);

    await user.click(screen.getByRole("button", { name: "Turn on system audio" }));

    expect(await screen.findByText("Two steps left, in System Settings:")).toBeInTheDocument();
    expect(screen.getByText(/Turn on Vyrra Desktop in the list at the top of the page that opened/)).toBeInTheDocument();
    expect(screen.getByText(/Choose Quit & Reopen when macOS asks/)).toBeInTheDocument();
    expect(screen.queryByText(/These notes end when Vyrra restarts/)).not.toBeInTheDocument();
    // The request is not repeated from here, because it clears Vyrra's entry before asking.
    expect(screen.queryByRole("button", { name: "Turn on system audio" })).not.toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Open System Settings again" }));

    expect(mockedInvoke).toHaveBeenLastCalledWith("meeting_open_settings", { pane: "screen" });
    expect(repairs()).toHaveLength(1);
  });

  it("says that restarting ends the notes being taken", async () => {
    mockedInvoke.mockResolvedValue(undefined);
    const user = userEvent.setup();
    render(<SystemAudioFix live />);

    await user.click(screen.getByRole("button", { name: "Turn on system audio" }));

    expect(await screen.findByText(/These notes end when Vyrra restarts/)).toBeInTheDocument();
  });

  it("says what went wrong and lets the user try again", async () => {
    mockedInvoke.mockRejectedValue("System Settings could not be opened.");
    const user = userEvent.setup();
    render(<SystemAudioFix />);

    await user.click(screen.getByRole("button", { name: "Turn on system audio" }));

    expect(await screen.findByRole("alert")).toHaveTextContent("System Settings could not be opened.");
    expect(screen.queryByText("Two steps left, in System Settings:")).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Turn on system audio" })).toBeEnabled();
  });
});
