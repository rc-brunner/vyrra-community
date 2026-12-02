import { useState } from "react";
import { LoaderCircle, Volume2 } from "lucide-react";
import { Button } from "./ui";
import { message } from "../lib/dictation";
import { openPrivacySettings, repairSystemAudio } from "../lib/meetings";

/**
 * One button that has macOS ask for system audio again, followed by the two steps only the user
 * can take. `live` is set while notes are being taken, because restarting Vyrra ends them.
 */
export function SystemAudioFix({ live = false }: { live?: boolean }) {
  const [phase, setPhase] = useState<"idle" | "busy" | "asked">("idle");
  const [error, setError] = useState("");
  if (phase === "asked")
    return (
      <div className="mt-2 space-y-1.5 text-sm leading-5 text-ink" role="status">
        <p className="font-semibold">Two steps left, in System Settings:</p>
        <ol className="list-decimal space-y-1 pl-5">
          <li>
            Turn on Vyrra Desktop in the first list, Screen &amp; System Audio Recording. If it isn’t there, click +
            below that list and choose Vyrra Desktop from Applications.
          </li>
          <li>
            Choose Quit &amp; Reopen when macOS asks. If it doesn’t ask, quit Vyrra and open it again.
            {live && " These notes end when Vyrra restarts. What’s been transcribed so far is kept."}
          </li>
        </ol>
        <button
          type="button"
          className="font-semibold underline underline-offset-4"
          onClick={() => void openPrivacySettings("screen").catch(() => {})}
        >
          Open System Settings again
        </button>
      </div>
    );
  return (
    <div className="mt-2 space-y-2">
      <Button
        variant="secondary"
        disabled={phase === "busy"}
        onClick={() => {
          setPhase("busy");
          setError("");
          repairSystemAudio()
            .then(() => setPhase("asked"))
            .catch((e: unknown) => {
              setError(message(e));
              setPhase("idle");
            });
        }}
      >
        {phase === "busy" ? <LoaderCircle size={15} className="animate-spin" /> : <Volume2 size={15} />}
        Turn on system audio
      </Button>
      {error && (
        <p role="alert" className="text-sm text-ink-soft">
          {error}
        </p>
      )}
    </div>
  );
}
