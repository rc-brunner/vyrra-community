import { useState, type ReactNode } from "react";
import { ArrowUpRight, CircleArrowUp, RefreshCw } from "lucide-react";

import { cn } from "../lib/cn";
import { message } from "../lib/dictation";
import { isNativeDesktop } from "../lib/native";
import {
  checkForUpdate,
  installUpdate,
  openReleases,
  RELEASES_URL,
  restartToUpdate,
  setAutomaticUpdateChecks,
  updateProgress,
  useUpdateStatus,
  type UpdateStatus,
} from "../lib/updates";
import { Button, Card, InlineNotice, PageHeader } from "./ui";

function when(ms: number) {
  return new Date(ms).toLocaleString([], { dateStyle: "medium", timeStyle: "short" });
}

function summary(status: UpdateStatus) {
  const progress = updateProgress(status);
  switch (status.phase) {
    case "checking":
      return "Checking for updates…";
    case "upToDate":
      return status.checkedAt
        ? `You're up to date. Checked ${when(status.checkedAt)}.`
        : "You're up to date.";
    case "available":
      return `Version ${status.version} is ready to install.`;
    case "downloading":
      return progress === null
        ? `Downloading version ${status.version}…`
        : `Downloading version ${status.version}… ${progress}%`;
    case "installing":
      return "Installing…";
    case "installed":
      return "The update is installed. Restart Vyrra Desktop to use it.";
    case "restarting":
      return "Restarting…";
    default:
      return status.checkedAt ? `Last checked ${when(status.checkedAt)}.` : "Not checked yet.";
  }
}

function Switch({
  checked,
  label,
  onChange,
}: {
  checked: boolean;
  label: string;
  onChange: (checked: boolean) => void;
}) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      aria-label={label}
      onClick={() => onChange(!checked)}
      className={cn(
        "relative h-7 w-12 shrink-0 rounded-full border transition-colors focus-visible:outline-3 focus-visible:outline-offset-2 focus-visible:outline-focus",
        checked ? "border-accent bg-accent" : "border-line-strong bg-surface-strong",
      )}
    >
      <span
        aria-hidden="true"
        className={cn(
          "absolute top-1 size-[1.12rem] rounded-full bg-surface-raised shadow-sm transition-[left]",
          checked ? "left-[1.55rem]" : "left-1",
        )}
      />
    </button>
  );
}

function Row({
  icon,
  title,
  description,
  trailing,
}: {
  icon: ReactNode;
  title: string;
  description: string;
  trailing: ReactNode;
}) {
  return (
    <div className="flex flex-col gap-4 py-5 sm:flex-row sm:items-center sm:justify-between">
      <div className="flex items-start gap-3.5">
        <span className="grid size-9 shrink-0 place-items-center rounded-xl bg-surface-strong text-ink-soft">
          {icon}
        </span>
        <div>
          <h3 className="text-sm font-semibold text-ink">{title}</h3>
          <p className="mt-1 max-w-2xl text-xs leading-5 text-ink-soft" aria-live="polite">
            {description}
          </p>
        </div>
      </div>
      <div className="shrink-0 sm:pl-4">{trailing}</div>
    </div>
  );
}

function UpdateAction({
  status,
  run,
}: {
  status: UpdateStatus;
  run: (action: () => Promise<unknown>) => void;
}) {
  switch (status.phase) {
    case "available":
      return <Button onClick={() => run(installUpdate)}>Update and restart</Button>;
    case "installed":
      return <Button onClick={() => run(restartToUpdate)}>Restart now</Button>;
    case "downloading":
    case "installing":
    case "restarting":
      return <Button disabled>Updating…</Button>;
    default:
      return (
        <Button
          variant="secondary"
          disabled={status.phase === "checking"}
          onClick={() => run(checkForUpdate)}
        >
          {status.phase === "checking" ? "Checking…" : "Check now"}
        </Button>
      );
  }
}

