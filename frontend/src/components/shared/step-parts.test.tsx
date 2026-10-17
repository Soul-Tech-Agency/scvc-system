import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { LabeledValue } from "./labeled-value";
import { StepActions } from "./step-actions";
import { StepProgress, type StepProgressItem } from "./step-progress";
import { StepReview } from "./step-review";

const items: StepProgressItem[] = [
  { id: "a", name: "A compra", state: "done" },
  { id: "b", name: "Itens", state: "error" },
  { id: "c", name: "O pagamento", state: "current" },
  { id: "d", name: "Conferir", state: "todo" },
];

describe("StepProgress", () => {
  it("says the step in words and names each step with its state", () => {
    render(<StepProgress items={items} current={2} onSelect={vi.fn()} />);

    expect(screen.getByText("Etapa 3 de 4")).toBeInTheDocument();
    const nav = screen.getByRole("navigation", { name: "Etapas" });
    expect(within(nav).getByRole("button", { name: "A compra, etapa 1 de 4, concluída" })).toBeInTheDocument();
    expect(within(nav).getByRole("button", { name: "Itens, etapa 2 de 4, com erro" })).toBeInTheDocument();
    expect(within(nav).getByText("O pagamento").closest("[aria-current]")).toHaveAttribute("aria-current", "step");
    expect(within(nav).getByText("Conferir").closest("button")).toBeNull();
    expect(screen.getByRole("progressbar", { hidden: true })).toHaveAttribute("aria-hidden", "true");
  });

  it("goes back to a reached step", async () => {
    const onSelect = vi.fn();
    render(<StepProgress items={items} current={2} onSelect={onSelect} />);

    await userEvent.click(screen.getByRole("button", { name: "Itens, etapa 2 de 4, com erro" }));

    expect(onSelect).toHaveBeenCalledWith(1);
  });

  it("has no progress with one step left, keeping the action", () => {
    render(
      <StepProgress
        items={[{ id: "a", name: "A pessoa", state: "current" }]}
        current={0}
        action={<button type="button">Cancelar</button>}
      />,
    );

    expect(screen.queryByText(/Etapa/)).not.toBeInTheDocument();
    expect(screen.queryByRole("navigation")).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Cancelar" })).toBeInTheDocument();
  });
});

describe("StepActions", () => {
  it("shows Voltar and the primary button, and the pending label while it saves", () => {
    const { rerender } = render(<StepActions submitLabel="Continuar" onBack={vi.fn()} />);

    expect(screen.getByRole("button", { name: "Voltar" })).toHaveAttribute("type", "button");
    expect(screen.getByRole("button", { name: "Continuar" })).toHaveAttribute("type", "submit");

    rerender(<StepActions submitLabel="Registrar compra" pendingLabel="Registrando…" pending />);

    expect(screen.queryByRole("button", { name: "Voltar" })).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Registrando…" })).toBeDisabled();
  });
});

describe("StepReview", () => {
  it("groups the answers by step with their edit buttons and the consequence", async () => {
    const onEdit = vi.fn();
    render(
      <StepReview
        groups={[
          { id: "a", name: "A compra", content: <LabeledValue label="Fornecedor" value="Posto Boa Estrada" />, onEdit },
          { id: "b", name: "Itens", content: <LabeledValue label="Nota" value={null} /> },
        ]}
        consequence="Ao registrar, a conta a pagar é criada."
      />,
    );

    expect(screen.getAllByRole("heading", { level: 3 }).map((item) => item.textContent)).toEqual([
      "A compra",
      "Itens",
    ]);
    expect(screen.getByText("não informado")).toBeInTheDocument();
    expect(screen.getByRole("status")).toHaveTextContent("Ao registrar, a conta a pagar é criada.");

    await userEvent.click(screen.getByRole("button", { name: "Editar etapa A compra" }));

    expect(onEdit).toHaveBeenCalledTimes(1);
    expect(screen.getAllByRole("button")).toHaveLength(1);
  });
});
