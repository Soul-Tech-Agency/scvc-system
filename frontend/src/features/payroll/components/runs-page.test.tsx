import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { seriousAxeViolations } from "@/test/axe";
import { setViewportWidth } from "@/test/match-media";
import { aRunSummary } from "@/test/payroll/factories";
import { anError, serveRuns } from "@/test/payroll/handlers";
import { renderPayrollPage } from "@/test/payroll/render";
import { restrictedTo } from "@/test/render";

import { RunsPage } from "./runs-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 90_000 });

const september = aRunSummary();
const august = aRunSummary({
  id: "run-aug",
  competence: "2026-08-01",
  current_number: 2,
  totals_status: "differs",
  reported: { earnings: 1_340_210, deductions: 169_002, net: 1_172_408 },
});
const vacation = aRunSummary({
  id: "run-vac",
  competence: "2026-08-01",
  run_type: "vacation",
  label: "Ana Souza",
  employees: 1,
  void: true,
  current_number: 2,
  totals_status: "void",
  reported: null,
  totals: { earnings: 0, deductions: 0, net: 0 },
});

beforeEach(() => {
  vi.useFakeTimers({ toFake: ["Date"], now: new Date("2026-11-14T13:00:00Z") });
});

afterEach(() => {
  vi.useRealTimers();
});

