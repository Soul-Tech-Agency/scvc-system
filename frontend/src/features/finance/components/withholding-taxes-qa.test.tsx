import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse } from "msw";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { seriousAxeViolations } from "@/test/axe";
import { errorBody } from "@/test/factories";
import { setViewportWidth } from "@/test/match-media";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, setLocation } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import { lastQuery, renderPage } from "../test/helpers";
import { PIS_ID, aWithholdingTax, serveWithholdingTaxes } from "../test/withholdings";
import { WithholdingTaxesPage } from "./withholding-taxes-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 60_000 });
configure({ asyncUtilTimeout: 6_000 });

const funrural = aWithholdingTax();
const inactive = aWithholdingTax({
  id: PIS_ID,
  name: "Imposto B",
  rate: "0.2",
  withheld_by_default: false,
  active: false,
  due_day: 10,
});

async function openMenu(name: string) {
  await userEvent.click(await screen.findByRole("button", { name: `Ações do imposto ${name}` }));
  return screen.findByRole("menu");
}

async function confirmRemoval(dialog: HTMLElement) {
  await userEvent.type(within(dialog).getByRole("textbox", { name: "Motivo" }), "Cadastrado em dobro");
  await userEvent.click(within(dialog).getByRole("button", { name: "Remover" }));
}

describe("WithholdingTaxesPage: states, errors, and phone", () => {
  beforeEach(() => {
    resetNavigation();
    setLocation("/financeiro/impostos-retidos/impostos");
  });

  it("filters to the active ones with the control and sends active=true", async () => {
    const served = serveWithholdingTaxes([funrural, inactive]);
    renderPage(<WithholdingTaxesPage />);
    await screen.findByRole("table", { name: "Lista de impostos retidos" });
    await userEvent.click(screen.getByRole("combobox", { name: "Situação: Todos" }));
    await userEvent.click(await screen.findByRole("option", { name: "Ativos" }));
    await waitFor(() => expect(lastQuery(served).get("active")).toBe("true"));
    expect(await screen.findByText("1 imposto")).toBeInTheDocument();
  });

  it("says one tax in the singular and mutes the inactive row's rate, payee, and day", async () => {
    serveWithholdingTaxes([inactive]);
    renderPage(<WithholdingTaxesPage />);
    const table = await screen.findByRole("table", { name: "Lista de impostos retidos" });
    expect(screen.getByText("1 imposto")).toBeInTheDocument();
    const row = within(table).getAllByRole("row")[1];
    expect(within(row).getByText("0,20%").className).toContain("text-muted-foreground");
    expect(within(row).getByText("dia 10").closest("span.text-muted-foreground")).not.toBeNull();
  });

  it("shows the lines of each tax on a phone, the default in words", async () => {
    setViewportWidth(360);
    serveWithholdingTaxes([funrural, inactive]);
    renderPage(<WithholdingTaxesPage />);
    const item = (await screen.findByRole("link", { name: "Funrural" })).closest("li");
    expect(item).not.toBeNull();
    if (!item) return;
    expect(within(item).getByText("1,63% · Receita Federal")).toBeInTheDocument();
    expect(within(item).getByText("Retido nas compras novas")).toBeInTheDocument();
    expect(within(item).getByText("Vence no dia 20")).toBeInTheDocument();
    expect(within(item).getByText("Ativo")).toBeInTheDocument();
    const second = screen.getByRole("link", { name: "Imposto B" }).closest("li");
    expect(second).not.toBeNull();
    if (!second) return;
    expect(within(second).getByText("Não retido nas compras novas")).toBeInTheDocument();
    expect(within(second).getByText("Inativo")).toBeInTheDocument();
  });

  it("shows the network failure with a retry", async () => {
    server.use(http.get("/withholding-taxes", () => HttpResponse.error()));
    renderPage(<WithholdingTaxesPage />);
    expect(await screen.findByText("Sem conexão com o servidor. Confira a internet e tente de novo.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Tentar de novo" })).toBeInTheDocument();
  });

  it("shows the permission message when the API answers 403", async () => {
    server.use(
      http.get("/withholding-taxes", ({ response }) =>
        response(403).json(errorBody("forbidden", "Você não tem permissão para esta ação.")),
      ),
    );
    renderPage(<WithholdingTaxesPage />);
    expect(await screen.findByRole("heading", { name: /permissão/i })).toBeInTheDocument();
  });

  it("hides the way to the withholdings without purchase:read and keeps the other actions", async () => {
    serveWithholdingTaxes([funrural]);
    renderPage(<WithholdingTaxesPage />, {
      membership: restrictedTo("withholding_tax:read", "withholding_tax:update", "withholding_tax:delete"),
    });
    const menu = await openMenu("Funrural");
    expect(within(menu).getAllByRole("menuitem").map((item) => item.textContent)).toEqual([
      "Editar",
      "Desativar",
      "Remover",
    ]);
  });

  it("does not link the payee without partner:read", async () => {
    serveWithholdingTaxes([funrural]);
    renderPage(<WithholdingTaxesPage />, { membership: restrictedTo("withholding_tax:read") });
    const table = await screen.findByRole("table", { name: "Lista de impostos retidos" });
    const row = within(table).getAllByRole("row")[1];
    expect(within(row).getByText("Receita Federal")).toBeInTheDocument();
    expect(within(row).queryByRole("link", { name: "Receita Federal" })).not.toBeInTheDocument();
  });
});

