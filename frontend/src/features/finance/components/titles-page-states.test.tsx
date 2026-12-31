import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse } from "msw";
import { describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { addDays, todayInBrasilia } from "@/lib/period";
import { errorBody } from "@/test/factories";
import { setViewportWidth } from "@/test/match-media";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { restrictedTo } from "@/test/render";

import { aCategory, aSettlement, aTitle, anAccount, anInstallment } from "../test/factories";
import { lastQuery, renderPage, serveAccounts, serveCategories, serveTitles } from "../test/helpers";
import { TitlesPage } from "./titles-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const OPEN_RECEIVABLE = aTitle({
  id: "01960000-0000-7000-8000-0000000001a9",
  kind: "receivable",
  description: "Venda de Soja em 14/10/2026",
  partner_name: "Cooperativa Sul",
  category_name: "Venda de grão",
  origin: "sale",
  origin_id: "01960000-0000-7000-8000-000000000301",
  origin_status: "priced",
  amount: 12_000_000,
  open_amount: 4_200_000,
  status: "partial",
  next_due_on: "2026-12-10",
  installments: [
    anInstallment({ number: 1, due_on: "2026-11-10", amount: 7_800_000, settled: 7_800_000, open: 0, status: "settled" }),
    anInstallment({ number: 2, due_on: "2026-12-10", amount: 4_200_000, open: 4_200_000 }),
  ],
});

function setup(rows = [aTitle()], overdue = { count: 0, amount: 0 }) {
  serveAccounts([anAccount()]);
  serveCategories([aCategory()]);
  return serveTitles(() => rows, { totals: { open_amount: 184_000, overdue_amount: 0 }, overdue });
}

function plain(element: HTMLElement): string {
  return (element.textContent ?? "").replace(/\u00a0/g, " ");
}

