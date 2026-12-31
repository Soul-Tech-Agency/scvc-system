import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { seriousAxeViolations } from "@/test/axe";
import { aPartner, errorBody } from "@/test/factories";
import { setViewportWidth } from "@/test/match-media";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, setLocation } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import { MOVEMENT_ID, PRODUCER_ID, TICKET_ID, aCompanyWithdrawal, sacks } from "../test/factories";
import { farmCompany, lastQuery, renderPage, serveCompanyWithdrawals, servePartners } from "../test/helpers";
import { CompanyWithdrawalsPage } from "./company-withdrawals-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const answered = aCompanyWithdrawal();
const waiting = aCompanyWithdrawal({
  id: "01960000-0000-7000-8000-0000000003c2",
  movement_id: "01960000-0000-7000-8000-0000000003a2",
  ticket_id: null,
  ticket_scale_code: null,
  quantity: sacks(12),
  withdrawn_on: "2026-10-07",
  status: "waiting",
  purpose: null,
  reason: null,
  recipient_id: null,
  recipient_name: null,
  answered_by_name: null,
  answered_at: null,
  cost: null,
  version: 1,
});

const ANSWER = /^Responder: 12,00\ssc de Milho, saída de 07\/10\/2026$/;
const MENU = /^Ações da retirada de 40,00\ssc de Milho, saída de 05\/10\/2026$/;

function serveAnswer(answer: (attempt: number) => Response) {
  const bodies: unknown[] = [];
  server.use(
    http.patch("/company-withdrawals/{id}", async ({ params, request, response }) => {
      bodies.push({ id: params.id, ...(await request.json()) });
      return response.untyped(answer(bodies.length));
    }),
  );
  return bodies;
}

const saved = () => Response.json({ data: answered });

async function openAnswer() {
  await userEvent.click(await screen.findByRole("button", { name: ANSWER }));
  return screen.findByRole("dialog", { name: "Responder" });
}

async function openCorrection() {
  await userEvent.click(await screen.findByRole("button", { name: MENU }));
  await userEvent.click(await screen.findByRole("menuitem", { name: "Corrigir resposta" }));
  return screen.findByRole("dialog", { name: "Corrigir resposta" });
}

const save = (dialog: HTMLElement) => userEvent.click(within(dialog).getByRole("button", { name: "Salvar" }));

async function fill(dialog: HTMLElement) {
  await userEvent.click(within(dialog).getByRole("radio", { name: "Doação" }));
  await userEvent.type(within(dialog).getByRole("textbox", { name: "Motivo" }), "Festa da comunidade");
}

afterEach(resetNavigation);

