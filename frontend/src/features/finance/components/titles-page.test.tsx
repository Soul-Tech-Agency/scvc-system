import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { aMachine, serveMachines } from "@/features/farming/test/helpers";
import { notify } from "@/lib/notify";
import { aHarvest, errorBody } from "@/test/factories";
import { setViewportWidth } from "@/test/match-media";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { restrictedTo } from "@/test/render";

import { NOT_CHARGED_KIND_TEXTS } from "../lib/not-charged-texts";
import {
  PLANTING_ID,
  REQUEST_EXPENSE,
  aCategory,
  aPlanting,
  aTitle,
  anAccount,
  anInstallment,
} from "../test/factories";
import {
  farmCompany,
  lastQuery,
  renderPage,
  serveAccounts,
  serveCategories,
  serveHarvests,
  servePlantings,
  serveTitles,
} from "../test/helpers";
import { TitlesPage } from "./titles-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const energy = aTitle({ overdue: true, next_due_on: "2026-10-02", installments: [anInstallment({ due_on: "2026-10-02", overdue: true })] });
const soy = aTitle({
  id: "01960000-0000-7000-8000-0000000001a2",
  description: "Compra de Soja em 14/10/2026",
  partner_name: "João da Silva",
  category_name: "Compra de grão",
  origin: "purchase",
  origin_id: "01960000-0000-7000-8000-000000000201",
  origin_status: "priced",
  amount: 2_196_000,
  settled_amount: 1_098_000,
  open_amount: 1_098_000,
  status: "partial",
  has_settlements: true,
  next_due_on: "2026-11-10",
  installments: [
    anInstallment({ number: 1, due_on: "2026-10-10", amount: 1_098_000, settled: 1_098_000, open: 0, status: "settled" }),
    anInstallment({ number: 2, due_on: "2026-11-10", amount: 1_098_000, open: 1_098_000 }),
  ],
});

function setup(rows = [energy, soy], overdue = { count: 1, amount: 184_000 }) {
  serveAccounts([anAccount()]);
  serveCategories([aCategory()]);
  return serveTitles(() => rows, { totals: { open_amount: 1_282_000, overdue_amount: 184_000 }, overdue });
}

function plain(element: HTMLElement): string {
  return (element.textContent ?? "").replace(/ /g, " ");
}

async function openMenu(description: string) {
  await userEvent.click(await screen.findByRole("button", { name: `Ações da conta ${description}` }));
  return screen.findByRole("menu");
}

