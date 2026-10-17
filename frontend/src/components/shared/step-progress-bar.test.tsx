import { render, screen, within } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";

import { StepActions } from "./step-actions";
import { StepProgress, type StepProgressItem } from "./step-progress";

const items: StepProgressItem[] = [
  { id: "a", name: "A compra", state: "done" },
  { id: "b", name: "Itens", state: "done" },
  { id: "c", name: "O pagamento", state: "current" },
  { id: "d", name: "Conferir", state: "todo" },
];

function bar() {
  return screen.getByRole("progressbar", { hidden: true });
}

describe("StepProgress, the bar of the phone and the list of the desktop", () => {
  it("fills the bar to the step over the total, as decoration the text already says", () => {
    render(<StepProgress items={items} current={2} />);

    expect(bar()).toHaveAttribute("aria-hidden", "true");
    expect(bar()).not.toHaveAccessibleName();
    const indicator = bar().querySelector('[data-slot="progress-indicator"]');
    expect(indicator).toHaveStyle({ transform: "translateX(-25%)" });
    expect(screen.getByText("Etapa 3 de 4")).toBeInTheDocument();
  });

  it.each([
    [0, "translateX(-75%)"],
    [1, "translateX(-50%)"],
    [3, "translateX(-0%)"],
  ])("fills the bar of step %i as %s", (current, transform) => {
    render(<StepProgress items={items} current={current} />);

    expect(bar().querySelector('[data-slot="progress-indicator"]')).toHaveStyle({ transform });
  });

  it("does not animate the bar between steps, with or without reduced motion", () => {
    render(<StepProgress items={items} current={1} />);

    const indicator = bar().querySelector('[data-slot="progress-indicator"]');
    expect(indicator?.className).not.toMatch(/\btransition/);
  });

  it("draws the list from 768 px up and the bar below it, so nothing scrolls sideways at 360 px", () => {
    render(<StepProgress items={items} current={2} />);

    const nav = screen.getByRole("navigation", { name: "Etapas" });
    expect(nav.className).toMatch(/\bhidden\b/);
    expect(nav.className).toMatch(/md:block/);
    expect(bar().className).toMatch(/md:hidden/);
    expect(nav.querySelector("ol")?.className).toMatch(/flex-wrap/);
  });

  it("marks the current step with aria-current and no other", () => {
    render(<StepProgress items={items} current={2} onSelect={vi.fn()} />);

    const nav = screen.getByRole("navigation", { name: "Etapas" });
    expect(nav.querySelectorAll('[aria-current="step"]')).toHaveLength(1);
    expect(within(nav).getAllByRole("listitem")).toHaveLength(4);
  });

  it("reads a done step, a step with an error, the current, and one not reached by words, not by color", () => {
    render(
      <StepProgress
        items={[
          { id: "a", name: "A compra", state: "done" },
          { id: "b", name: "Itens", state: "error" },
          { id: "c", name: "O pagamento", state: "current" },
          { id: "d", name: "Conferir", state: "todo" },
        ]}
        current={2}
        onSelect={vi.fn()}
      />,
    );

    const entries = within(screen.getByRole("navigation", { name: "Etapas" })).getAllByRole("listitem");
    expect(entries[0]).toHaveTextContent("A compra, etapa 1 de 4, concluída");
    expect(entries[1]).toHaveTextContent("Itens, etapa 2 de 4, com erro");
    expect(entries[2]).toHaveTextContent("O pagamento, etapa 3 de 4, atual");
    expect(entries[3]).toHaveTextContent("Conferir, etapa 4 de 4, ainda não preenchida");
    expect(within(entries[1]).getByRole("button")).toHaveAccessibleName("Itens, etapa 2 de 4, com erro");
  });

  it("does not make a step that is not reached yet a button, and not the current one either", () => {
    render(<StepProgress items={items} current={2} onSelect={vi.fn()} />);

    const nav = screen.getByRole("navigation", { name: "Etapas" });
    expect(within(nav).getAllByRole("button").map((item) => item.textContent)).toEqual([
      "A compra, etapa 1 de 4, concluída",
      "Itens, etapa 2 de 4, concluída",
    ]);
  });

  it("has no buttons in the list when nothing can be chosen, as while the form saves", () => {
    render(<StepProgress items={items} current={2} />);

    expect(within(screen.getByRole("navigation", { name: "Etapas" })).queryByRole("button")).toBeNull();
  });

  it("keeps the step buttons at least 32 px high, and Cancelar at 44 on a phone", () => {
    render(
      <StepProgress
        items={items}
        current={2}
        onSelect={vi.fn()}
        action={<button type="button">Cancelar</button>}
      />,
    );

    const nav = screen.getByRole("navigation", { name: "Etapas" });
    for (const item of within(nav).getAllByRole("button")) expect(item.className).toMatch(/min-h-8/);
    expect(screen.getByRole("button", { name: "Cancelar" }).parentElement?.className).toMatch(/min-h-11/);
  });
});

describe("StepActions, the bar of the step", () => {
  it("never has more than two buttons, with the other saving verb kept on a desktop and hidden on a phone", () => {
    render(
      <StepActions
        submitLabel="Registrar compra"
        onBack={vi.fn()}
        secondary={<button type="button">Registrar e adicionar outra</button>}
      />,
    );

    const buttons = screen.getAllByRole("button").map((item) => item.textContent);
    expect(buttons).toEqual(["Voltar", "Registrar e adicionar outra", "Registrar compra"]);
    expect(screen.getByRole("button", { name: "Registrar e adicionar outra" }).parentElement?.className).toMatch(
      /max-md:hidden/,
    );
  });

  it("is sticky on a phone, with the safe-area inset, and right-aligned on a desktop", () => {
    const { container } = render(<StepActions submitLabel="Continuar" />);

    const bar = container.firstElementChild as HTMLElement;
    expect(bar.className).toMatch(/max-md:sticky/);
    expect(bar.className).toMatch(/max-md:bottom-0/);
    expect(bar.className).toMatch(/safe-area-inset-bottom/);
    expect(bar.className).toMatch(/md:justify-end/);
  });

  it("makes the first step's Continuar the whole width of a phone, and two buttons share it", () => {
    const { rerender } = render(<StepActions submitLabel="Continuar" />);
    expect(screen.getByRole("button", { name: "Continuar" }).className).toMatch(/max-md:flex-1/);

    rerender(<StepActions submitLabel="Continuar" onBack={vi.fn()} />);
    expect(screen.getByRole("button", { name: "Voltar" }).className).toMatch(/max-md:flex-1/);
    expect(screen.getByRole("button", { name: "Continuar" }).className).toMatch(/max-md:flex-1/);
  });
});
