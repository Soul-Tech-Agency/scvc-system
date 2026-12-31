import { render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";

import { aRoutineRun, concludedRun } from "../test/factories";
import { RunStatusBadge, TaskSituationBadge } from "./task-badges";

describe("RunStatusBadge (AC-27)", () => {
  const run = aRoutineRun();

  it.each([
    ["today's run, not concluded", run, "Pendente"],
    ["a past run, not concluded", { ...run, not_done: true }, "Não feita"],
    ["a run concluded on its day", concludedRun(run, []), "Feita"],
    ["a run concluded the next day", concludedRun(run, [], { late: true, concluded_at: "2026-10-19T01:30:00Z" }), "Feita em 18/10/2026 (atrasada)"],
  ])("shows %s", (_name, shown, text) => {
    render(<RunStatusBadge run={shown} />);
    expect(screen.getByText(text)).toBeInTheDocument();
  });
});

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