describe("TitlesPage", () => {
  it("cuts a long description in the list and in the name of the menu", async () => {
    setup([aTitle({ description: "a".repeat(300) })]);
    renderPage(<TitlesPage kind="payable" />);
    const cut = `${"a".repeat(200)}…`;
    expect(await screen.findByRole("link", { name: cut })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: `Ações da conta ${cut}` })).toBeInTheDocument();
  });

  it("lists what is not settled yet, most urgent first, with the totals and the strip", async () => {
    const titles = setup();
    renderPage(<TitlesPage kind="payable" />);

    expect(screen.getByRole("heading", { level: 1, name: "Contas a pagar" })).toBeInTheDocument();
    const table = await screen.findByRole("table", { name: "Lista de contas a pagar" });
    expect(within(table).getByRole("link", { name: "Energia de setembro" })).toHaveAttribute(
      "href",
      "/financeiro/contas-a-pagar/01960000-0000-7000-8000-0000000001a1",
    );
    expect(within(table).getByText("CPFL · Energia")).toBeInTheDocument();
    expect(within(table).getByText("Parcela 2 de 2")).toBeInTheDocument();
    expect(within(table).getByText("Vencida")).toBeInTheDocument();
    expect(within(table).getByText("Parcial")).toBeInTheDocument();
    const [, energy, purchase] = within(table).getAllByRole("row");
    expect(within(energy).queryByText(/^de/)).not.toBeInTheDocument();
    expect(plain(within(purchase).getByText(/^de/))).toBe("de R$ 21.960,00");
    expect(screen.getByText("2 contas")).toBeInTheDocument();
    expect(plain(screen.getByText(/^Em aberto R\$/))).toBe(
      "Em aberto R$ 12.820,00 · Vencido R$ 1.840,00 (nas 2 contas do filtro)",
    );
    expect(screen.getByRole("heading", { level: 2, name: "Contas que precisam de você" })).toBeInTheDocument();
    expect(plain(screen.getByText(/está vencida/))).toBe("1 conta a pagar está vencida, num total de R$ 1.840,00.");

    const list = titles.queries.find((query) => query.get("per_page") === "20");
    expect(list?.get("kind")).toBe("payable");
    expect(list?.get("status")).toBe("open");
    expect(list?.has("from")).toBe(false);

    await userEvent.click(screen.getByRole("button", { name: "Ver vencidas" }));
    await waitFor(() => expect(lastQuery(titles).get("status")).toBe("overdue"));
    expect(screen.queryByText(/está vencida/)).not.toBeInTheDocument();
    expect(screen.getByRole("combobox", { name: "Situação: Vencidas" })).toBeInTheDocument();
  });

  it("says why a generated conta or one with a baixa cannot be removed and offers the baixa", async () => {
    setup();
    renderPage(<TitlesPage kind="payable" />);

    const menu = await openMenu("Compra de Soja em 14/10/2026");
    const remove = within(menu).getByRole("menuitem", { name: /Remover/ });
    expect(remove).toHaveAttribute("aria-disabled", "true");
    expect(remove).toHaveAccessibleDescription("Vem de uma compra: desfaça a compra.");
    expect(within(menu).getByRole("menuitem", { name: "Ver origem" })).toHaveAttribute(
      "href",
      "/comercial/compras/01960000-0000-7000-8000-000000000201",
    );
    await userEvent.click(within(menu).getByRole("menuitem", { name: "Dar baixa em Compra de Soja em 14/10/2026" }));
    const dialog = await screen.findByRole("dialog", { name: "Dar baixa em Compra de Soja em 14/10/2026" });
    expect(within(dialog).getByText(/^Parcela 2 de 2 · vence 10\/11\/2026/)).toBeInTheDocument();
  });

  it("sends who can't reverse a baixa to who can, on Remover", async () => {
    setup([aTitle({ has_settlements: true, status: "partial" })]);
    renderPage(<TitlesPage kind="payable" />, { membership: restrictedTo("title:read", "title:delete") });
    const menu = await openMenu("Energia de setembro");
    expect(within(menu).getByRole("menuitem", { name: /Remover/ })).toHaveAccessibleDescription(
      "Peça a quem pode estornar as baixas antes.",
    );
  });

  it("shows 'Sem favorecido' on a payee-less conta", async () => {
    setup([aTitle({ partner_id: null, partner_name: null, category_name: "Energia" })]);
    renderPage(<TitlesPage kind="payable" />);
    expect((await screen.findAllByText(/^Sem favorecido · /)).length).toBeGreaterThan(0);
  });

  it("removes a manual conta and reloads the list", async () => {
    const success = vi.spyOn(notify, "success");
    let removed = false;
    serveAccounts([anAccount()]);
    serveCategories([aCategory()]);
    serveTitles(() => (removed ? [] : [aTitle()]));
    server.use(
      http.delete("/titles/{id}", ({ response }) => {
        removed = true;
        return response(200).json({ data: aTitle() });
      }),
    );
    renderPage(<TitlesPage kind="payable" />);

    const menu = await openMenu("Energia de setembro");
    await userEvent.click(within(menu).getByRole("menuitem", { name: "Remover" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Remover a conta Energia de setembro?" });
    expect(dialog).toHaveTextContent("Ela sai da lista de contas. Só é possível enquanto não tem baixa.");
    await userEvent.click(within(dialog).getByRole("button", { name: "Remover" }));
    await waitFor(() => expect(success).toHaveBeenCalledWith("Conta removida."));
    expect(await screen.findByRole("heading", { name: "Nenhuma conta a pagar ainda" })).toBeInTheDocument();
  });

  it("leads to the purchase request of the conta, and says in the removal that it waits for an expense again", async () => {
    setup([aTitle(REQUEST_EXPENSE)]);
    renderPage(<TitlesPage kind="payable" />);
    const menu = await openMenu("Energia de setembro");
    expect(within(menu).getByRole("menuitem", { name: "Ver pedido" })).toHaveAttribute(
      "href",
      `/comercial/compras/pedidos/${REQUEST_EXPENSE.purchase_request_id}`,
    );
    await userEvent.click(within(menu).getByRole("menuitem", { name: "Remover" }));
    expect(await screen.findByRole("alertdialog")).toHaveTextContent("O pedido 012/2026 volta para “Falta lançar”.");
  });

  it("doesn't offer the purchase request to who can't open it", async () => {
    setup([aTitle(REQUEST_EXPENSE)]);
    renderPage(<TitlesPage kind="payable" />, { membership: restrictedTo("title:read", "title:delete") });
    const menu = await openMenu("Energia de setembro");
    expect(within(menu).queryByRole("menuitem", { name: "Ver pedido" })).not.toBeInTheDocument();
  });

  it("shows the API's refusal inside the removal dialog", async () => {
    setup([aTitle()]);
    server.use(
      http.delete("/titles/{id}", ({ response }) =>
        response(422).json(errorBody("title_has_settlements", "A conta já tem baixas. Estorne as baixas antes.")),
      ),
    );
    renderPage(<TitlesPage kind="payable" />);
    const menu = await openMenu("Energia de setembro");
    await userEvent.click(within(menu).getByRole("menuitem", { name: "Remover" }));
    const dialog = await screen.findByRole("alertdialog");
    await userEvent.click(within(dialog).getByRole("button", { name: "Remover" }));
    expect(await within(dialog).findByText("A conta já tem baixas. Estorne as baixas antes.")).toBeInTheDocument();
  });

  it("tells an empty open list apart from a company with no conta at all", async () => {
    serveAccounts([anAccount()]);
    serveCategories([aCategory()]);
    serveTitles((query) => (query.get("per_page") === "1" && !query.get("status") ? [aTitle()] : []), {
      total: undefined,
    });
    server.use(
      http.get("/titles", ({ request, response }) => {
        const query = new URL(request.url).searchParams;
        const total = query.get("per_page") === "1" && !query.get("status") ? 3 : 0;
        return response(200).json({
          data: [],
          meta: { page: 1, per_page: Number(query.get("per_page")), total, totals: { open_amount: 0, overdue_amount: 0 } },
        });
      }),
    );
    renderPage(<TitlesPage kind="receivable" />, { membership: restrictedTo("title:read") });

    expect(await screen.findByRole("heading", { name: "Nenhuma conta em aberto" })).toBeInTheDocument();
    expect(
      screen.getByText(
        "Tudo o que a companhia tinha para receber foi recebido. As contas já recebidas aparecem em “Situação: Recebidas”.",
      ),
    ).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: /Nova conta a receber/ })).not.toBeInTheDocument();
  });

  it("offers to clear the filters when nothing matches", async () => {
    setup([]);
    renderPage(<TitlesPage kind="payable" />, { searchParams: "?situacao=settled" });
    expect(await screen.findByRole("heading", { name: "Nada encontrado" })).toBeInTheDocument();
    expect(screen.queryByText(/^Em aberto R\$/)).not.toBeInTheDocument();
    expect(screen.getByRole("combobox", { name: "Situação: Pagas" })).toBeInTheDocument();
  });

  it("filters by one origin with a chip that can be taken off", async () => {
    const titles = setup([energy]);
    renderPage(<TitlesPage kind="payable" />, {
      searchParams: "?origem=freight&origem_id=f1&situacao=todas",
    });
    await screen.findByRole("table");
    const list = titles.queries.find((query) => query.get("per_page") === "20");
    expect(list?.get("origin")).toBe("freight");
    expect(list?.get("origin_id")).toBe("f1");
    expect(list?.has("status")).toBe(false);
    await userEvent.click(screen.getByRole("button", { name: /Só esta origem: Frete/ }));
    await waitFor(() => expect(lastQuery(titles).has("origin_id")).toBe(false));
  });

  it("lists each conta as a block on a phone", async () => {
    setViewportWidth(360);
    setup();
    renderPage(<TitlesPage kind="payable" />);
    expect(await screen.findByRole("link", { name: "Compra de Soja em 14/10/2026" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /Filtros/ })).toBeInTheDocument();
    expect(plain(screen.getByText(/^Vence\s+· Parcela 2 de 2$/))).toBe("Vence 10/11/2026 · Parcela 2 de 2");
  });

  it.each([
    ["in the table", 1280],
    ["as a block on a phone", 360],
  ])("shows a bill nobody owes any more with nothing open, and no payment, %s", async (_, width) => {
    setViewportWidth(width);
    setup([
      {
        ...soy,
        origin_status: "reverted",
        open_amount: 0,
        next_due_on: null,
        no_longer_owed_amount: 1_098_000,
        installments: soy.installments.map((installment) => ({ ...installment, open: 0 })),
      },
    ]);
    renderPage(<TitlesPage kind="payable" />);
    expect(
      await screen.findByText("R$ 10.980,00 não são mais devidos. Estorne as baixas para fechar a conta."),
    ).toBeInTheDocument();
    expect(screen.getByText("Desfeita")).toBeInTheDocument();
    expect(screen.queryByText("Vencida")).not.toBeInTheDocument();
    expect(screen.queryByText(/^Vence /)).not.toBeInTheDocument();
    const menu = await openMenu(soy.description);
    expect(within(menu).getByRole("menuitem", { name: "Ver conta" })).toBeInTheDocument();
    expect(within(menu).queryByRole("menuitem", { name: /^Dar baixa/ })).not.toBeInTheDocument();
    expect(
      within(menu).queryByRole("menuitem", { name: NOT_CHARGED_KIND_TEXTS.payable.menuName(soy.description) }),
    ).not.toBeInTheDocument();
  });

  describe("a month's guide (#155, AC-35)", () => {
    const guide = aTitle({
      description: "Funrural retido em 11/2026 (guia 3)",
      origin: "monthly_withholding",
      amount: 29_340,
      reversed_amount: 9_780,
      open_amount: 19_560,
      installments: [anInstallment({ amount: 29_340, settled: 9_780, reversed: 9_780, open: 19_560 })],
    });

    it("says what left it by estorno under the total and what it has a mais beside the situation", async () => {
      setup([guide, { ...soy, status: "settled", open_amount: 0, difference_amount: 16_300 }, energy]);
      renderPage(<TitlesPage kind="payable" />);

      const table = await screen.findByRole("table", { name: "Lista de contas a pagar" });
      const [, reduced, paid, ordinary] = within(table).getAllByRole("row");
      const [total, open] = within(reduced).getAllByText("Estornado R$ 97,80");
      expect(plain(total.closest("td") as HTMLElement)).toBe("R$ 293,40Estornado R$ 97,80");
      expect(plain(open.closest("td") as HTMLElement)).toBe("R$ 195,60de R$ 293,40Estornado R$ 97,80");
      expect(within(reduced).getByText("Em aberto")).toBeInTheDocument();
      expect(within(paid).getByText("R$ 163,00 a mais")).toBeInTheDocument();
      expect(plain(ordinary)).not.toMatch(/Estornado|a mais/);
    });

    it("offers Editar while something is to pay, and never once it is Estornada", async () => {
      const emptied = aTitle({
        id: "01960000-0000-7000-8000-0000000001a3",
        description: "Funrural retido em 11/2026 (guia 2)",
        origin: "monthly_withholding",
        status: "reversed",
        amount: 16_300,
        reversed_amount: 16_300,
        open_amount: 0,
        next_due_on: null,
        installments: [
          anInstallment({ amount: 16_300, settled: 16_300, reversed: 16_300, open: 0, status: "reversed" }),
        ],
      });
      setup([guide, emptied]);
      renderPage(<TitlesPage kind="payable" />);

      const reduced = await openMenu(guide.description);
      expect(within(reduced).getByRole("menuitem", { name: "Editar" })).toBeInTheDocument();
      await userEvent.keyboard("{Escape}");
      await waitFor(() => expect(screen.queryByRole("menu")).not.toBeInTheDocument());
      const closed = await openMenu(emptied.description);
      expect(within(closed).getByRole("menuitem", { name: "Ver conta" })).toBeInTheDocument();
      expect(within(closed).queryByRole("menuitem", { name: "Editar" })).not.toBeInTheDocument();
      expect(within(closed).queryByRole("menuitem", { name: /Dar baixa/ })).not.toBeInTheDocument();
    });

    it("shows both as lines of the block on a phone", async () => {
      setViewportWidth(360);
      setup([{ ...guide, difference_amount: 16_300 }]);
      renderPage(<TitlesPage kind="payable" />);
      await screen.findByRole("link", { name: guide.description });
      expect(screen.getByText("Estornado R$ 97,80")).toBeInTheDocument();
      expect(screen.getByText("R$ 163,00 a mais")).toBeInTheDocument();
    });
  });

  it("shows the forbidden state without title:read", () => {
    renderPage(<TitlesPage kind="payable" />, { membership: restrictedTo("account:read") });
    expect(screen.getByRole("heading", { name: "Sem permissão para ver esta página" })).toBeInTheDocument();
  });
});

