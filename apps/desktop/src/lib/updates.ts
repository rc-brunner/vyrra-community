import { invoke } from "@tauri-apps/api/core";
import { useEffect, useState } from "react";

import { isNativeDesktop } from "./native";

export const RELEASES_URL = "https://github.com/rc-brunner/vyrra-community/releases";

export type UpdatePhase =
  | "idle"
  | "checking"
  | "upToDate"
  | "available"
  | "downloading"
  | "installing"
  | "installed"
  | "restarting";

export interface UpdateStatus {
  supported: boolean;
  current: string;
  phase: UpdatePhase;
  version: string | null;
  notes: string | null;
  /** Release date, Unix milliseconds. */
  date: number | null;
  received: number;
  total: number | null;
  error: string | null;
  checkedAt: number | null;
  auto: boolean;
}

const WORKING: ReadonlySet<UpdatePhase> = new Set([
  "checking",
  "downloading",
  "installing",
  "restarting",
]);

// One status shared by the sidebar and Settings, polled quickly only while something runs.
let latest: UpdateStatus | null = null;
const listeners = new Set<(status: UpdateStatus) => void>();
let timer: ReturnType<typeof setTimeout> | undefined;

function publish(status: UpdateStatus) {
  latest = status;
  for (const listener of listeners) listener(status);
  schedule();
}

function schedule() {
  clearTimeout(timer);
  if (listeners.size === 0) return;
  const working = latest !== null && WORKING.has(latest.phase);
  timer = setTimeout(() => void refresh(), working ? 400 : 60_000);
}

async function refresh() {
  try {
    publish(await invoke<UpdateStatus>("update_status"));
  } catch {
    schedule();
  }
}

async function run(
  command: string,
  shown: Partial<UpdateStatus>,
  args?: Record<string, unknown>,
) {
  if (latest) publish({ ...latest, error: null, ...shown });
  try {
    publish(await invoke<UpdateStatus>(command, args));
  } catch (error) {
    await refresh();
    throw error;
  }
}

export const checkForUpdate = () => run("update_check", { phase: "checking" });
export const installUpdate = () =>
  run("update_install", { phase: "downloading", received: 0, total: null });
export const restartToUpdate = () => run("update_restart", {});
export const setAutomaticUpdateChecks = (auto: boolean) =>
  run("update_set_auto", { auto }, { auto });
export const openReleases = () => invoke<void>("update_open_releases");

/** Download progress in percent, or null while the size is unknown. */
export function updateProgress(status: UpdateStatus): number | null {
  if (!status.total) return null;
  return Math.min(100, Math.round((status.received / status.total) * 100));
}

/** The desktop app's update status; null in the browser preview. */
export function useUpdateStatus(): UpdateStatus | null {
  const [status, setStatus] = useState(latest);

  useEffect(() => {
    if (!isNativeDesktop()) return;
    listeners.add(setStatus);
    void refresh();
    return () => {
      listeners.delete(setStatus);
      if (listeners.size === 0) clearTimeout(timer);
    };
  }, []);

  return status;
}
