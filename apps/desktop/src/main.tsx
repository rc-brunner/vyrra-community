import { StrictMode } from "react";
import { createRoot } from "react-dom/client";

import { NotePanel } from "./components/NotePanel";
import { RecordingIndicator } from "./components/RecordingIndicator";
import { MeetingIndicator } from "./pages/MeetingsPage";
import { App } from "./App";
import "./styles.css";

const rootElement = document.getElementById("root");

if (!rootElement) {
  throw new Error("Application root is missing");
}

const hash = window.location.hash;
// The floating pills and the floating notes are smaller than the app's minimum page width; let them fit their windows.
const panel = hash.startsWith("#/note-panel/");
if (hash === "#/recording-indicator" || hash === "#/meeting-indicator") document.documentElement.dataset.surface = "pill";
else if (panel) document.documentElement.dataset.surface = "panel";

createRoot(rootElement).render(
  <StrictMode>
    {hash === "#/recording-indicator" ? (
      <RecordingIndicator />
    ) : hash === "#/meeting-indicator" ? (
      <MeetingIndicator />
    ) : panel ? (
      <NotePanel />
    ) : (
      <App />
    )}
  </StrictMode>,
);