describe("TitlesPage: the filters", () => {
  it("sends the API's value for each situation and sends no status for Todas", async () => {
    const titles = setup();
    renderPage(<TitlesPage kind="payable" />);
    await screen.findByRole("table");

    await userEvent.click(screen.getByRole("combobox", { name: "Situação: Em aberto" }));
    expect(screen.getAllByRole("option").map((option) => option.textContent)).toEqual([
      "Em aberto",
      "Vencidas",
      "Pagas",
      "Estornadas",
      "Todas",
    ]);
    await userEvent.click(screen.getByRole("option", { name: "Pagas" }));
    await waitFor(() => expect(lastQuery(titles).get("status")).toBe("settled"));
    expect(screen.queryByText(/^Em aberto R\$/)).not.toBeInTheDocument();

    await userEvent.click(screen.getByRole("combobox", { name: "Situação: Pagas" }));
    await userEvent.click(screen.getByRole("option", { name: "Todas" }));
    await waitFor(() => expect(lastQuery(titles).has("status")).toBe(false));
    expect(screen.getByRole("combobox", { name: "Situação: Todas" })).toBeInTheDocument();
  });

  it("names the situation of a receber with Recebidas", async () => {
    setup([OPEN_RECEIVABLE]);
    renderPage(<TitlesPage kind="receivable" />);
    await screen.findByRole("table");

    await userEvent.click(screen.getByRole("combobox", { name: "Situação: Em aberto" }));
    expect(screen.getByRole("option", { name: "Recebidas" })).toBeInTheDocument();
    expect(screen.queryByRole("option", { name: "Pagas" })).not.toBeInTheDocument();
  });

  it("filters a receber by Estornadas, apart from Recebidas", async () => {
    const titles = setup([OPEN_RECEIVABLE]);
    renderPage(<TitlesPage kind="receivable" />);
    await screen.findByRole("table");

    await userEvent.click(screen.getByRole("combobox", { name: "Situação: Em aberto" }));
    await userEvent.click(screen.getByRole("option", { name: "Estornadas" }));

    await waitFor(() => expect(lastQuery(titles).get("status")).toBe("reversed"));
    expect(screen.queryByText(/^Em aberto R\$/)).not.toBeInTheDocument();
  });

  it("filters a pagar by Estornadas, the bills of undone operations", async () => {
    const titles = setup();
    renderPage(<TitlesPage kind="payable" />);
    await screen.findByRole("table");

    await userEvent.click(screen.getByRole("combobox", { name: "Situação: Em aberto" }));
    await userEvent.click(screen.getByRole("option", { name: "Estornadas" }));

    await waitFor(() => expect(lastQuery(titles).get("status")).toBe("reversed"));
  });

  it("sends the due-date period as dates and explains it in the period popover", async () => {
    const titles = setup();
    renderPage(<TitlesPage kind="payable" />);
    await screen.findByRole("table");

    await userEvent.click(screen.getByRole("button", { name: /Todo o período/ }));
    expect(screen.getAllByRole("radio").map((option) => option.textContent)).toEqual([
      "Hoje",
      "Amanhã",
      "Próximos 7 dias",
      "Próximos 30 dias",
      "Este mês",
      "Todo o período",
      "Personalizado",
    ]);
    await userEvent.click(screen.getByRole("radio", { name: "Próximos 7 dias" }));

    await waitFor(() => expect(lastQuery(titles).get("from")).toBe(todayInBrasilia()));
    expect(lastQuery(titles).get("to")).toBe(addDays(todayInBrasilia(), 6));
    await userEvent.click(screen.getByRole("button", { name: /Vencimento: Próximos 7 dias/ }));
    expect(await screen.findByText("Mostra as contas com alguma parcela que vence no período.")).toBeInTheDocument();
  });

  it("goes back to page 1 when a filter changes", async () => {
    const titles = setup();
    renderPage(<TitlesPage kind="payable" />, { searchParams: "?pagina=3" });
    await screen.findByRole("table");

    await userEvent.click(screen.getByRole("combobox", { name: "Situação: Em aberto" }));
    await userEvent.click(screen.getByRole("option", { name: "Vencidas" }));

    await waitFor(() => expect(lastQuery(titles).get("status")).toBe("overdue"));
    expect(lastQuery(titles).get("page")).toBe("1");
  });

  it("offers the origins of a receber and sends the chosen one", async () => {
    const titles = setup([OPEN_RECEIVABLE]);
    renderPage(<TitlesPage kind="receivable" />);
    await screen.findByRole("table");

    await userEvent.click(screen.getByRole("button", { name: /^Mais filtros/ }));
    await userEvent.click(screen.getByRole("combobox", { name: "Origem: Todas" }));
    expect(screen.getAllByRole("option").map((option) => option.textContent)).toEqual([
      "Todas",
      "Manual",
      "Venda",
      "Fixação",
      "Retirada",
      "Acerto entre companhias",
    ]);
    await userEvent.click(screen.getByRole("option", { name: "Fixação" }));
    await waitFor(() => expect(lastQuery(titles).get("origin")).toBe("fixation"));
  });

  it("offers the origins of a pagar", async () => {
    setup();
    renderPage(<TitlesPage kind="payable" />);
    await screen.findByRole("table");

    await userEvent.click(screen.getByRole("button", { name: /^Mais filtros/ }));
    await userEvent.click(screen.getByRole("combobox", { name: "Origem: Todas" }));
    expect(screen.getAllByRole("option").map((option) => option.textContent)).toEqual([
      "Todas",
      "Manual",
      "Compra de grão",
      "Frete",
      "Compra de insumos",
      "Comissão de corretagem",
      "Imposto retido",
      "Pagamento a funcionário",
      "Acerto entre companhias",
    ]);
  });

  it("filters the pagar by the employee payment origin", async () => {
    const titles = setup();
    renderPage(<TitlesPage kind="payable" />);
    await screen.findByRole("table");

    await userEvent.click(screen.getByRole("button", { name: /^Mais filtros/ }));
    await userEvent.click(screen.getByRole("combobox", { name: "Origem: Todas" }));
    await userEvent.click(screen.getByRole("option", { name: "Pagamento a funcionário" }));
    await waitFor(() => expect(lastQuery(titles).get("origin")).toBe("employee_payment"));
  });

  it("shows the conta of one origin even when it is already settled", async () => {
    const titles = setup();
    renderPage(<TitlesPage kind="payable" />, { searchParams: "?origem=freight&origem_id=f1" });
    await screen.findByRole("table");

    const list = titles.queries.find((query) => query.get("per_page") === "20");
    expect(list?.get("origin_id")).toBe("f1");
    expect(list?.has("status")).toBe(false);
    expect(list?.has("from")).toBe(false);
  });
});