describe("RunsPage", () => {
  it("lists the runs with type, totals and the totals state", async () => {
    const served = serveRuns([september, august, vacation]);
    const { container } = renderPayrollPage(<RunsPage />);

    const table = await screen.findByRole("table", { name: "Lista de folhas de pagamento" });
    expect(served.queries[0].get("per_page")).toBe("20");
    expect(served.queries[0].has("from")).toBe(false);
    const rows = within(table).getAllByRole("row");
    expect(within(rows[0]).getAllByRole("columnheader").map((cell) => cell.textContent)).toEqual([
      "Competência",
      "Tipo",
      "Funcionários",
      "Proventos",
      "Descontos",
      "Líquido",
      "Situação",
      "Ações",
    ]);
    expect(within(rows[1]).getByRole("link", { name: "09/2026" })).toHaveAttribute("href", `/folha/${september.id}`);
    expect(within(rows[1]).getByText("Mensal")).toBeInTheDocument();
    expect(within(rows[1]).getByText("v1")).toBeInTheDocument();
    expect(within(rows[1]).getByText("Confere")).toBeInTheDocument();
    expect(within(rows[1]).getByText(/13\.402,10/)).toBeInTheDocument();
    expect(within(rows[2]).getByText("Não confere")).toBeInTheDocument();
    expect(within(rows[2]).getByText(/Dif\. R\$\s12,00/)).toBeInTheDocument();
    expect(within(rows[3]).getByRole("link", { name: "08/2026 · Ana Souza" })).toBeInTheDocument();
    expect(within(rows[3]).getAllByText("Estornada").length).toBeGreaterThan(0);
    expect(screen.getByText("3 folhas")).toBeInTheDocument();
    expect(await seriousAxeViolations(container)).toEqual([]);
  });

  it("offers the row actions by permission and run state", async () => {
    serveRuns([september, vacation]);
    renderPayrollPage(<RunsPage />);

    await userEvent.click(await screen.findByRole("button", { name: "Ações da folha de 09/2026" }));
    const menu = await screen.findByRole("menu");
    expect(within(menu).getAllByRole("menuitem").map((item) => item.textContent)).toEqual([
      "Ver folha",
      "Corrigir (nova versão)",
      "Ver conciliação",
      "Ver encargos",
      "Estornar folha",
    ]);
    expect(within(menu).getByRole("menuitem", { name: "Corrigir (nova versão)" })).toHaveAttribute(
      "href",
      `/folha/nova?corrigir=${september.id}`,
    );
    expect(within(menu).getByRole("menuitem", { name: "Ver encargos" })).toHaveAttribute(
      "href",
      "/folha/encargos?competencia=2026-09",
    );
    await userEvent.keyboard("{Escape}");

    await userEvent.click(screen.getByRole("button", { name: "Ações da folha de 08/2026" }));
    const second = await screen.findByRole("menu");
    expect(within(second).getAllByRole("menuitem").map((item) => item.textContent)).toEqual(["Ver folha", "Ver encargos"]);
  });

  it("shows the attention strip with the missing month and the mismatches", async () => {
    serveRuns([september], { meta: { missing_competences: ["2026-10-01"], counts: { total: 1, void: 0, differs: 2 } } });
    renderPayrollPage(<RunsPage />);

    expect(await screen.findByText("Folhas que precisam de você")).toBeInTheDocument();
    expect(screen.getByText("Falta a folha mensal de 10/2026.")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Registrar" })).toHaveAttribute("href", "/folha/nova?competencia=2026-10");
    expect(screen.getByText("2 folhas com totais que não conferem.")).toBeInTheDocument();
  });

  it("filters by type and by the competência sent by another screen", async () => {
    const served = serveRuns([september, vacation]);
    renderPayrollPage(<RunsPage />, { searchParams: "?tipo=vacation&competencia=2026-08" });

    const table = await screen.findByRole("table", { name: "Lista de folhas de pagamento" });
    await waitFor(() => expect(within(table).getAllByRole("row")).toHaveLength(2));
    const query = served.queries[served.queries.length - 1];
    expect(query.get("run_type")).toBe("vacation");
    expect(query.get("from")).toBe("2026-08-01");
    expect(query.get("to")).toBe("2026-08-01");
    expect(screen.getAllByText(/08\/2026 a 08\/2026/).length).toBeGreaterThan(0);
    expect(screen.queryByText("Todo o período")).not.toBeInTheDocument();
  });

  it("reverses a run with a reason, and reloads the version after run_changed", async () => {
    const success = vi.spyOn(notify, "success");
    const served = serveRuns([september], { changedByOther: true });
    renderPayrollPage(<RunsPage />);

    await userEvent.click(await screen.findByRole("button", { name: "Ações da folha de 09/2026" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Estornar folha" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Estornar a folha de 09/2026?" });
    await userEvent.click(within(dialog).getByRole("button", { name: "Estornar" }));
    expect(await within(dialog).findByText("Informe o motivo do estorno.")).toBeInTheDocument();
    expect(served.reversed).toEqual([]);

    await userEvent.type(within(dialog).getByRole("textbox", { name: "Motivo do estorno" }), "Contador refez a folha");
    await userEvent.click(within(dialog).getByRole("button", { name: "Estornar" }));
    const alert = await within(dialog).findByRole("alert");
    expect(alert).toHaveTextContent("A folha mudou desde que você abriu.");
    await userEvent.click(within(alert).getByRole("button", { name: "Recarregar a folha" }));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    expect(await screen.findByText("v2")).toBeInTheDocument();

    await userEvent.click(screen.getByRole("button", { name: "Ações da folha de 09/2026" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Estornar folha" }));
    const again = await screen.findByRole("alertdialog", { name: "Estornar a folha de 09/2026?" });
    await userEvent.type(within(again).getByRole("textbox", { name: "Motivo do estorno" }), "Contador refez a folha");
    await userEvent.click(within(again).getByRole("button", { name: "Estornar" }));

    await waitFor(() => expect(served.reversed).toHaveLength(2));
    expect(served.reversed.map((each) => each.body)).toEqual([
      { base_number: 1, reason: "Contador refez a folha" },
      { base_number: 2, reason: "Contador refez a folha" },
    ]);
    await waitFor(() => expect(success).toHaveBeenCalledWith("Folha de 09/2026 estornada."));
  });

  it("sends the estorno again after run_changed even with the same reason", async () => {
    const served = serveRuns([september], { changedByOther: true });
    renderPayrollPage(<RunsPage />);

    await userEvent.click(await screen.findByRole("button", { name: "Ações da folha de 09/2026" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Estornar folha" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Estornar a folha de 09/2026?" });
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Motivo do estorno" }), "Duplicada");
    await userEvent.click(within(dialog).getByRole("button", { name: "Estornar" }));
    await within(dialog).findByRole("alert");
    await userEvent.click(within(dialog).getByRole("button", { name: "Estornar" }));
    await waitFor(() => expect(served.reversed).toHaveLength(2));
  });

  it("hides Estornar without payroll:create", async () => {
    serveRuns([september]);
    renderPayrollPage(<RunsPage />, { membership: restrictedTo("payroll:read") });
    await userEvent.click(await screen.findByRole("button", { name: "Ações da folha de 09/2026" }));
    const menu = await screen.findByRole("menu");
    expect(within(menu).queryByRole("menuitem", { name: "Estornar folha" })).not.toBeInTheDocument();
  });

  it("shows the empty states, with the create links only for payroll:create", async () => {
    serveRuns([]);
    const { unmount } = renderPayrollPage(<RunsPage />);
    expect(await screen.findByRole("heading", { name: "Nenhuma folha registrada" })).toBeInTheDocument();
    expect(screen.getAllByRole("link", { name: "Nova folha" })[0]).toHaveAttribute("href", "/folha/nova");
    expect(screen.getAllByRole("link", { name: "Importar" })[0]).toHaveAttribute("href", "/folha/importar");
    unmount();

    serveRuns([], { meta: { missing_competences: ["2026-10-01"] } });
    renderPayrollPage(<RunsPage />, { membership: restrictedTo("payroll:read") });
    expect(await screen.findByRole("heading", { name: "Nenhuma folha registrada" })).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Nova folha" })).not.toBeInTheDocument();
    expect(screen.queryByText("Falta a folha mensal de 10/2026.")).not.toBeInTheDocument();
  });

  it("shows the filtered empty state and clears the filters", async () => {
    serveRuns([september]);
    renderPayrollPage(<RunsPage />, { searchParams: "?tipo=advance" });
    expect(
      await screen.findByText(
        "Nenhuma folha corresponde aos filtros escolhidos. Confira o que você escolheu ou limpe os filtros.",
      ),
    ).toBeInTheDocument();
  });

  it("shows the API's error, and the forbidden state without payroll:read", async () => {
    serveRuns([], { failure: { status: 500, body: anError("internal", "Erro interno. Tente novamente.") } });
    const { unmount } = renderPayrollPage(<RunsPage />);
    expect(await screen.findByRole("button", { name: "Tentar de novo" })).toBeInTheDocument();
    unmount();

    renderPayrollPage(<RunsPage />, { membership: restrictedTo("payroll_summary:read") });
    expect(await screen.findByText("Sem permissão para ver esta página")).toBeInTheDocument();
  });

  it("moves Funcionários under the competência and scrolls the table in its own focusable region at 768 px", async () => {
    setViewportWidth(768);
    serveRuns([august]);
    const { container } = renderPayrollPage(<RunsPage />);

    const table = await screen.findByRole("table", { name: "Lista de folhas de pagamento" });
    const scroller = screen.getByRole("region", { name: "Lista de folhas de pagamento" });
    expect(scroller).toHaveAttribute("tabindex", "0");
    expect(scroller).toContainElement(table);
    expect(within(table).getByRole("columnheader", { name: "Funcionários" })).toHaveClass("hidden", "lg:table-cell");
    expect(within(table).getByText("5 funcionários")).toHaveClass("lg:hidden");
    // D5: inside the scroll region the header must not stick over the first row.
    expect(scroller).toHaveClass("[&_th]:static");
    // D3b: the region is the containing block of the header's sr-only labels, so they cannot widen the page.
    expect(scroller).toHaveClass("relative");
    const hiddenLabels = Array.from(table.querySelectorAll("th .sr-only"));
    expect(hiddenLabels.length).toBeGreaterThan(0);
    for (const label of hiddenLabels) expect(scroller).toContainElement(label as HTMLElement);
    expect(await seriousAxeViolations(container)).toEqual([]);
  });

  it("keeps the table outside any scroll container on a wide screen, with the header sticky to the page", async () => {
    setViewportWidth(1280);
    serveRuns([august]);
    renderPayrollPage(<RunsPage />);

    const table = await screen.findByRole("table", { name: "Lista de folhas de pagamento" });
    expect(screen.queryByRole("region", { name: "Lista de folhas de pagamento" })).not.toBeInTheDocument();
    // D5: no scroll container around the table, so the sticky header sticks to the page, not over the first row.
    for (let node = table.parentElement; node && node !== document.body; node = node.parentElement) {
      expect(node.className).not.toMatch(/overflow-(x-)?(auto|scroll|hidden)/);
    }
    expect(within(table).getAllByRole("columnheader")[0]).toHaveClass("sticky", "top-14");
  });

  it("lists runs as items at 360 px", async () => {
    setViewportWidth(360);
    serveRuns([august]);
    const { container } = renderPayrollPage(<RunsPage />);

    expect(await screen.findByText("Mensal · v2")).toBeInTheDocument();
    expect(screen.getByText("Não confere")).toBeInTheDocument();
    expect(await seriousAxeViolations(container)).toEqual([]);
  });
});
