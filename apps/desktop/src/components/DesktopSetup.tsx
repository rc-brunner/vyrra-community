import { useEffect, useRef, useState, type ReactNode } from "react";
import { invoke } from "@tauri-apps/api/core";
import { ArrowRight, Check, Download, FolderOpen, Mic } from "lucide-react";

import { installModel, message, useDictation } from "../lib/dictation";
import { openPrivacySettings } from "../lib/meetings";
import { formatSize, modelAction, speechModels } from "../lib/models";
import { isNativeDesktop } from "../lib/native";
import { BrandMark } from "./BrandMark";
import { Button, Card } from "./ui";

const baseModel = speechModels.find((model) => model.id === "base")!;

function SetupScreen({ title, children }: { title: string; children: ReactNode }) {
  const heading = useRef<HTMLHeadingElement>(null);

  useEffect(() => {
    document.title = "Setup · Vyrra Desktop";
    heading.current?.focus({ preventScroll: true });
  }, [title]);

  return (
    <main className="grid min-h-dvh place-items-center bg-canvas p-6 text-ink">
      <Card className="w-full max-w-lg space-y-6 p-7 sm:p-9">
        <BrandMark />
        <h1 ref={heading} tabIndex={-1} className="vyrra-page-title text-balance">
          {title}
        </h1>
        {children}
      </Card>
    </main>
  );
}

function SetupWizard({ onComplete }: { onComplete: () => void }) {
  const state = useDictation();
  const [step, setStep] = useState<"model" | "microphone">("model");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [microphoneReady, setMicrophoneReady] = useState(false);
  const [offeredSettings, setOfferedSettings] = useState(false);
  const installing = state.model === "installing";
  const checking = state.model === "checking";

  async function run(action: () => Promise<void>) {
    setBusy(true);
    setError("");
    try {
      await action();
    } catch (err) {
      setError(message(err));
    } finally {
      setBusy(false);
    }
  }

  function complete() {
    void run(async () => {
      await invoke("first_run_complete");
      onComplete();
    });
  }

  function allowMicrophone() {
    void run(async () => {
      setOfferedSettings(true);
      await invoke("first_run_microphone");
      setMicrophoneReady(true);
    });
  }

  const modelStep = step === "model";
  return (
    <SetupScreen title={modelStep ? "Set up speech" : "Enable your microphone"}>
      <p className="text-sm leading-6 text-ink-soft">
        {modelStep
          ? "Vyrra uses a speech model on your Mac. Once it’s installed, dictation works offline."
          : "Allow microphone access for dictation. You start and stop recording in Vyrra."}
      </p>

      {modelStep ? (
        <div className="space-y-4">
          <div className="rounded-control border border-line bg-canvas-subtle p-4">
            <p className="font-semibold">Whisper Base</p>
            <p className="mt-1 text-sm text-ink-soft">Multilingual · {formatSize(baseModel.bytes)}</p>
          </div>
          <p role="status" className="text-sm text-ink-soft">
            {checking && !state.error && "Checking the local speech model…"}
            {installing && "Installing and verifying the speech model…"}
            {state.model === "ready" && (
              <>
                <Check size={15} className="mr-1 inline" aria-hidden="true" />
                Speech model ready.
              </>
            )}
          </p>
          <div className="flex flex-wrap gap-2">
            {state.model === "ready" ? (
              <Button
                disabled={busy}
                onClick={() => {
                  setError("");
                  setStep("microphone");
                }}
              >
                Continue <ArrowRight size={16} aria-hidden="true" />
              </Button>
            ) : installing ? (
              <Button
                variant="secondary"
                onClick={() => {
                  void modelAction("base", "cancel").catch((err: unknown) => {
                    setError(message(err));
                  });
                }}
              >
                Cancel setup
              </Button>
            ) : (
              <>
                <Button
                  disabled={busy || (checking && !state.error)}
                  onClick={() => void run(() => installModel(false))}
                >
                  <Download size={16} aria-hidden="true" /> Download speech model
                </Button>
                <Button
                  variant="secondary"
                  disabled={busy || (checking && !state.error)}
                  onClick={() => void run(() => installModel(true))}
                >
                  <FolderOpen size={16} aria-hidden="true" /> Choose local model
                </Button>
              </>
            )}
          </div>
        </div>
      ) : (
        <div className="space-y-4">
          {microphoneReady && (
            <p role="status" className="text-sm text-ink-soft">
              <Check size={15} className="mr-1 inline" aria-hidden="true" />
              Microphone access is on.
            </p>
          )}
          <div className="flex flex-wrap gap-2">
            {microphoneReady ? (
              <Button onClick={complete} disabled={busy}>
                Open Vyrra <ArrowRight size={16} aria-hidden="true" />
              </Button>
            ) : (
              <Button disabled={busy} onClick={allowMicrophone}>
                <Mic size={16} aria-hidden="true" />
                {offeredSettings ? "Check permission" : "Allow microphone"}
              </Button>
            )}
            {!microphoneReady && offeredSettings && !busy && (
              <Button variant="secondary" onClick={() => void run(() => openPrivacySettings("microphone"))}>
                Open System Settings
              </Button>
            )}
          </div>
        </div>
      )}
      {(error || (modelStep && state.error)) && (
        <p role="alert" className="text-sm text-danger">{error || state.error}</p>
      )}
      {!microphoneReady && (
        <Button
          variant="quiet"
          className="-ml-2"
          onClick={complete}
          disabled={busy || installing}
        >
          Set up later
        </Button>
      )}
    </SetupScreen>
  );
}

type SetupStatus = "checking" | "required" | "complete" | "error";

export function DesktopSetup({ children }: { children: ReactNode }) {
  const [status, setStatus] = useState<SetupStatus>(() => isNativeDesktop() ? "checking" : "complete");

  useEffect(() => {
    if (status !== "checking") return;
    let active = true;
    void invoke<boolean>("first_run_required").then(
      (required) => {
        if (active) setStatus(required ? "required" : "complete");
      },
      () => {
        if (active) setStatus("error");
      },
    );
    return () => {
      active = false;
    };
  }, [status]);

  if (status === "complete") return children;
  if (status === "required") return <SetupWizard onComplete={() => setStatus("complete")} />;
  return (
    <SetupScreen title="Vyrra setup">
      {status === "checking" ? (
        <p role="status" className="text-sm text-ink-soft">Checking setup…</p>
      ) : (
        <>
          <p role="alert" className="text-sm text-danger">Vyrra could not check setup on this Mac.</p>
          <div className="flex gap-2">
            <Button onClick={() => setStatus("checking")}>Try again</Button>
            <Button variant="secondary" onClick={() => setStatus("complete")}>Open Vyrra</Button>
          </div>
        </>
      )}
    </SetupScreen>
  );
}