describe("TitlesPage: a filter by a category the member can't find", () => {
  it("says so in the chip, with a way to remove it", async () => {
    setup();
    renderPage(<TitlesPage kind="payable" />, { searchParams: "?categoria=01960000-0000-7000-8000-0000000000f9" });

    await userEvent.click(await screen.findByRole("button", { name: "Categoria: não encontrada (remover filtro)" }));
    await waitFor(() => expect(screen.queryByRole("button", { name: /^Categoria:/ })).not.toBeInTheDocument());
  });
});

describe("TitlesPage: the strip and the totals", () => {
  it("writes the strip of a receber in its own words", async () => {
    setup([OPEN_RECEIVABLE], { count: 2, amount: 1_200_000 });
    renderPage(<TitlesPage kind="receivable" />);

    expect(await screen.findByRole("heading", { level: 2, name: "Contas que precisam de você" })).toBeInTheDocument();
    expect(plain(screen.getByText(/estão vencidas/))).toBe(
      "2 contas a receber estão vencidas, num total de R$ 12.000,00.",
    );
  });

  it("writes the strip of one conta in the singular", async () => {
    setup([aTitle()], { count: 1, amount: 184_000 });
    renderPage(<TitlesPage kind="receivable" />);

    expect(plain(await screen.findByText(/está vencida/))).toBe(
      "1 conta a receber está vencida, num total de R$ 1.840,00.",
    );
  });

  it("draws no strip and still lists the contas when the count fails", async () => {
    serveAccounts([anAccount()]);
    serveCategories([aCategory()]);
    server.use(
      http.get("/titles", ({ request, response }) => {
        const query = new URL(request.url).searchParams;
        if (query.get("status") === "overdue" && query.get("per_page") === "1") {
          return response(500).json(errorBody("internal", "Erro interno. Tente novamente."));
        }
        return response(200).json({
          data: [aTitle()],
          meta: { page: 1, per_page: 20, total: 1, totals: { open_amount: 184_000, overdue_amount: 0 } },
        });
      }),
    );
    renderPage(<TitlesPage kind="payable" />);

    expect(await screen.findByRole("link", { name: "Energia de setembro" })).toBeInTheDocument();
    expect(screen.queryByRole("heading", { name: "Contas que precisam de você" })).not.toBeInTheDocument();
  });

  it("shows Em aberto R$ 0,00 with no Vencido when nothing is overdue", async () => {
    serveAccounts([anAccount()]);
    serveCategories([aCategory()]);
    serveTitles(() => [aTitle()], { totals: { open_amount: 0, overdue_amount: 0 } });
    renderPage(<TitlesPage kind="payable" />);

    expect(plain(await screen.findByText(/^Em aberto R\$/))).toBe("Em aberto R$ 0,00 (na única conta do filtro)");
  });

  it("shows a dash and R$ 0,00 for a settled conta", async () => {
    setup([
      aTitle({
        status: "settled",
        open_amount: 0,
        settled_amount: 184_000,
        next_due_on: null,
        installments: [anInstallment({ settled: 184_000, open: 0, status: "settled" })],
      }),
    ]);
    renderPage(<TitlesPage kind="payable" />, { searchParams: "?situacao=settled" });

    const table = await screen.findByRole("table", { name: "Lista de contas a pagar" });
    const row = within(table).getByRole("link", { name: "Energia de setembro" }).closest("tr");
    expect(row).not.toBeNull();
    if (!row) return;
    expect(within(row).getByText("—")).toBeInTheDocument();
    expect(within(row).getByText("Paga")).toBeInTheDocument();
    expect(row.textContent?.replace(/\u00a0/g, " ")).toContain("R$ 0,00");
  });
});

