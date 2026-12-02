import { render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { NoteText } from "./NoteText";

describe("generated meeting notes", () => {
  it("renders headings, bullets and tasks as text, never as HTML", () => {
    const { container } = render(
      <NoteText text={'## Action items\n- [ ] **Sam**: send the deck\n- [x] Book room\n<img src="x" onerror="alert(1)">'} />,
    );
    expect(screen.getByRole("heading", { name: "Action items" })).toBeInTheDocument();
    expect(screen.getByText("Sam").tagName).toBe("STRONG");
    expect(screen.getByLabelText("To do")).toBeInTheDocument();
    expect(screen.getByLabelText("Done")).toBeInTheDocument();
    expect(container.querySelector("img")).toBeNull();
    expect(screen.getByText('<img src="x" onerror="alert(1)">')).toBeInTheDocument();
  });
});
