import { screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";

import { renderWithProviders } from "@/test/render";

import { PermissionsField } from "./permissions-field";

const FINANCE_REPORT_HINT =
  "Inclui o fechamento de safra e os cards do dashboard que usam esses números. Pelo assistente, inclui também os totais das categorias da folha (salários e encargos). Quem vê Contas a pagar vê ali o salário de cada funcionário.";

describe("PermissionsField labels from the catalogue", () => {
  it("says under Relatórios financeiros what it reveals of the payroll", () => {
    renderWithProviders(<PermissionsField catalog={["finance_report:read"]} value={[]} onChange={vi.fn()} />);

    expect(screen.getByText(FINANCE_REPORT_HINT)).toBeInTheDocument();
    expect(screen.getByRole("checkbox", { name: "Ver Relatórios financeiros" })).toHaveAccessibleDescription(
      FINANCE_REPORT_HINT,
    );
  });

  it("names the import-only permission apart from issuing notes", () => {
    renderWithProviders(
      <PermissionsField catalog={["invoice:create", "invoice_import:create"]} value={[]} onChange={vi.fn()} />,
    );

    expect(screen.getByRole("checkbox", { name: "Criar Notas fiscais" })).toBeInTheDocument();
    expect(
      screen.getByRole("checkbox", { name: "Criar Notas fiscais: importar notas recebidas" }),
    ).toBeInTheDocument();
  });
});
