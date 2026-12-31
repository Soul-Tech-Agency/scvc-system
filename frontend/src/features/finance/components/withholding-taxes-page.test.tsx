import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, setLocation } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import { lastQuery, renderPage } from "../test/helpers";
import { FUNRURAL_ID, PIS_ID, aWithholdingTax, anUpdate, serveWithholdingTaxes } from "../test/withholdings";
import { WithholdingTaxesPage } from "./withholding-taxes-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const funrural = aWithholdingTax();
const pis = aWithholdingTax({
  id: PIS_ID,
  name: "Imposto B",
  rate: "0.2",
  withheld_by_default: false,
  active: false,
  due_day: 10,
  payee_name: null,
});

async function openMenu(name: string) {
  await userEvent.click(await screen.findByRole("button", { name: `Ações do imposto ${name}` }));
  return screen.findByRole("menu");
}

function capturePatch() {
  const bodies: unknown[] = [];
  server.use(
    http.patch("/withholding-taxes/{id}", async ({ request, response }) => {
      bodies.push(await request.json());
      return response(200).json(anUpdate(aWithholdingTax({ active: false })));
    }),
  );
  return bodies;
}

describe("WithholdingTaxesPage", () => {
  beforeEach(() => {
    resetNavigation();
    setLocation("/financeiro/impostos-retidos/impostos");
  });

  it("lists the taxes with their rate, default, payee, due day, and situation", async () => {
    const served = serveWithholdingTaxes([funrural, pis]);
    renderPage(<WithholdingTaxesPage />);
    const table = await screen.findByRole("table", { name: "Lista de impostos retidos" });
    expect(lastQuery(served).get("per_page")).toBe("100");
    expect(screen.getByText("2 impostos")).toBeInTheDocument();
    expect(
      screen.getByText("Os impostos que a companhia retém do produtor nas compras de grão e paga ao governo."),
    ).toBeInTheDocument();
    const rows = within(table).getAllByRole("row");
    expect(within(rows[0]).getAllByRole("columnheader").map((cell) => cell.textContent)).toEqual([
      "Imposto",
      "Percentual",
      "Nas compras novas",
      "Pago a",
      "Vence",
      "Situação",
      "Ações",
    ]);
    expect(within(rows[1]).getByRole("link", { name: "Funrural" })).toHaveAttribute(
      "href",
      `/financeiro/impostos-retidos/impostos/${FUNRURAL_ID}`,
    );
    expect(within(rows[1]).getByText("1,63%")).toBeInTheDocument();
    expect(within(rows[1]).getByText("Retido")).toBeInTheDocument();
    expect(within(rows[1]).getByRole("link", { name: "Receita Federal" })).toBeInTheDocument();
    expect(within(rows[1]).getByText("dia 20")).toHaveAttribute(
      "title",
      "Vence no dia 20 do mês seguinte ao das compras.",
    );
    expect(within(rows[1]).getByText("Ativo")).toBeInTheDocument();
    expect(within(rows[2]).getByText("0,20%")).toBeInTheDocument();
    expect(within(rows[2]).getByText("Não retido")).toBeInTheDocument();
    expect(within(rows[2]).getByText("Parceiro removido")).toBeInTheDocument();
    expect(within(rows[2]).getByText("Inativo")).toBeInTheDocument();
    const nav = screen.getByRole("navigation", { name: "Impostos retidos" });
    expect(within(nav).getByRole("link", { name: "Impostos cadastrados" })).toHaveAttribute("aria-current", "page");
    expect(within(nav).getByRole("link", { name: "Retenções" })).toHaveAttribute("href", "/financeiro/impostos-retidos");
    expect(screen.getByRole("link", { name: "Novo imposto" })).toHaveAttribute(
      "href",
      "/financeiro/impostos-retidos/impostos/novo",
    );
  });

  it("shows three skeleton rows on the first load", () => {
    server.use(http.get("/withholding-taxes", () => new Promise(() => undefined)));
    renderPage(<WithholdingTaxesPage />);
    expect(screen.getAllByTestId("loading-row")).toHaveLength(3);
  });

  it("filters by situation and offers to clear when nothing matches", async () => {
    const served = serveWithholdingTaxes([funrural]);
    renderPage(<WithholdingTaxesPage />);
    await screen.findByRole("table");
    await userEvent.click(screen.getByRole("combobox", { name: "Situação: Todos" }));
    await userEvent.click(await screen.findByRole("option", { name: "Inativos" }));
    await waitFor(() => expect(lastQuery(served).get("active")).toBe("false"));
    expect(await screen.findByRole("heading", { name: "Nada encontrado" })).toBeInTheDocument();
    expect(screen.getByText("Nenhum imposto corresponde à situação escolhida.")).toBeInTheDocument();
  });

  it("invites the owner to register the first tax", async () => {
    serveWithholdingTaxes([]);
    renderPage(<WithholdingTaxesPage />);
    expect(await screen.findByRole("heading", { name: "Nenhum imposto cadastrado" })).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Cadastrar imposto" })).toHaveAttribute(
      "href",
      "/financeiro/impostos-retidos/impostos/novo",
    );
  });

  it("only reads for a member without the changes", async () => {
    serveWithholdingTaxes([funrural]);
    renderPage(<WithholdingTaxesPage />, { membership: restrictedTo("withholding_tax:read") });
    const menu = await openMenu("Funrural");
    expect(within(menu).getAllByRole("menuitem").map((item) => item.textContent)).toEqual(["Ver"]);
    expect(screen.queryByRole("link", { name: "Novo imposto" })).not.toBeInTheDocument();
    expect(screen.queryByRole("navigation", { name: "Impostos retidos" })).not.toBeInTheDocument();
  });

  it("refuses a member without the read permission", async () => {
    renderPage(<WithholdingTaxesPage />, { membership: restrictedTo("purchase:read") });
    expect(await screen.findByRole("heading", { name: /permissão/i })).toBeInTheDocument();
  });

  it("deactivates a tax after confirming", async () => {
    serveWithholdingTaxes([funrural]);
    const bodies = capturePatch();
    const success = vi.spyOn(notify, "success");
    renderPage(<WithholdingTaxesPage />);
    const menu = await openMenu("Funrural");
    expect(within(menu).getAllByRole("menuitem").map((item) => item.textContent)).toEqual([
      "Editar",
      "Ver as retenções",
      "Desativar",
      "Remover",
    ]);
    expect(within(menu).getByRole("menuitem", { name: "Ver as retenções" })).toHaveAttribute(
      "href",
      `/financeiro/impostos-retidos?imposto=${FUNRURAL_ID}`,
    );
    await userEvent.click(within(menu).getByRole("menuitem", { name: "Desativar" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Desativar o imposto Funrural?" });
    expect(
      within(dialog).getByText(
        "Ele deixa de ser retido nas compras novas. As compras que já retiveram o imposto continuam como estão.",
      ),
    ).toBeInTheDocument();
    await userEvent.click(within(dialog).getByRole("button", { name: "Desativar" }));
    const reason = within(dialog).getByRole("textbox", { name: "Por que o imposto deixa de ser retido?" });
    expect(reason).toHaveAccessibleDescription("Diga por que o imposto deixa de ser retido.");
    expect(bodies).toEqual([]);
    await userEvent.type(reason, "Lei nova dispensou");
    await userEvent.click(within(dialog).getByRole("button", { name: "Desativar" }));
    await waitFor(() => expect(success).toHaveBeenCalledWith("Imposto desativado."));
    expect(bodies).toEqual([{ active: false, withholding_reason: "Lei nova dispensou" }]);
  });

  it("activates an inactive tax", async () => {
    serveWithholdingTaxes([pis]);
    const bodies = capturePatch();
    const success = vi.spyOn(notify, "success");
    renderPage(<WithholdingTaxesPage />);
    const menu = await openMenu("Imposto B");
    await userEvent.click(within(menu).getByRole("menuitem", { name: "Ativar" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Ativar o imposto Imposto B?" });
    await userEvent.click(within(dialog).getByRole("button", { name: "Ativar" }));
    await waitFor(() => expect(success).toHaveBeenCalledWith("Imposto ativado."));
    expect(bodies).toEqual([{ active: true }]);
  });

  it("offers to deactivate a tax some purchase already withheld instead of removing it", async () => {
    serveWithholdingTaxes([funrural]);
    const bodies = capturePatch();
    const message = "Este imposto já foi retido em compras. Desative-o em vez de removê-lo.";
    server.use(
      http.delete("/withholding-taxes/{id}", ({ response }) =>
        response(422).json(errorBody("withholding_tax_in_use", message)),
      ),
    );
    const success = vi.spyOn(notify, "success");
    renderPage(<WithholdingTaxesPage />);
    const menu = await openMenu("Funrural");
    await userEvent.click(within(menu).getByRole("menuitem", { name: "Remover" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Remover o imposto Funrural?" });
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Motivo" }), "Cadastrado em dobro");
    await userEvent.click(within(dialog).getByRole("button", { name: "Remover" }));
    expect(await within(dialog).findByRole("alert")).toHaveTextContent(message);
    const reason = within(dialog).getByRole("textbox", { name: "Por que o imposto deixa de ser retido?" });
    expect(reason).toHaveFocus();
    expect(reason).toHaveValue("Cadastrado em dobro");
    expect(reason).toHaveAccessibleDescription(
      "Pelo menos 10 caracteres. Os donos da companhia recebem um aviso com este motivo.",
    );
    await userEvent.clear(reason);
    await userEvent.click(within(dialog).getByRole("button", { name: "Desativar em vez de remover" }));
    expect(within(dialog).getByText("Diga por que o imposto deixa de ser retido.")).toBeInTheDocument();
    expect(bodies).toEqual([]);
    await userEvent.type(reason, "Lei nova dispensou");
    await userEvent.click(within(dialog).getByRole("button", { name: "Desativar em vez de remover" }));
    await waitFor(() => expect(success).toHaveBeenCalledWith("Imposto desativado."));
    expect(bodies).toEqual([{ active: false, withholding_reason: "Lei nova dispensou" }]);
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
  });

  it("asks why a tax no purchase withheld is removed, and sends the reason", async () => {
    serveWithholdingTaxes([funrural]);
    const bodies: unknown[] = [];
    server.use(
      http.delete("/withholding-taxes/{id}", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(200).json({ data: funrural });
      }),
    );
    const success = vi.spyOn(notify, "success");
    renderPage(<WithholdingTaxesPage />);
    const menu = await openMenu("Funrural");
    await userEvent.click(within(menu).getByRole("menuitem", { name: "Remover" }));
    const dialog = await screen.findByRole("alertdialog");
    const reason = within(dialog).getByRole("textbox", { name: "Motivo" });
    const confirm = within(dialog).getByRole("button", { name: "Remover" });
    expect(reason).toHaveAccessibleDescription("Pelo menos 10 caracteres. Fica guardado no histórico.");

    await userEvent.click(confirm);
    expect(within(dialog).getByText("Diga por que o imposto está sendo removido.")).toBeInTheDocument();
    expect(reason).toHaveFocus();

    await userEvent.type(reason, "Em dobro");
    await userEvent.click(confirm);
    expect(within(dialog).getByText("Escreva o motivo com pelo menos 10 caracteres.")).toBeInTheDocument();
    expect(bodies).toEqual([]);

    await userEvent.clear(reason);
    await userEvent.type(reason, " Cadastrado em dobro ");
    await userEvent.click(confirm);
    await waitFor(() => expect(success).toHaveBeenCalledWith("Imposto removido."));
    expect(bodies).toEqual([{ reason: "Cadastrado em dobro" }]);
  });

  it("puts the server's refusal of the reason under the field, and keeps what was typed", async () => {
    serveWithholdingTaxes([funrural]);
    const refusal = "Diga por que o imposto está sendo removido.";
    server.use(
      http.delete("/withholding-taxes/{id}", ({ response }) =>
        response(422).json(errorBody("invalid", refusal, "reason")),
      ),
    );
    const error = vi.spyOn(notify, "error");
    renderPage(<WithholdingTaxesPage />);
    const menu = await openMenu("Funrural");
    await userEvent.click(within(menu).getByRole("menuitem", { name: "Remover" }));
    const dialog = await screen.findByRole("alertdialog");
    const reason = within(dialog).getByRole("textbox", { name: "Motivo" });
    await userEvent.type(reason, "Cadastrado em dobro");
    await userEvent.click(within(dialog).getByRole("button", { name: "Remover" }));

    expect(await within(dialog).findByText(refusal)).toBeInTheDocument();
    expect(reason).toHaveFocus();
    expect(reason).toHaveValue("Cadastrado em dobro");
    expect(error).not.toHaveBeenCalled();
  });
});