function ReleasesOnly({ current }: { current: string | null }) {
  const native = isNativeDesktop();
  return (
    <Card className="space-y-4 p-5">
      <div>
        <h2 className="text-sm font-semibold text-ink">
          {current ? `Vyrra Desktop ${current}` : "Vyrra Desktop"}
        </h2>
        <p className="mt-1 max-w-2xl text-sm leading-6 text-ink-soft">
          One-click updates are available on Macs with Apple silicon. On this computer, download new
          versions from the Releases page.
        </p>
      </div>
      {native ? (
        <Button variant="secondary" className="gap-2" onClick={() => void openReleases()}>
          Open Releases
          <ArrowUpRight size={15} aria-hidden="true" />
        </Button>
      ) : (
        <a
          href={RELEASES_URL}
          target="_blank"
          rel="noreferrer"
          className="inline-flex items-center gap-2 text-sm font-medium text-accent underline-offset-4 hover:underline"
        >
          Open Releases
          <ArrowUpRight size={15} aria-hidden="true" />
        </a>
      )}
    </Card>
  );
}

export function UpdateSettings() {
  const status = useUpdateStatus();
  const [failure, setFailure] = useState("");
  const run = (action: () => Promise<unknown>) => {
    setFailure("");
    action().catch((error: unknown) => setFailure(message(error)));
  };

  if (!status?.supported) {
    return (
      <div className="space-y-9">
        <PageHeader title="Updates" />
        <ReleasesOnly current={status?.current ?? null} />
      </div>
    );
  }

  const progress = updateProgress(status);
  const error = failure || status.error;

  return (
    <div className="space-y-9">
      <PageHeader title="Updates" />

      <section aria-labelledby="updates-heading" className="space-y-4">
        <h2 id="updates-heading" className="sr-only">
          App updates
        </h2>
        <Card className="divide-y divide-line px-5">
          <div>
            <Row
              icon={<CircleArrowUp size={16} aria-hidden="true" />}
              title={`Vyrra Desktop ${status.current}`}
              description={summary(status)}
              trailing={<UpdateAction status={status} run={run} />}
            />
            {(status.phase === "downloading" || status.phase === "installing") && (
              <div
                role="progressbar"
                aria-label="Update download"
                aria-valuemin={0}
                aria-valuemax={100}
                aria-valuenow={progress ?? undefined}
                className="mb-5 h-1.5 overflow-hidden rounded-full bg-surface-strong"
              >
                <div
                  className="h-full rounded-full bg-accent transition-[width]"
                  style={{ width: `${status.phase === "installing" ? 100 : (progress ?? 4)}%` }}
                />
              </div>
            )}
            {status.notes && (status.phase === "available" || status.phase === "downloading") && (
              <div className="mb-5 rounded-card bg-canvas-subtle p-4">
                <p className="text-xs font-semibold uppercase tracking-[0.12em] text-ink-faint">
                  What's new in {status.version}
                </p>
                <p className="mt-2 whitespace-pre-line text-sm leading-6 text-ink-soft">
                  {status.notes}
                </p>
              </div>
            )}
          </div>
          <Row
            icon={<RefreshCw size={16} aria-hidden="true" />}
            title="Check for updates automatically"
            description="About twice a day, Vyrra asks GitHub whether a newer version exists. The request carries no account, notes or audio, and nothing installs until you click Update."
            trailing={
              <Switch
                checked={status.auto}
                label="Check for updates automatically"
                onChange={(auto) => run(() => setAutomaticUpdateChecks(auto))}
              />
            }
          />
        </Card>
        {error && (
          <InlineNotice
            tone="warning"
            title={
              status.phase === "installed"
                ? "Restart later"
                : status.phase === "available"
                  ? "Update didn't finish"
                  : "Couldn't check for updates"
            }
          >
            {error}
          </InlineNotice>
        )}
      </section>
    </div>
  );
}
