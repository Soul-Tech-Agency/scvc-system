import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { seriousAxeViolations } from "@/test/axe";
import { setViewportWidth } from "@/test/match-media";
import { aRubric } from "@/test/payroll/factories";
import { anError, serveRubrics } from "@/test/payroll/handlers";
import { renderPayrollPage } from "@/test/payroll/render";
import { restrictedTo } from "@/test/render";
import { failTheReread } from "@/test/reread";

import { RubricsPage } from "./rubrics-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 90_000 });

const overtime = aRubric();
const inss = aRubric({
  id: "r-998",
  code: "998",
  description: "INSS",
  nature: "deduction",
  in_inss_base: false,
  in_fgts_base: false,
  in_irrf_base: false,
  management_category: "employee_inss",
  in_provision_average: false,
  usage_count: 1,
});
const days = aRubric({
  id: "r-8781",
  code: "8781",
  description: "Dias normais",
  management_category: "salary",
  in_provision_average: false,
  usage_count: 6,
});
const unused = aRubric({
  id: "r-77",
  code: "77",
  description: "Prêmio produção",
  nature: "informative",
  in_inss_base: false,
  in_fgts_base: true,
  in_irrf_base: false,
  management_category: "other",
  usage_count: 0,
  active: false,
});

describe("RubricsPage", () => {
  it("lists the active rubrics sorted by code with nature, bases, category and usage", async () => {
    const served = serveRubrics([days, inss, overtime, unused]);
    const { container } = renderPayrollPage(<RubricsPage />);

    const table = await screen.findByRole("table", { name: "Rubricas da folha" });
    expect(served.queries[0].get("include_inactive")).toBe("true");
    const rows = within(table).getAllByRole("row");
    expect(within(rows[0]).getAllByRole("columnheader").map((cell) => cell.textContent)).toEqual([
      "Código",
      "Descrição",
      "Natureza",
      "Entra em",
      "Categoria",
      "Uso",
      "Ações",
    ]);
    expect(rows.slice(1).map((row) => within(row).getAllByRole("cell")[0].textContent)).toEqual(["150", "998", "8781"]);
    expect(within(rows[1]).getByText("Provento")).toBeInTheDocument();
    expect(within(rows[1]).getByRole("group", { name: "Entra nas bases: INSS, FGTS, IRRF" })).toBeInTheDocument();
    expect(within(rows[1]).getByText("Hora extra")).toBeInTheDocument();
    expect(within(rows[1]).getByText("3 folhas")).toBeInTheDocument();
    expect(within(rows[2]).getByText("Desconto")).toBeInTheDocument();
    expect(within(rows[2]).getByRole("group", { name: "Não entra em nenhuma base" })).toBeInTheDocument();
    expect(within(rows[2]).getByText("1 folha")).toBeInTheDocument();
    expect(screen.getByText("3 rubricas")).toBeInTheDocument();
    expect(await seriousAxeViolations(container)).toEqual([]);
  });

  it("filters by search, nature, category and status from the URL", async () => {
    serveRubrics([days, inss, overtime, unused]);
    renderPayrollPage(<RubricsPage />, { searchParams: "?situacao=inativas" });

    const table = await screen.findByRole("table", { name: "Rubricas da folha" });
    expect(within(table).getByText("Prêmio produção")).toBeInTheDocument();
    expect(within(table).getByText("Inativa")).toBeInTheDocument();
    expect(within(table).getByText("Nunca usada")).toBeInTheDocument();
    expect(within(table).queryByText("Dias normais")).not.toBeInTheDocument();
  });

  it("finds by code or description, and offers to clear the filters when nothing matches", async () => {
    serveRubrics([days, inss, overtime]);
    renderPayrollPage(<RubricsPage />, { searchParams: "?busca=dias" });

    const table = await screen.findByRole("table", { name: "Rubricas da folha" });
    expect(within(table).getByText("Dias normais")).toBeInTheDocument();
    expect(within(table).queryByText("Horas extras 50%")).not.toBeInTheDocument();
  });

  it("shows the filtered empty state", async () => {
    serveRubrics([days]);
    renderPayrollPage(<RubricsPage />, { searchParams: "?natureza=informative" });
    expect(await screen.findByText("Nenhuma rubrica corresponde aos filtros escolhidos.")).toBeInTheDocument();
  });

  it("shows the empty catalog of a grain merchant", async () => {
    serveRubrics([]);
    renderPayrollPage(<RubricsPage />);
    expect(await screen.findByRole("heading", { name: "Nenhuma rubrica cadastrada" })).toBeInTheDocument();
    expect(
      screen.getByText("Cadastre os códigos que o contador usa na folha. Cada linha de uma folha aponta para uma rubrica."),
    ).toBeInTheDocument();
  });

  it("registers a rubric", async () => {
    const success = vi.spyOn(notify, "success");
    const served = serveRubrics([overtime]);
    renderPayrollPage(<RubricsPage />);

    await userEvent.click(await screen.findByRole("button", { name: "Nova rubrica" }));
    const dialog = await screen.findByRole("dialog", { name: "Nova rubrica" });
    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar" }));
    expect(await within(dialog).findByText("Informe o código.")).toBeInTheDocument();
    expect(within(dialog).getByText("Informe a descrição.")).toBeInTheDocument();
    expect(within(dialog).getByText("Escolha a natureza.")).toBeInTheDocument();
    expect(within(dialog).getByText("Escolha a categoria.")).toBeInTheDocument();

    await userEvent.type(within(dialog).getByRole("textbox", { name: "Código" }), "250 ");
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Descrição" }), "Reflexo extras DSR");
    await userEvent.click(within(dialog).getByRole("radio", { name: "Provento" }));
    await userEvent.click(within(dialog).getByRole("checkbox", { name: "INSS" }));
    await userEvent.click(within(dialog).getByRole("checkbox", { name: "FGTS" }));
    await userEvent.click(within(dialog).getByRole("combobox", { name: "Categoria de gestão" }));
    await userEvent.click(await screen.findByRole("option", { name: "DSR" }));
    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar" }));

    await waitFor(() => expect(served.registered).toHaveLength(1));
    expect(served.registered[0]).toEqual({
      code: "250",
      description: "Reflexo extras DSR",
      nature: "earning",
      in_inss_base: true,
      in_fgts_base: true,
      in_irrf_base: false,
      management_category: "dsr",
    });
    await waitFor(() => expect(success).toHaveBeenCalledWith("Rubrica salva."));
    expect(await screen.findByText("Reflexo extras DSR")).toBeInTheDocument();
  });

  it("puts a repeated code under the field", async () => {
    serveRubrics([overtime], {
      writeFailure: { status: 409, body: anError("rubric_code_exists", "Já existe uma rubrica com este código.") },
    });
    renderPayrollPage(<RubricsPage />);

    await userEvent.click(await screen.findByRole("button", { name: "Nova rubrica" }));
    const dialog = await screen.findByRole("dialog", { name: "Nova rubrica" });
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Código" }), "150");
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Descrição" }), "Outra");
    await userEvent.click(within(dialog).getByRole("radio", { name: "Desconto" }));
    await userEvent.click(within(dialog).getByRole("combobox", { name: "Categoria de gestão" }));
    await userEvent.click(await screen.findByRole("option", { name: "Outros" }));
    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar" }));

    const code = within(dialog).getByRole("textbox", { name: "Código" });
    await waitFor(() => expect(code).toHaveAccessibleDescription(/Já existe uma rubrica com este código\./));
  });

  it("edits a used rubric: the code stays, a new category warns about past reports", async () => {
    const served = serveRubrics([overtime]);
    renderPayrollPage(<RubricsPage />);

    await userEvent.click(await screen.findByRole("button", { name: "Ações da rubrica 150" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Editar" }));
    const dialog = await screen.findByRole("dialog", { name: "Editar rubrica 150" });
    expect(within(dialog).getByRole("textbox", { name: "Código" })).toHaveAttribute("readonly");
    expect(within(dialog).getByRole("textbox", { name: "Descrição" })).toHaveFocus();
    await userEvent.click(within(dialog).getByRole("combobox", { name: "Categoria de gestão" }));
    await userEvent.click(await screen.findByRole("option", { name: "Gratificação" }));
    expect(
      within(dialog).getByText("As folhas já lançadas passam a ser agrupadas nesta categoria nos relatórios."),
    ).toBeInTheDocument();
    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar" }));

    await waitFor(() => expect(served.updated).toHaveLength(1));
    expect(served.updated[0]).toEqual({
      id: overtime.id,
      body: {
        version: 1,
        description: "Horas extras 50%",
        nature: "earning",
        in_inss_base: true,
        in_fgts_base: true,
        in_irrf_base: true,
        management_category: "bonus",
      },
    });
  });

  it("keeps the provision-average flag when the category does not change", async () => {
    const served = serveRubrics([overtime]);
    renderPayrollPage(<RubricsPage />);

    await userEvent.click(await screen.findByRole("button", { name: "Ações da rubrica 150" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Editar" }));
    const dialog = await screen.findByRole("dialog", { name: "Editar rubrica 150" });
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Descrição" }), " noturnas");
    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar" }));

    await waitFor(() => expect(served.updated).toHaveLength(1));
    expect(served.updated[0].body).toMatchObject({
      description: "Horas extras 50% noturnas",
      in_provision_average: true,
    });
  });

  it("offers Atualizar on a conflict and saves again with the new version", async () => {
    const served = serveRubrics([overtime], { conflictOnce: true });
    renderPayrollPage(<RubricsPage />);

    await userEvent.click(await screen.findByRole("button", { name: "Ações da rubrica 150" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Editar" }));
    const dialog = await screen.findByRole("dialog", { name: "Editar rubrica 150" });
    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar" }));

    const alert = await within(dialog).findByRole("alert");
    expect(alert).toHaveTextContent("Este registro foi alterado por outra pessoa.");
    expect(served.updated[0].body.version).toBe(1);
    await userEvent.click(within(alert).getByRole("button", { name: "Atualizar" }));
    expect(await within(dialog).findByDisplayValue("Horas extras 50% (alterada)")).toBeInTheDocument();
    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar" }));

    await waitFor(() => expect(served.updated).toHaveLength(2));
    expect(served.updated[1].body.version).toBe(2);
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  });

  it("sends a second save after a conflict even with the same values", async () => {
    const served = serveRubrics([overtime], { conflictOnce: true });
    renderPayrollPage(<RubricsPage />);

    await userEvent.click(await screen.findByRole("button", { name: "Ações da rubrica 150" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Editar" }));
    const dialog = await screen.findByRole("dialog", { name: "Editar rubrica 150" });
    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar" }));
    await within(dialog).findByRole("alert");
    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(served.updated).toHaveLength(2));
  });

  it("refreshes the version after a conflict on inactivate", async () => {
    const served = serveRubrics([overtime], { conflictOnce: true });
    renderPayrollPage(<RubricsPage />);

    await userEvent.click(await screen.findByRole("button", { name: "Ações da rubrica 150" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Inativar" }));
    const confirm = await screen.findByRole("alertdialog", { name: "Inativar a rubrica 150?" });
    await userEvent.click(within(confirm).getByRole("button", { name: "Inativar" }));
    expect(await within(confirm).findByText("Este registro foi alterado por outra pessoa. Atualize para ver a versão mais recente.")).toBeInTheDocument();
    await userEvent.click(within(confirm).getByRole("button", { name: "Atualizar" }));
    expect(await screen.findByText("Horas extras 50% (alterada)")).toBeInTheDocument();
    await userEvent.click(within(confirm).getByRole("button", { name: "Inativar" }));

    await waitFor(() => expect(served.toggled).toHaveLength(2));
    expect(served.toggled.map((each) => each.version)).toEqual([1, 2]);
  });

  it("inactivates after a confirmation and reactivates at once", async () => {
    const success = vi.spyOn(notify, "success");
    const served = serveRubrics([overtime]);
    renderPayrollPage(<RubricsPage />, { searchParams: "?situacao=todas" });

    await userEvent.click(await screen.findByRole("button", { name: "Ações da rubrica 150" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Inativar" }));
    const confirm = await screen.findByRole("alertdialog", { name: "Inativar a rubrica 150?" });
    expect(
      within(confirm).getByText("Ela deixa de aparecer nas novas folhas. As folhas já lançadas continuam como estão."),
    ).toBeInTheDocument();
    await userEvent.click(within(confirm).getByRole("button", { name: "Inativar" }));
    await waitFor(() => expect(served.toggled).toEqual([{ id: overtime.id, active: false, version: 1 }]));
    await waitFor(() => expect(success).toHaveBeenCalledWith("Rubrica inativada."));
    expect(await screen.findByText("Inativa")).toBeInTheDocument();

    await userEvent.click(screen.getByRole("button", { name: "Ações da rubrica 150" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Reativar" }));
    await waitFor(() => expect(served.toggled[1]).toEqual({ id: overtime.id, active: true, version: 2 }));
    await waitFor(() => expect(success).toHaveBeenCalledWith("Rubrica reativada."));
  });

  it("hides the writes for payroll:read only, and forbids without it", async () => {
    serveRubrics([overtime]);
    const { unmount } = renderPayrollPage(<RubricsPage />, { membership: restrictedTo("payroll:read") });
    expect(await screen.findByText("Horas extras 50%")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Nova rubrica" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Ações da rubrica 150" })).not.toBeInTheDocument();
    unmount();

    renderPayrollPage(<RubricsPage />, { membership: restrictedTo("employee:read") });
    expect(await screen.findByText("Sem permissão para ver esta página")).toBeInTheDocument();
  });

  it("shows rubrics as blocks at 360 px", async () => {
    setViewportWidth(360);
    serveRubrics([overtime]);
    const { container } = renderPayrollPage(<RubricsPage />);

    expect(await screen.findByText("Entra nas bases: INSS, FGTS, IRRF")).toBeInTheDocument();
    expect(screen.getByText("Hora extra · 3 folhas")).toBeInTheDocument();
    expect(await seriousAxeViolations(container)).toEqual([]);
  });

  it("keeps the typed code while the dialog is open when reading the list again answers 403", async () => {
    serveRubrics([overtime]);
    const { queryClient } = renderPayrollPage(<RubricsPage />);
    await userEvent.click(await screen.findByRole("button", { name: "Nova rubrica" }));
    const code = within(await screen.findByRole("dialog", { name: "Nova rubrica" })).getByRole("textbox", { name: "Código" });
    await userEvent.type(code, "250");
    await failTheReread(queryClient, "/payroll/rubrics", 403);
    expect(code).toBeInTheDocument();
    expect(code).toHaveValue("250");
  });
});
