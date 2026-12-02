import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { invoke } from "@tauri-apps/api/core";
import { beforeEach, describe, expect, it, vi } from "vitest";

import type { UpdateStatus } from "../lib/updates";
import { UpdateButton } from "./UpdateButton";
import { UpdateSettings } from "./UpdateSettings";

vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn(),
  isTauri: () => true,
}));

const mockedInvoke = vi.mocked(invoke);

const idle: UpdateStatus = {
  supported: true,
  current: "0.2.0",
  phase: "idle",
  version: null,
  notes: null,
  date: null,
  received: 0,
  total: null,
  error: null,
  checkedAt: null,
  auto: true,
};

const available: UpdateStatus = {
  ...idle,
  phase: "available",
  version: "0.2.1",
  notes: "Meeting notes start faster.",
};

/** Answers update_status with `status`, and other commands from `replies`. */
function respond(status: UpdateStatus, replies: Record<string, UpdateStatus> = {}) {
  mockedInvoke.mockImplementation(((command: string) =>
    Promise.resolve(replies[command] ?? status)) as typeof invoke);
}

describe("app updates", () => {
  beforeEach(() => {
    mockedInvoke.mockReset();
  });

  it("installs a new version with one click and shows what's new", async () => {
    respond(available, { update_install: { ...available, phase: "restarting" } });
    const user = userEvent.setup();
    render(<UpdateSettings />);

    expect(await screen.findByText("Version 0.2.1 is ready to install.")).toBeInTheDocument();
    expect(screen.getByText("Meeting notes start faster.")).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Update and restart" }));

    expect(mockedInvoke).toHaveBeenCalledWith("update_install", undefined);
    expect(await screen.findByText("Restarting…")).toBeInTheDocument();
  });

  it("checks on request and says when the app is up to date", async () => {
    respond(idle, {
      update_check: { ...idle, phase: "upToDate", checkedAt: Date.UTC(2026, 11, 1, 12) },
    });
    const user = userEvent.setup();
    render(<UpdateSettings />);

    await user.click(await screen.findByRole("button", { name: "Check now" }));

    expect(mockedInvoke).toHaveBeenCalledWith("update_check", undefined);
    expect(await screen.findByText(/You're up to date\. Checked/)).toBeInTheDocument();
  });

  it("lets people turn automatic checks off", async () => {
    respond(idle, { update_set_auto: { ...idle, auto: false } });
    const user = userEvent.setup();
    render(<UpdateSettings />);

    const toggle = await screen.findByRole("switch", { name: "Check for updates automatically" });
    expect(toggle).toHaveAttribute("aria-checked", "true");
    await user.click(toggle);

    expect(mockedInvoke).toHaveBeenCalledWith("update_set_auto", { auto: false });
    await waitFor(() => expect(toggle).toHaveAttribute("aria-checked", "false"));
  });

  it("explains why an update has to wait", async () => {
    respond({ ...available, error: "Vyrra is taking meeting notes. Update after the meeting." });
    render(<UpdateSettings />);

    expect(await screen.findByText("Update didn't finish")).toBeInTheDocument();
    expect(
      screen.getByText("Vyrra is taking meeting notes. Update after the meeting."),
    ).toBeInTheDocument();
  });

  it("sends platforms without one-click updates to the Releases page", async () => {
    respond({ ...idle, supported: false });
    const user = userEvent.setup();
    render(<UpdateSettings />);

    await user.click(await screen.findByRole("button", { name: "Open Releases" }));

    expect(mockedInvoke).toHaveBeenCalledWith("update_open_releases");
  });

  it("puts a one-click update in the sidebar only when there is one", async () => {
    respond(idle);
    const { unmount } = render(<UpdateButton />);
    await waitFor(() => expect(mockedInvoke).toHaveBeenCalledWith("update_status"));
    expect(screen.queryByRole("button")).not.toBeInTheDocument();
    unmount();

    respond(available, { update_install: { ...available, phase: "downloading", received: 5, total: 10 } });
    const user = userEvent.setup();
    render(<UpdateButton />);

    await user.click(await screen.findByRole("button", { name: /Update available/ }));

    expect(mockedInvoke).toHaveBeenCalledWith("update_install", undefined);
    expect(await screen.findByText("Updating… 50%")).toBeInTheDocument();
  });
});
