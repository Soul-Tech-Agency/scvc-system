import { screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";

import { renderWithProviders } from "@/test/render";

import { PermissionsField } from "./permissions-field";

const FINANCE_REPORT_HINT =
  "Inclui o fechamento de safra e, no Dashboard, os cartões que usam os relatórios. Pelo assistente, inclui também os totais das categorias da folha (salários e encargos). O que cada funcionário recebe só aparece com a permissão Folha.";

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
