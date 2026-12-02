import { CircleArrowUp } from "lucide-react";

import { cn } from "../lib/cn";
import {
  installUpdate,
  restartToUpdate,
  updateProgress,
  useUpdateStatus,
} from "../lib/updates";

const sidebarItem =
  "vyrra-nav flex w-full items-center gap-2.5 px-3 py-1.5 text-left font-medium focus-visible:outline-3 focus-visible:outline-offset-2 focus-visible:outline-focus";

/** One click to install a new version, shown only while there is one. */
export function UpdateButton() {
  const status = useUpdateStatus();
  if (!status?.supported) return null;
  const { phase, version } = status;

  if (status.error && (phase === "available" || phase === "installed")) {
    return (
      <a href="#/settings/updates" className={cn(sidebarItem, "text-ink-soft hover:bg-surface-strong")}>
        <CircleArrowUp size={17} className="text-warning" aria-hidden="true" />
        <span>Update didn't finish</span>
      </a>
    );
  }

  if (phase === "available" || phase === "installed") {
    const installed = phase === "installed";
    return (
      <button
        type="button"
        title={installed ? "Restart Vyrra Desktop to use the new version" : `Install version ${version} and restart`}
        onClick={() => void (installed ? restartToUpdate() : installUpdate()).catch(() => undefined)}
        className={cn(sidebarItem, "bg-accent-soft text-ink hover:bg-surface-strong")}
      >
        <CircleArrowUp size={17} className="shrink-0 text-accent" aria-hidden="true" />
        <span className="flex min-w-0 flex-col leading-tight">
          <span>{installed ? "Restart to update" : "Update available"}</span>
          {!installed && <span className="text-xs font-normal text-ink-faint">Version {version}</span>}
        </span>
      </button>
    );
  }

  if (phase === "downloading" || phase === "installing" || phase === "restarting") {
    const progress = updateProgress(status);
    return (
      <p className={cn(sidebarItem, "text-ink-soft")} role="status">
        <CircleArrowUp size={17} className="shrink-0 text-accent" aria-hidden="true" />
        <span>
          {phase === "downloading" && progress !== null ? `Updating… ${progress}%` : "Updating…"}
        </span>
      </p>
    );
  }

  return null;
}