describe("CompanyWithdrawalsPage", () => {
  it("lists what left, for what, who received it, who answered and the cost, with the total of the filter", async () => {
    setLocation("/comercial/vendas/retiradas");
    serveCompanyWithdrawals(() => [answered, waiting], { quantity: sacks(52), quantity_without_cost: sacks(12) });
    renderPage(<CompanyWithdrawalsPage />);
    const table = await screen.findByRole("table", { name: "Lista de retiradas da companhia" });
    expect(within(table).getAllByRole("columnheader").map((header) => header.textContent)).toEqual([
      "Dia",
      "Produto · Safra",
      "Quantidade",
      "Para quê",
      "Motivo",
      "Custo",
      "Ações",
    ]);
    const [, first, second] = within(table).getAllByRole("row");
    expect(first).toHaveTextContent(/^05\/10\/2026.*Milho · Milho 2026.*40,00 sc.*Doação.*Festa da comunidade/);
    expect(first).toHaveTextContent(/Quem recebeu: Maria.*Respondida por Ana em 06\/10\/2026.*R\$ 4\.720,00$/);
    expect(within(first).getByRole("link", { name: "Maria" })).toHaveAttribute("href", `/parceiros/${PRODUCER_ID}`);
    expect(second).toHaveTextContent(/^07\/10\/2026.*12,00 sc.*Sem motivo.*Responder.*sem compras com preço$/);
    expect(
      screen.getByText("Total: 52,00 sc · R$ 4.720,00 (12,00 sc sem compras com preço)"),
    ).toBeInTheDocument();
    expect(screen.getByText("As desfeitas e as que viraram venda não entram no total.")).toBeInTheDocument();
    expect(screen.getByText(/O custo é o preço médio que a companhia pagou/)).toBeInTheDocument();

    const tabs = within(screen.getByRole("navigation", { name: "Vendas" })).getAllByRole("link");
    expect(tabs.map((tab) => [tab.textContent, tab.getAttribute("href"), tab.getAttribute("aria-current")])).toEqual([
      ["Vendas", "/comercial/vendas", null],
      ["Retiradas da companhia", "/comercial/vendas/retiradas", "page"],
    ]);
  });

  it("shows no cost and offers nothing to who may only see the sales", async () => {
    serveCompanyWithdrawals(() => [{ ...answered, cost: null }, waiting], {
      quantity: sacks(52),
      cost: null,
      quantity_without_cost: sacks(52),
    });
    renderPage(<CompanyWithdrawalsPage />, { membership: restrictedTo("sale:read") });
    const table = await screen.findByRole("table", { name: "Lista de retiradas da companhia" });
    expect(within(table).queryByRole("columnheader", { name: "Custo" })).not.toBeInTheDocument();
    expect(screen.getByText("Total: 52,00 sc")).toBeInTheDocument();
    expect(document.body).not.toHaveTextContent(/custo|sem compras com preço|R\$/i);
    expect(within(table).getByText("Sem motivo")).toBeInTheDocument();
    expect(within(table).queryByRole("button")).not.toBeInTheDocument();
    expect(within(table).queryByRole("link")).not.toBeInTheDocument();
  });

  it("answers what left without a reason, asking for what is missing first", async () => {
    servePartners([aPartner({ id: PRODUCER_ID, name: "Maria" })]);
    const success = vi.spyOn(notify, "success");
    let rows = [waiting];
    serveCompanyWithdrawals(() => rows);
    const bodies = serveAnswer(() => {
      rows = [{ ...answered, id: waiting.id }];
      return saved();
    });
    renderPage(<CompanyWithdrawalsPage />);
    const dialog = await openAnswer();
    expect(dialog).toHaveAccessibleDescription(/^12,00\ssc de Milho, saída de 07\/10\/2026\.$/);
    await waitFor(() => expect(within(dialog).getByRole("radio", { name: "Uso próprio" })).toHaveFocus());
    for (const radio of within(dialog).getAllByRole("radio")) expect(radio).not.toBeChecked();

    await save(dialog);
    expect(await within(dialog).findByText("Escolha para que o grão saiu.")).toBeInTheDocument();
    expect(within(dialog).getByText("Informe o motivo.")).toBeInTheDocument();
    expect(bodies).toEqual([]);

    await fill(dialog);
    await userEvent.click(within(dialog).getByRole("combobox", { name: /^Quem recebeu/ }));
    await userEvent.click(await screen.findByRole("option", { name: /^Maria/ }));
    await save(dialog);
    await waitFor(() => expect(success).toHaveBeenCalledWith("Resposta salva."));
    expect(bodies).toEqual([
      {
        id: waiting.id,
        version: 1,
        purpose: "donation",
        reason: "Festa da comunidade",
        recipient_id: PRODUCER_ID,
      },
    ]);
    expect(await screen.findByText("Festa da comunidade")).toBeInTheDocument();
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(screen.queryByRole("button", { name: ANSWER })).not.toBeInTheDocument();
  });

  it("corrects an answer, and takes out who received it", async () => {
    servePartners([aPartner({ id: PRODUCER_ID, name: "Maria" })]);
    serveCompanyWithdrawals(() => [answered]);
    const bodies = serveAnswer(saved);
    renderPage(<CompanyWithdrawalsPage />);
    await userEvent.click(await screen.findByRole("button", { name: MENU }));
    const menu = await screen.findByRole("menu");
    expect(within(menu).getAllByRole("menuitem").map((item) => [item.textContent, item.getAttribute("href")])).toEqual([
      ["Corrigir resposta", null],
      ["Ver ticket", `/balanca/tickets/${TICKET_ID}`],
      ["Ver movimento", `/estoque/movimentos/${MOVEMENT_ID}`],
      ["Ver histórico", expect.stringContaining(answered.id)],
    ]);
    await userEvent.click(within(menu).getByRole("menuitem", { name: "Corrigir resposta" }));
    const dialog = await screen.findByRole("dialog", { name: "Corrigir resposta" });
    expect(within(dialog).getByRole("radio", { name: "Doação" })).toBeChecked();
    expect(within(dialog).getByRole("textbox", { name: "Motivo" })).toHaveValue("Festa da comunidade");
    await waitFor(() =>
      expect(within(dialog).getByRole("combobox", { name: /^Quem recebeu/ })).toHaveTextContent("Maria"),
    );
    await userEvent.click(within(dialog).getByRole("radio", { name: "Amostra" }));
    await userEvent.click(within(dialog).getByRole("button", { name: "Limpar quem recebeu" }));
    await save(dialog);
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies).toEqual([
      { id: answered.id, version: 3, purpose: "sample", reason: "Festa da comunidade", recipient_id: null },
    ]);
  });

  it.each([
    [409, "conflict", "Outra pessoa já respondeu. Atualize a página."],
    [422, "company_withdrawal_ended", "Esta retirada já virou venda ou foi desfeita."],
  ])("keeps the window with the server's sentence and a way to refresh (%i %s)", async (status, code, message) => {
    const withdrawals = serveCompanyWithdrawals(() => [waiting]);
    serveAnswer(() => Response.json(errorBody(code, message), { status }));
    renderPage(<CompanyWithdrawalsPage />);
    const dialog = await openAnswer();
    await fill(dialog);
    await save(dialog);
    expect(await within(dialog).findByText(message)).toBeInTheDocument();
    expect(within(dialog).getByRole("textbox", { name: "Motivo" })).toHaveValue("Festa da comunidade");
    const before = withdrawals.queries.length;
    await userEvent.click(within(dialog).getByRole("button", { name: "Atualizar" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    await waitFor(() => expect(withdrawals.queries.length).toBeGreaterThan(before));
  });

  it("puts a refused reason on its field", async () => {
    serveCompanyWithdrawals(() => [waiting]);
    serveAnswer(() =>
      Response.json(errorBody("invalid", "O motivo deve ter no máximo 200 caracteres.", "reason"), { status: 422 }),
    );
    renderPage(<CompanyWithdrawalsPage />);
    const dialog = await openAnswer();
    await fill(dialog);
    await save(dialog);
    const reason = within(dialog).getByRole("textbox", { name: "Motivo" });
    await waitFor(() => expect(reason).toBeInvalid());
    expect(reason).toHaveAccessibleDescription(/O motivo deve ter no máximo 200 caracteres\./);
  });

  it("empties who received it when that partner is gone, and keeps the rest", async () => {
    servePartners([aPartner({ id: PRODUCER_ID, name: "Maria" })]);
    serveCompanyWithdrawals(() => [answered]);
    const bodies = serveAnswer((attempt) =>
      attempt === 1 ? Response.json(errorBody("not_found", "Registro não encontrado."), { status: 404 }) : saved(),
    );
    renderPage(<CompanyWithdrawalsPage />);
    const dialog = await openCorrection();
    await save(dialog);
    expect(
      await within(dialog).findByText("Este parceiro não foi encontrado. Escolha outro ou deixe em branco."),
    ).toBeInTheDocument();
    expect(within(dialog).getByRole("textbox", { name: "Motivo" })).toHaveValue("Festa da comunidade");
    await save(dialog);
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(bodies).toEqual([
      expect.objectContaining({ recipient_id: PRODUCER_ID }),
      expect.objectContaining({ recipient_id: null }),
    ]);
  });

  it("closes the window and reads the list again when the withdrawal is gone", async () => {
    let rows = [waiting];
    serveCompanyWithdrawals(() => rows);
    serveAnswer(() => {
      rows = [];
      return Response.json(errorBody("not_found", "Registro não encontrado."), { status: 404 });
    });
    renderPage(<CompanyWithdrawalsPage />);
    const dialog = await openAnswer();
    await fill(dialog);
    await save(dialog);
    expect(await screen.findByRole("heading", { name: "Nenhuma retirada da companhia" })).toBeInTheDocument();
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  });

  it("filters by its own situations, and ignores one that belongs to the sales", async () => {
    const withdrawals = serveCompanyWithdrawals(() => []);
    renderPage(<CompanyWithdrawalsPage />, { searchParams: "?situacao=pending&comprador=b1" });
    expect(await screen.findByRole("heading", { name: "Nenhuma retirada da companhia" })).toBeInTheDocument();
    for (const query of withdrawals.queries) {
      expect(query.has("status")).toBe(false);
      expect(query.has("partner")).toBe(false);
    }
    expect(screen.queryByText(/^Total:/)).not.toBeInTheDocument();
    expect(lastQuery(withdrawals).has("from")).toBe(true);
    await userEvent.click(screen.getByRole("combobox", { name: "Situação: Todas" }));
    expect((await screen.findAllByRole("option")).map((option) => option.textContent)).toEqual([
      "Todas",
      "Sem motivo",
      "Com motivo",
      "Virou venda",
      "Desfeita",
    ]);
    await userEvent.click(screen.getByRole("option", { name: "Sem motivo" }));
    await waitFor(() => {
      expect(lastQuery(withdrawals).get("status")).toBe("waiting");
      expect(lastQuery(withdrawals).has("from")).toBe(false);
    });
    expect(
      await screen.findByText("Nenhuma retirada da companhia está sem motivo no período e nos filtros escolhidos."),
    ).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Período: Todo o período" })).toBeInTheDocument();
  });

  it("keeps the period chosen together with the ones without a reason", async () => {
    setViewportWidth(375);
    const withdrawals = serveCompanyWithdrawals(() => []);
    renderPage(<CompanyWithdrawalsPage />);
    const bar = await screen.findByRole("group", { name: "Filtros da lista" });
    await userEvent.click(within(bar).getByRole("button", { name: /^Filtros/ }));
    const sheet = await screen.findByRole("dialog", { name: "Filtros" });
    await userEvent.click(within(sheet).getByRole("combobox", { name: "Situação: Todas" }));
    await userEvent.click(await screen.findByRole("option", { name: "Sem motivo" }));
    await userEvent.click(within(sheet).getByRole("button", { name: "Período: Últimos 30 dias" }));
    await userEvent.click(await screen.findByRole("radio", { name: "Este mês" }));
    await userEvent.click(within(sheet).getByRole("button", { name: "Aplicar" }));
    await waitFor(() => {
      expect(lastQuery(withdrawals).get("status")).toBe("waiting");
      expect(lastQuery(withdrawals).get("from")).toMatch(/-01$/);
    });
  });

  it("opens with only the withdrawal of a movement, of any day", async () => {
    const withdrawals = serveCompanyWithdrawals(() => [answered]);
    renderPage(<CompanyWithdrawalsPage />, { searchParams: `?movimento=${MOVEMENT_ID}` });
    expect(await screen.findByRole("button", { name: "Só deste movimento (remover filtro)" })).toBeInTheDocument();
    expect(lastQuery(withdrawals).get("movement_id")).toBe(MOVEMENT_ID);
    expect(lastQuery(withdrawals).has("from")).toBe(false);
  });

  it("marks what became a sale or was undone, with nothing left to answer and no cost", async () => {
    serveCompanyWithdrawals(() => [
      { ...waiting, status: "sold", cost: 141_600 },
      { ...answered, status: "undone" },
    ]);
    const first = renderPage(<CompanyWithdrawalsPage />);
    const table = await screen.findByRole("table", { name: "Lista de retiradas da companhia" });
    expect(within(table).getByText("Virou venda")).toBeInTheDocument();
    expect(within(table).getByText("Desfeita")).toBeInTheDocument();
    expect(within(table).getByRole("columnheader", { name: "Custo" })).toBeInTheDocument();
    expect(table).not.toHaveTextContent(/R\$|sem compras com preço/);
    expect(within(table).queryByRole("button", { name: /^Responder/ })).not.toBeInTheDocument();
    await userEvent.click(within(table).getByRole("button", { name: MENU }));
    const menu = await screen.findByRole("menu");
    expect(within(menu).queryByRole("menuitem", { name: "Corrigir resposta" })).not.toBeInTheDocument();
    first.unmount();

    renderPage(<CompanyWithdrawalsPage />, { searchParams: "?situacao=undone" });
    expect(await screen.findByText("Total: 40,00 sc")).toBeInTheDocument();
  });

  it("speaks of the farm in a farm, with no cost: it buys no grain", async () => {
    let rows = [{ ...answered, cost: null }, waiting];
    serveCompanyWithdrawals(() => rows, { quantity: sacks(52), cost: null, quantity_without_cost: sacks(52) });
    const first = renderPage(<CompanyWithdrawalsPage />, { company: farmCompany });
    expect(await screen.findByRole("table", { name: "Lista de retiradas da fazenda" })).toBeInTheDocument();
    expect(screen.getByRole("heading", { level: 1, name: "Retiradas da fazenda" })).toBeInTheDocument();
    expect(
      within(screen.getByRole("navigation", { name: "Vendas" })).getByRole("link", { name: "Retiradas da fazenda" }),
    ).toHaveAttribute("href", "/comercial/vendas/retiradas");
    expect(screen.getByText("Total: 52,00 sc")).toBeInTheDocument();
    expect(document.body).not.toHaveTextContent(/companhia|custo|sem compras com preço/i);
    first.unmount();

    rows = [];
    renderPage(<CompanyWithdrawalsPage />, { company: farmCompany });
    expect(await screen.findByRole("heading", { name: "Nenhuma retirada da fazenda" })).toBeInTheDocument();
    expect(document.body).not.toHaveTextContent(/companhia/i);
  });

  it("shows the same on a phone of 320 px, with nothing for a screen reader to trip on", async () => {
    setViewportWidth(320);
    serveCompanyWithdrawals(() => [answered, waiting]);
    renderPage(<CompanyWithdrawalsPage />);
    expect(await screen.findByRole("button", { name: ANSWER })).toBeInTheDocument();
    expect(screen.queryByRole("table")).not.toBeInTheDocument();
    expect(screen.getByText("Festa da comunidade")).toBeInTheDocument();
    expect(screen.getByText("Sem motivo")).toBeInTheDocument();
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("offers to try again when the list does not load", async () => {
    let fail = true;
    server.use(
      http.get("/company-withdrawals", ({ response }) =>
        fail
          ? response.untyped(Response.json(errorBody("internal", "Algo deu errado."), { status: 500 }))
          : response(200).json({
              data: [answered],
              meta: {
                page: 1,
                per_page: 20,
                total: 1,
                totals: { quantity: answered.quantity, cost: answered.cost, quantity_without_cost: 0 },
              },
            }),
      ),
    );
    renderPage(<CompanyWithdrawalsPage />);
    const retry = await screen.findByRole("button", { name: "Tentar de novo" });
    fail = false;
    await userEvent.click(retry);
    expect(await screen.findByText("Festa da comunidade")).toBeInTheDocument();
  });

  it("opens only for who may see the sales, and asks the server nothing for the others", async () => {
    const withdrawals = serveCompanyWithdrawals(() => [answered]);
    renderPage(<CompanyWithdrawalsPage />, { membership: restrictedTo("withdrawal:read", "finance_report:read") });
    expect(await screen.findByRole("heading", { name: "Sem permissão para ver esta página" })).toBeInTheDocument();
    expect(withdrawals.queries).toEqual([]);
  });
});
