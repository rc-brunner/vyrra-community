import { useState } from "react";
import { LoaderCircle } from "lucide-react";
import { message } from "../lib/dictation";
import { openPrivacySettings, repairSystemAudio } from "../lib/meetings";

/**
 * A link that has macOS ask for system audio again, then one line with the two steps only the user
 * can take. It sits inside a quiet warning line, so it renders inline. `live` is set while notes
 * are being taken, because restarting Vyrra ends them.
 */
export function SystemAudioFix({ live = false }: { live?: boolean }) {
  const [phase, setPhase] = useState<"idle" | "busy" | "asked">("idle");
  const [error, setError] = useState("");
  if (phase === "asked")
    return (
      <>
        <span role="status">
          In System Settings, turn on Vyrra Desktop, then choose Quit &amp; Reopen. Not listed? Add it with +. Audio
          only, never the screen.
          {live && " These notes end when Vyrra restarts."}
        </span>
        <button type="button" className="quiet-link" onClick={() => void openPrivacySettings("screen").catch(() => {})}>
          Open Settings
        </button>
      </>
    );
  return (
    <>
      <button
        type="button"
        className="quiet-link"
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
        {phase === "busy" && <LoaderCircle size={12} className="animate-spin" aria-hidden="true" />}
        Turn on system audio
      </button>
      {error && <span role="alert">{error}</span>}
    </>
  );
}