describe("TitlesPage: states", () => {
  it("shows the empty list of a receber with its words", async () => {
    serveAccounts([anAccount()]);
    serveCategories([aCategory()]);
    server.use(
      http.get("/titles", ({ request, response }) => {
        const query = new URL(request.url).searchParams;
        const total = query.get("per_page") === "1" && !query.has("status") ? 1 : 0;
        return response(200).json({
          data: [],
          meta: { page: 1, per_page: 20, total, totals: { open_amount: 0, overdue_amount: 0 } },
        });
      }),
    );
    renderPage(<TitlesPage kind="receivable" />);

    expect(await screen.findByRole("heading", { name: "Nenhuma conta em aberto" })).toBeInTheDocument();
    expect(
      screen.getByText(
        "Tudo o que a companhia tinha para receber foi recebido. As contas já recebidas aparecem em “Situação: Recebidas”.",
      ),
    ).toBeInTheDocument();
    for (const link of screen.getAllByRole("link", { name: "Nova conta a receber" })) {
      expect(link).toHaveAttribute("href", "/financeiro/contas-a-receber/nova");
    }
  });

  it("shows a network failure with a retry", async () => {
    serveAccounts([anAccount()]);
    serveCategories([aCategory()]);
    let failing = true;
    server.use(
      http.get("/titles", ({ request, response }) => {
        const query = new URL(request.url).searchParams;
        if (query.get("per_page") === "1") {
          return response(200).json({
            data: [],
            meta: { page: 1, per_page: 1, total: 0, totals: { open_amount: 0, overdue_amount: 0 } },
          });
        }
        if (failing) return HttpResponse.error();
        return response(200).json({
          data: [aTitle()],
          meta: { page: 1, per_page: 20, total: 1, totals: { open_amount: 184_000, overdue_amount: 0 } },
        });
      }),
    );
    renderPage(<TitlesPage kind="payable" />);

    expect(
      await screen.findByText("Sem conexão com o servidor. Confira a internet e tente de novo."),
    ).toBeInTheDocument();
    failing = false;
    await userEvent.click(screen.getByRole("button", { name: "Tentar de novo" }));
    expect(await screen.findByRole("link", { name: "Energia de setembro" })).toBeInTheDocument();
  });

  it("shows the forbidden state when the API answers 403", async () => {
    serveAccounts([anAccount()]);
    server.use(
      http.get("/titles", ({ response }) =>
        response(403).json(errorBody("forbidden", "Você não tem permissão para esta ação.")),
      ),
    );
    renderPage(<TitlesPage kind="payable" />);

    expect(await screen.findByRole("heading", { name: "Sem permissão para ver esta página" })).toBeInTheDocument();
  });

  it("replaces the pickers the member may not read and keeps the other filters", async () => {
    setup();
    renderPage(<TitlesPage kind="payable" />, { membership: restrictedTo("title:read") });
    await screen.findByRole("table");

    expect(screen.getByText("Você não tem permissão para ver os parceiros.")).toBeInTheDocument();
    expect(screen.getByRole("combobox", { name: "Situação: Em aberto" })).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: /^Mais filtros/ }));
    expect(screen.getByText("Você não tem permissão para ver as categorias.")).toBeInTheDocument();
    expect(screen.getByRole("combobox", { name: "Origem: Todas" })).toBeInTheDocument();
  });

  it("offers a reader only Ver conta, and no create button", async () => {
    setup();
    renderPage(<TitlesPage kind="payable" />, { membership: restrictedTo("title:read") });

    await userEvent.click(await screen.findByRole("button", { name: "Ações da conta Energia de setembro" }));
    const menu = await screen.findByRole("menu");
    expect(within(menu).getAllByRole("menuitem").map((item) => item.textContent)).toEqual(["Ver conta"]);
    expect(screen.queryByRole("link", { name: "Nova conta a pagar" })).not.toBeInTheDocument();
  });

  it("hides the baixa from a conta that is already settled", async () => {
    setup([
      aTitle({
        status: "settled",
        open_amount: 0,
        settled_amount: 184_000,
        installments: [anInstallment({ settled: 184_000, open: 0, status: "settled" })],
      }),
    ]);
    renderPage(<TitlesPage kind="payable" />, { searchParams: "?situacao=todas" });

    await userEvent.click(await screen.findByRole("button", { name: "Ações da conta Energia de setembro" }));
    const menu = await screen.findByRole("menu");
    expect(within(menu).queryByRole("menuitem", { name: /Dar baixa/ })).not.toBeInTheDocument();
  });

  it("marks a conta kept by an undone operation with the badge Desfeita", async () => {
    setup([aTitle({ origin: "purchase", origin_id: "o1", origin_status: "reverted" })]);
    renderPage(<TitlesPage kind="payable" />);

    const table = await screen.findByRole("table");
    expect(within(table).getByText("Desfeita")).toBeInTheDocument();
  });

  it("lists the source of a generated conta as a link in the last column", async () => {
    setup([aTitle({ origin: "freight", origin_id: "f1", origin_status: "registered" })]);
    renderPage(<TitlesPage kind="payable" />);

    const table = await screen.findByRole("table");
    expect(within(table).getAllByRole("link", { name: "Frete" })[0]).toHaveAttribute(
      "href",
      "/financeiro/fretes/f1",
    );
  });

  it("shows the origin of a fixação as plain text", async () => {
    setup([OPEN_RECEIVABLE, { ...OPEN_RECEIVABLE, id: "x2", origin: "fixation", origin_id: "fx1" }]);
    renderPage(<TitlesPage kind="receivable" />);

    const table = await screen.findByRole("table");
    expect(within(table).getAllByText("Fixação").length).toBeGreaterThan(0);
    expect(within(table).queryByRole("link", { name: "Fixação" })).not.toBeInTheDocument();
  });
});