describe("WithholdingTaxesPage: the confirmations", () => {
  beforeEach(() => {
    resetNavigation();
    setLocation("/financeiro/impostos-retidos/impostos");
  });

  it("gives the focus back to the menu button when the deactivation is cancelled", async () => {
    serveWithholdingTaxes([funrural]);
    renderPage(<WithholdingTaxesPage />);
    const menu = await openMenu("Funrural");
    await userEvent.click(within(menu).getByRole("menuitem", { name: "Desativar" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Desativar o imposto Funrural?" });
    await userEvent.click(within(dialog).getByRole("button", { name: "Cancelar" }));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    await waitFor(() =>
      expect(screen.getByRole("button", { name: "Ações do imposto Funrural" })).toHaveFocus(),
    );
  });

  it("keeps the tax and shows a toast when the deactivation fails with a server error", async () => {
    serveWithholdingTaxes([funrural]);
    server.use(
      http.patch("/withholding-taxes/{id}", ({ response }) =>
        response(500).json(errorBody("internal", "Erro interno. Tente novamente.")),
      ),
    );
    const error = vi.spyOn(notify, "error");
    const success = vi.spyOn(notify, "success");
    renderPage(<WithholdingTaxesPage />);
    const menu = await openMenu("Funrural");
    await userEvent.click(within(menu).getByRole("menuitem", { name: "Desativar" }));
    const dialog = await screen.findByRole("alertdialog");
    await userEvent.type(
      within(dialog).getByRole("textbox", { name: "Por que o imposto deixa de ser retido?" }),
      "Lei nova dispensou",
    );
    await userEvent.click(within(dialog).getByRole("button", { name: "Desativar" }));
    await waitFor(() => expect(error).toHaveBeenCalledWith("Erro interno. Tente novamente."));
    expect(success).not.toHaveBeenCalled();
    expect(screen.getByRole("alertdialog", { name: "Desativar o imposto Funrural?" })).toBeInTheDocument();
  });

  it("shows the network failure as a toast when the removal cannot reach the server", async () => {
    serveWithholdingTaxes([funrural]);
    server.use(http.delete("/withholding-taxes/{id}", () => HttpResponse.error()));
    const error = vi.spyOn(notify, "error");
    renderPage(<WithholdingTaxesPage />);
    const menu = await openMenu("Funrural");
    await userEvent.click(within(menu).getByRole("menuitem", { name: "Remover" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Remover o imposto Funrural?" });
    await confirmRemoval(dialog);
    await waitFor(() =>
      expect(error).toHaveBeenCalledWith("Sem conexão com o servidor. Confira a internet e tente de novo."),
    );
    expect(screen.getByRole("alertdialog")).toBeInTheDocument();
  });

  it("closes the removal and reads the list again when the tax is already gone", async () => {
    const served = serveWithholdingTaxes([funrural]);
    server.use(
      http.delete("/withholding-taxes/{id}", ({ response }) =>
        response(404).json(errorBody("not_found", "Registro não encontrado.")),
      ),
    );
    renderPage(<WithholdingTaxesPage />);
    const menu = await openMenu("Funrural");
    await userEvent.click(within(menu).getByRole("menuitem", { name: "Remover" }));
    const dialog = await screen.findByRole("alertdialog");
    const before = served.queries.length;
    await confirmRemoval(dialog);
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    await waitFor(() => expect(served.queries.length).toBeGreaterThan(before));
  });

  it("does not offer to deactivate an inactive tax that some purchase already withheld", async () => {
    serveWithholdingTaxes([inactive]);
    server.use(
      http.delete("/withholding-taxes/{id}", ({ response }) =>
        response(422).json(
          errorBody("withholding_tax_in_use", "Este imposto já foi retido em compras. Desative-o em vez de removê-lo."),
        ),
      ),
    );
    renderPage(<WithholdingTaxesPage />);
    const menu = await openMenu("Imposto B");
    await userEvent.click(within(menu).getByRole("menuitem", { name: "Remover" }));
    const dialog = await screen.findByRole("alertdialog");
    await confirmRemoval(dialog);
    expect(await within(dialog).findByRole("alert")).toBeInTheDocument();
    expect(within(dialog).queryByRole("button", { name: "Desativar em vez de remover" })).not.toBeInTheDocument();
    expect(within(dialog).getByRole("textbox", { name: "Motivo" })).toHaveValue("Cadastrado em dobro");
  });

  it("sends who may remove but not edit a tax in use to somebody who can deactivate it", async () => {
    serveWithholdingTaxes([funrural]);
    server.use(
      http.delete("/withholding-taxes/{id}", ({ response }) =>
        response(422).json(
          errorBody("withholding_tax_in_use", "Este imposto já foi retido em compras. Desative-o em vez de removê-lo."),
        ),
      ),
    );
    renderPage(<WithholdingTaxesPage />, { membership: restrictedTo("withholding_tax:read", "withholding_tax:delete") });
    const menu = await openMenu("Funrural");
    await userEvent.click(within(menu).getByRole("menuitem", { name: "Remover" }));
    const dialog = await screen.findByRole("alertdialog");
    await confirmRemoval(dialog);
    expect(await within(dialog).findByRole("alert")).toHaveTextContent(
      "Peça a quem pode editar os impostos para desativá-lo.",
    );
    expect(within(dialog).queryByRole("button", { name: "Desativar em vez de remover" })).not.toBeInTheDocument();
    expect(within(dialog).getByRole("textbox", { name: "Motivo" })).toHaveFocus();
  });

  it("moves the focus to the page heading after a tax is removed", async () => {
    serveWithholdingTaxes([funrural]);
    server.use(http.delete("/withholding-taxes/{id}", ({ response }) => response(200).json({ data: funrural })));
    renderPage(<WithholdingTaxesPage />);
    const menu = await openMenu("Funrural");
    await userEvent.click(within(menu).getByRole("menuitem", { name: "Remover" }));
    const dialog = await screen.findByRole("alertdialog");
    await confirmRemoval(dialog);
    await waitFor(() => expect(screen.getByRole("heading", { level: 1, name: "Impostos retidos" })).toHaveFocus());
  });
});

describe("WithholdingTaxesPage: accessibility", () => {
  beforeEach(() => {
    resetNavigation();
    setLocation("/financeiro/impostos-retidos/impostos");
  });

  it("has no serious or critical axe violation with active and inactive rows", async () => {
    serveWithholdingTaxes([funrural, inactive]);
    renderPage(<WithholdingTaxesPage />);
    await screen.findByRole("table", { name: "Lista de impostos retidos" });

    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("has no serious or critical axe violation on a phone, while loading, and when empty", async () => {
    setViewportWidth(360);
    serveWithholdingTaxes([funrural, inactive]);
    const phone = renderPage(<WithholdingTaxesPage />);
    await screen.findByRole("link", { name: "Funrural" });
    expect(await seriousAxeViolations()).toEqual([]);
    phone.unmount();

    server.resetHandlers();
    server.use(http.get("/withholding-taxes", () => new Promise(() => undefined)));
    const loading = renderPage(<WithholdingTaxesPage />);
    expect(await seriousAxeViolations()).toEqual([]);
    loading.unmount();

    server.resetHandlers();
    serveWithholdingTaxes([]);
    renderPage(<WithholdingTaxesPage />);
    await screen.findByRole("heading", { name: "Nenhum imposto cadastrado" });
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("has no serious or critical axe violation with the deactivation and the in-use removal open", async () => {
    serveWithholdingTaxes([funrural]);
    server.use(
      http.delete("/withholding-taxes/{id}", ({ response }) =>
        response(422).json(
          errorBody("withholding_tax_in_use", "Este imposto já foi retido em compras. Desative-o em vez de removê-lo."),
        ),
      ),
    );
    renderPage(<WithholdingTaxesPage />);
    const menu = await openMenu("Funrural");
    await userEvent.click(within(menu).getByRole("menuitem", { name: "Desativar" }));
    const toggle = await screen.findByRole("alertdialog", { name: "Desativar o imposto Funrural?" });
    expect(toggle.contains(document.activeElement)).toBe(true);
    expect(await seriousAxeViolations(document.body, { modalOpen: true })).toEqual([]);
    await userEvent.click(within(toggle).getByRole("button", { name: "Cancelar" }));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());

    const again = await openMenu("Funrural");
    await userEvent.click(within(again).getByRole("menuitem", { name: "Remover" }));
    const remove = await screen.findByRole("alertdialog", { name: "Remover o imposto Funrural?" });
    expect(await seriousAxeViolations(document.body, { modalOpen: true })).toEqual([]);
    await confirmRemoval(remove);
    await within(remove).findByRole("alert");
    expect(await seriousAxeViolations(document.body, { modalOpen: true })).toEqual([]);
  });
});