describe("TitlesPage talhão", () => {
  const sprayed = aTitle({ planting_id: PLANTING_ID, planting_name: "Talhão A · Soja 2025/26" });

  function farmSetup() {
    serveHarvests([aHarvest()]);
    servePlantings([aPlanting()]);
    return setup([sprayed]);
  }

  it("shows the talhão on the second line and filters by it on a farm", async () => {
    const titles = farmSetup();
    renderPage(<TitlesPage kind="payable" />, { company: farmCompany });
    const table = await screen.findByRole("table", { name: "Lista de contas a pagar" });
    expect(within(table).getByText(/· Talhão A · Soja 2025\/26$/)).toBeInTheDocument();
    expect(lastQuery(titles).get("planting_id")).toBeNull();

    await userEvent.click(await screen.findByRole("button", { name: /^Mais filtros/ }));
    expect(await screen.findByRole("combobox", { name: "Safra: Soja 2025/26" })).toBeInTheDocument();
    await userEvent.click(screen.getByRole("combobox", { name: "Talhão: Todos" }));
    expect(await screen.findByRole("option", { name: "Todos" })).toBeInTheDocument();
    await userEvent.click(await screen.findByRole("option", { name: /^Talhão A/ }));
    await waitFor(() => expect(lastQuery(titles).get("planting_id")).toBe(PLANTING_ID));
    expect(screen.queryByRole("button", { name: /Só deste talhão/ })).not.toBeInTheDocument();
  });

  it("opened from a link, filters by the talhão with a chip that removes it", async () => {
    const titles = farmSetup();
    renderPage(<TitlesPage kind="payable" />, { company: farmCompany, searchParams: `?plantio=${PLANTING_ID}` });
    await waitFor(() => expect(titles.queries.some((query) => query.get("planting_id") === PLANTING_ID)).toBe(true));
    await userEvent.click(await screen.findByRole("button", { name: "Só deste talhão (remover filtro)" }));
    await waitFor(() => expect(lastQuery(titles).get("planting_id")).toBeNull());
    expect(screen.queryByRole("button", { name: /Só deste talhão/ })).not.toBeInTheDocument();
  });

  it("doesn't count a ?plantio= it ignores as a filter", async () => {
    setup([]);
    renderPage(<TitlesPage kind="payable" />, { searchParams: `?plantio=${PLANTING_ID}` });
    expect(await screen.findByText(/^Nenhuma conta/)).toBeInTheDocument();
    expect(screen.queryByText(/corresponde aos filtros escolhidos/)).not.toBeInTheDocument();
  });

  it("has no talhão filter for a grain merchant or on contas a receber", async () => {
    const titles = farmSetup();
    const { unmount } = renderPage(<TitlesPage kind="payable" />, { searchParams: `?plantio=${PLANTING_ID}` });
    await screen.findByRole("table", { name: "Lista de contas a pagar" });
    expect(screen.queryByRole("combobox", { name: /^Talhão/ })).not.toBeInTheDocument();
    expect(lastQuery(titles).get("planting_id")).toBeNull();
    unmount();

    renderPage(<TitlesPage kind="receivable" />, { company: farmCompany });
    await screen.findByRole("table", { name: "Lista de contas a receber" });
    expect(screen.queryByRole("combobox", { name: /^Talhão/ })).not.toBeInTheDocument();
  });
});