describe("TitlesPage: the baixa from a row", () => {
  it("gives the baixa, says so, and keeps the keyboard focus on the page when the row leaves the list", async () => {
    let settled = false;
    serveAccounts([anAccount()]);
    serveCategories([aCategory()]);
    serveTitles(() => (settled ? [] : [aTitle()]), { totals: { open_amount: 184_000, overdue_amount: 0 } });
    server.use(
      http.post("/settlements", ({ response }) => {
        settled = true;
        return response(201).json({ data: aSettlement() });
      }),
    );
    const success = vi.spyOn(notify, "success");
    renderPage(<TitlesPage kind="payable" />);

    await userEvent.click(await screen.findByRole("button", { name: "Ações da conta Energia de setembro" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Dar baixa em Energia de setembro" }));
    const dialog = await screen.findByRole("dialog", { name: "Dar baixa em Energia de setembro" });
    await waitFor(() => expect(within(dialog).getByRole("combobox", { name: "Pagar com" })).toHaveTextContent("Sicredi Principal"));
    await userEvent.click(within(dialog).getByRole("button", { name: "Dar baixa" }));

    await waitFor(() => expect(success).toHaveBeenCalledWith("Baixa registrada."));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    await waitFor(() => expect(screen.queryByRole("link", { name: "Energia de setembro" })).not.toBeInTheDocument());
    expect(document.activeElement).not.toBe(document.body);
    expect(screen.getByRole("heading", { level: 1, name: "Contas a pagar" })).toHaveFocus();
  });
});

describe("TitlesPage: on a phone", () => {
  it("keeps every filter in the sheet", async () => {
    setViewportWidth(360);
    setup();
    renderPage(<TitlesPage kind="payable" />);
    await screen.findByRole("link", { name: "Energia de setembro" });

    expect(screen.queryByRole("combobox", { name: "Situação: Em aberto" })).not.toBeInTheDocument();
    expect(screen.queryByRole("combobox", { name: "Origem: Todas" })).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Filtros" }));
    const sheet = await screen.findByRole("dialog", { name: "Filtros" });
    expect(within(sheet).getByRole("button", { name: /Todo o período/ })).toBeInTheDocument();
    expect(within(sheet).getByRole("combobox", { name: "Situação: Em aberto" })).toBeInTheDocument();
    expect(within(sheet).getByRole("combobox", { name: "Origem: Todas" })).toBeInTheDocument();
    expect(within(sheet).getByRole("combobox", { name: "Categoria: Todas" })).toBeInTheDocument();
    expect(within(sheet).getByRole("combobox", { name: "Parceiro: Todos" })).toBeInTheDocument();
  });
});
