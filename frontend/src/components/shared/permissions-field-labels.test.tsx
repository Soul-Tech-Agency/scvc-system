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

  it("names the payroll totals apart from Folha and says what they can reveal", () => {
    renderWithProviders(
      <PermissionsField catalog={["payroll:read", "payroll_summary:read"]} value={[]} onChange={vi.fn()} />,
    );

    expect(screen.getByRole("checkbox", { name: "Ver Folha" })).toBeInTheDocument();
    expect(screen.getByRole("checkbox", { name: "Ver Custos de pessoal (totais)" })).toHaveAccessibleDescription(
      "Numa empresa pequena, o total pode ser o salário de uma pessoa.",
    );
  });

  it("says under Aplicações nos talhões what Criar and Remover do", () => {
    renderWithProviders(<PermissionsField catalog={["field_application:delete"]} value={[]} onChange={vi.fn()} />);

    expect(screen.getByRole("checkbox", { name: "Remover Aplicações nos talhões" })).toHaveAccessibleDescription(
      "Remover cancela a aplicação. Criar também lança de novo no estoque.",
    );
  });

  it("draws no row for the bank statement, which only an owner gives and a key never has", () => {
    renderWithProviders(
      <PermissionsField
        catalog={["account:read", "bank_statement:create", "bank_statement:reconcile"]}
        value={[]}
        onChange={vi.fn()}
      />,
    );

    expect(screen.getByRole("checkbox", { name: "Ver Contas e caixa" })).toBeInTheDocument();
    expect(screen.queryByText(/bank_statement/)).not.toBeInTheDocument();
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