describe("TitlesPage máquina", () => {
  const tractor = aMachine();
  const truck = aMachine({ id: "01960000-0000-7000-8000-000000000b32", name: "Caminhão velho", active: false });

  it("filters a farm's contas a pagar by a machine, a turned off one too", async () => {
    const titles = setup();
    const machines = serveMachines([truck, tractor]);
    renderPage(<TitlesPage kind="payable" />, { company: farmCompany });
    await screen.findByRole("table", { name: "Lista de contas a pagar" });
    expect(machines.queries).toEqual([]);

    await userEvent.click(await screen.findByRole("button", { name: /^Mais filtros/ }));
    await userEvent.click(await screen.findByRole("combobox", { name: "Máquina: Todas" }));
    await userEvent.click(await screen.findByRole("option", { name: "Caminhão velho" }));
    await waitFor(() => expect(titles.queries.map((query) => query.get("machine_id"))).toContain(truck.id));
    expect(
      await screen.findByRole("button", { name: "Máquina: Caminhão velho (remover filtro)" }),
    ).toBeInTheDocument();
    expect(machines.queries.every((query) => query.get("active") === null)).toBe(true);
  });

  it("opened from the machine, lists its contas in any situation, with a chip that takes the filter away", async () => {
    const titles = setup();
    serveMachines([tractor]);
    renderPage(<TitlesPage kind="payable" />, {
      company: farmCompany,
      searchParams: `?maquina=${tractor.id}&situacao=todas`,
    });
    const ofTractor = () => titles.queries.find((query) => query.get("machine_id") === tractor.id);
    await waitFor(() => expect(ofTractor()).toBeDefined());
    expect(ofTractor()?.get("status")).toBeNull();
    await userEvent.click(await screen.findByRole("button", { name: "Máquina: Trator azul (remover filtro)" }));
    await waitFor(() => expect(screen.queryByRole("button", { name: /^Máquina: / })).not.toBeInTheDocument());
    await waitFor(() => expect(lastQuery(titles).get("machine_id")).toBeNull());
  });

  it("ignores ?maquina= for a grain merchant and on contas a receber", async () => {
    const titles = setup();
    const machines = serveMachines([tractor]);
    const searchParams = `?maquina=${tractor.id}`;
    const { unmount } = renderPage(<TitlesPage kind="payable" />, { searchParams });
    await screen.findByRole("table", { name: "Lista de contas a pagar" });
    unmount();
    renderPage(<TitlesPage kind="receivable" />, { company: farmCompany, searchParams });
    await screen.findByRole("table", { name: "Lista de contas a receber" });
    expect(machines.queries).toEqual([]);
    expect(titles.queries.filter((query) => query.get("machine_id") !== null)).toEqual([]);
  });

  it("offers no machine filter while the farm has none", async () => {
    setup();
    const machines = serveMachines([]);
    renderPage(<TitlesPage kind="payable" />, { company: farmCompany });
    await userEvent.click(await screen.findByRole("button", { name: /^Mais filtros/ }));
    await waitFor(() => expect(machines.queries).toHaveLength(1));
    expect(await screen.findByRole("combobox", { name: "Origem: Todas" })).toBeInTheDocument();
    expect(screen.queryByRole("combobox", { name: /^Máquina/ })).not.toBeInTheDocument();
  });
});
