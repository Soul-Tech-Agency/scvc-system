import { render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";

import { TaskSituationBadge } from "./task-badges";

describe("TaskSituationBadge (AC-3)", () => {
  it.each([
    ["due_today", null, "Vence hoje"],
    ["on_schedule", null, "Em dia"],
    ["late", 1, "Com atraso · 1 dia"],
    ["overdue", 3, "Atrasada · 3 dias"],
    ["on_time", null, "No prazo"],
  ] as const)("shows %s as %s", (situation, daysLate, text) => {
    render(<TaskSituationBadge situation={situation} daysLate={daysLate} />);
    expect(screen.getByText(text)).toBeInTheDocument();
  });

  it("shows nothing for a canceled task or one with no deadline", () => {
    const { container } = render(<TaskSituationBadge situation={null} daysLate={null} />);
    expect(container).toBeEmptyDOMElement();
  });
});
