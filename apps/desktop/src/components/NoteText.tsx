import { Fragment, type ReactNode } from "react";
import { Square, SquareCheck } from "lucide-react";
import { noteBlocks, type NoteBlock } from "../lib/meetings";

function inline(text: string): ReactNode[] {
  return text.split(/(\*\*[^*]+\*\*)/g).map((part, i) =>
    part.length > 4 && part.startsWith("**") && part.endsWith("**") ? (
      <strong key={i} className="font-semibold text-ink">
        {part.slice(2, -2)}
      </strong>
    ) : (
      <Fragment key={i}>{part}</Fragment>
    ),
  );
}

/** Renders generated notes from a small Markdown subset as React elements, never as HTML. */
export function NoteText({ text }: { text: string }) {
  const groups: (NoteBlock | NoteBlock[])[] = [];
  for (const block of noteBlocks(text)) {
    const last = groups.at(-1);
    if (block.kind === "item" && Array.isArray(last)) last.push(block);
    else groups.push(block.kind === "item" ? [block] : block);
  }
  return (
    <div className="note-text">
      {groups.map((group, i) => {
        if (Array.isArray(group))
          return (
            <ul key={i}>
              {group.map((item, j) =>
                item.kind === "item" ? (
                  <li key={j} data-depth={item.depth} data-task={item.checked !== null}>
                    {item.checked !== null &&
                      (item.checked ? (
                        <SquareCheck size={15} aria-label="Done" />
                      ) : (
                        <Square size={15} aria-label="To do" />
                      ))}
                    <span>{inline(item.text)}</span>
                  </li>
                ) : null,
              )}
            </ul>
          );
        return group.kind === "heading" ? (
          <h3 key={i}>{inline(group.text)}</h3>
        ) : (
          <p key={i}>{inline(group.text)}</p>
        );
      })}
    </div>
  );
}
