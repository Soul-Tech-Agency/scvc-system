import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { seriousAxeViolations } from "@/test/axe";
import { aPartner, errorBody } from "@/test/factories";
import { setViewportWidth } from "@/test/match-media";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { restrictedTo } from "@/test/render";

import type { BrokerDebit, BrokerDebitDetail } from "../api/broker-debits";
import {
  BROKER_DEBIT_ID,
  BROKER_ID,
  SALE_CONTRACT_ID,
  SALE_ID,
  TITLE_ID,
  aBrokerDebit,
  aBrokerDebitDetail,
} from "../test/factories";
import { lastQuery, renderPage, serveBrokerDebits, servePartners } from "../test/helpers";
import { BrokerDebitsPage } from "./broker-debits-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const LIST = "Lista de devoluções de corretor";
const READER = ["commission:read", "title:read"] as const;

const confirmed: Partial<BrokerDebit> = {
  status: "confirmed",
  version: 2,
  decided_at: "2026-03-23T12:00:00Z",
  decided_by_name: "Maria",
  title_id: TITLE_ID,
  title_amount: 4_000,
  title_open_amount: 4_000,
};

const ALL_EVENTS: BrokerDebitDetail["events"] = [
  { kind: "proposed", cause: null, amount_before: 0, amount_after: 4_000, by_name: null, at: "2026-03-20T14:10:00Z" },
  {
    kind: "reduced",
    cause: "payment_undone",
    amount_before: 4_000,
    amount_after: 3_000,
    by_name: null,
    at: "2026-03-22T13:00:00Z",
  },
  { kind: "confirmed", cause: null, amount_before: 3_000, amount_after: 3_000, by_name: "Maria", at: "2026-03-23T12:00:00Z" },
];

function change(kind: string, cause: string, amount_after: number): BrokerDebit["last_change"] {
  return { kind, cause, amount_before: 4_000, amount_after, at: "2026-03-22T13:00:00Z" };
}

function serveDetail(detail: BrokerDebitDetail): void {
  server.use(http.get("/broker-debits/{id}", ({ response }) => response(200).json({ data: detail })));
}

function plain(element: Element): string {
  return (element.textContent ?? "").replace(/\s/g, " ");
}

function buttonsOf(element: HTMLElement): string[] {
  return within(element)
    .getAllByRole("button")
    .map((button) => plain(button));
}

async function firstRow(): Promise<HTMLElement> {
  const table = await screen.findByRole("table", { name: LIST });
  return within(table).getAllByRole("row")[1] as HTMLElement;
}

describe("BrokerDebitsPage", () => {
  it("says from which delivery the money comes, what was already paid and what he has to give back", async () => {
    const served = serveBrokerDebits(() => [aBrokerDebit()]);
    renderPage(<BrokerDebitsPage />);
    const row = await firstRow();
    expect(lastQuery(served).get("status")).toBe("waiting");
    expect(screen.getByText("1 devolução")).toBeInTheDocument();
    expect(within(row).getByRole("link", { name: "João" })).toHaveAttribute("href", `/parceiros/${BROKER_ID}`);
    expect(within(row).getByRole("link", { name: "004/2026 · Empresa B" })).toHaveAttribute(
      "href",
      `/comercial/contratos/${SALE_CONTRACT_ID}`,
    );
    expect(within(row).getByText("Soja · Soja 2025/26")).toBeInTheDocument();
    expect(within(row).getByRole("link", { name: "Venda de 12/03/2026" })).toHaveAttribute(
      "href",
      `/comercial/vendas/${SALE_ID}`,
    );
    expect(row).toHaveTextContent("500,00 sc (30.000 kg)");
    expect(within(row).getByText("Desfeita em 20/03/2026: a venda foi cancelada.")).toBeInTheDocument();
    expect(plain(within(row).getAllByRole("cell")[2] as HTMLElement)).toBe(
      "R$ 40,00Comissão: R$ 50,00Já estava paga: R$ 40,00",
    );
    expect(within(row).getByText("Para decidir")).toBeInTheDocument();
    expect(buttonsOf(row)).toEqual(["Confirmar", "Recusar", "Histórico"]);
  });

  it.each<[string, Partial<BrokerDebit>, string, string]>([
    [
      "went down by itself",
      { amount: 3_000, last_change: change("reduced", "payment_undone", 3_000) },
      "Para decidir",
      "Diminuiu de R$ 40,00 para R$ 30,00: parte do pagamento ao corretor foi estornada.",
    ],
    [
      "left by itself",
      { status: "canceled", amount: 0, last_change: change("canceled", "load_back", 0) },
      "Cancelada",
      "Saiu sozinha: a entrega voltou.",
    ],
    [
      "was refused",
      {
        status: "declined",
        decided_at: "2026-03-23T12:00:00Z",
        decided_by_name: "Maria",
        decline_reason: "Combinado com ele.",
      },
      "Recusada",
      "Por Maria em 23/03/2026: Combinado com ele.",
    ],
    [
      "has to be checked",
      { ...confirmed, title_open_amount: 0, amount: 0, last_change: change("to_check", "load_back", 0) },
      "A conferir",
      "A entrega voltou depois que o corretor devolveu. Confira. Hoje a devolução seria de R$ 0,00, e a conta é de R$ 40,00.",
    ],
  ])("says why one %s", async (_name, changes, badge, text) => {
    serveBrokerDebits(() => [aBrokerDebit(changes)]);
    renderPage(<BrokerDebitsPage />, { searchParams: "?situacao=todas" });
    const row = await firstRow();
    expect(within(row).getByText(badge)).toBeInTheDocument();
    expect(within(row).getByText(text)).toBeInTheDocument();
  });

  it("leads a confirmed one to its conta, with what is open on it and nothing left to decide", async () => {
    serveBrokerDebits(() => [aBrokerDebit({ ...confirmed, title_open_amount: 1_000 })]);
    renderPage(<BrokerDebitsPage />, { searchParams: "?situacao=confirmed" });
    const row = await firstRow();
    expect(within(row).getByText("Confirmada")).toBeInTheDocument();
    expect(within(row).getByRole("link", { name: "Ver a conta a receber" })).toHaveAttribute(
      "href",
      `/financeiro/contas-a-receber/${TITLE_ID}`,
    );
    expect(row).toHaveTextContent("Em aberto: R$ 10,00");
    expect(buttonsOf(row)).toEqual(["Histórico"]);
  });

  it("only lets the return of a removed broker be refused", async () => {
    serveBrokerDebits(() => [aBrokerDebit({ broker_name: null })]);
    renderPage(<BrokerDebitsPage />);
    const row = await firstRow();
    expect(within(row).getByText("Parceiro removido")).toBeInTheDocument();
    expect(within(row).getByText("O corretor foi removido: só dá para recusar.")).toBeInTheDocument();
    expect(buttonsOf(row)).toEqual(["Recusar", "Histórico"]);
  });

  it.each<[string, ReturnType<typeof restrictedTo> | undefined, string[], string | null]>([
    ["the owner", undefined, ["Confirmar", "Recusar", "Histórico"], null],
    [
      "who registers contas",
      restrictedTo(...READER, "title:create"),
      ["Confirmar", "Histórico"],
      "Para recusar uma devolução, peça a um dono.",
    ],
    ["who only reads", restrictedTo(...READER), ["Histórico"], "Para confirmar ou recusar uma devolução, peça a um dono."],
  ])("offers %s only what this person can do", async (_name, membership, buttons, ask) => {
    serveBrokerDebits(() => [aBrokerDebit()]);
    renderPage(<BrokerDebitsPage />, { membership });
    expect(buttonsOf(await firstRow())).toEqual(buttons);
    expect(screen.queryByText(/peça a um dono/)?.textContent ?? null).toBe(ask);
  });

  it("sends nobody to an owner when nothing waits", async () => {
    serveBrokerDebits(() => [aBrokerDebit(confirmed)]);
    renderPage(<BrokerDebitsPage />, { searchParams: "?situacao=confirmed", membership: restrictedTo(...READER) });
    await firstRow();
    expect(screen.queryByText(/peça a um dono/)).not.toBeInTheDocument();
  });

  it("filters by situation and by broker", async () => {
    servePartners([aPartner({ id: BROKER_ID, name: "João", types: ["broker"] })]);
    const served = serveBrokerDebits(() => [aBrokerDebit()]);
    renderPage(<BrokerDebitsPage />, { searchParams: `?corretor=${BROKER_ID}` });
    await firstRow();
    expect(lastQuery(served).get("broker_id")).toBe(BROKER_ID);

    await userEvent.click(screen.getByRole("combobox", { name: "Situação: Para decidir" }));
    expect((await screen.findAllByRole("option")).map((option) => option.textContent)).toEqual([
      "Para decidir",
      "Confirmadas",
      "A conferir",
      "Recusadas",
      "Canceladas",
      "Todas",
    ]);
    await userEvent.click(screen.getByRole("option", { name: "Recusadas" }));
    await waitFor(() => expect(lastQuery(served).get("status")).toBe("declined"));
    expect(lastQuery(served).get("broker_id")).toBe(BROKER_ID);

    await userEvent.click(await screen.findByRole("combobox", { name: "Situação: Recusadas" }));
    await userEvent.click(await screen.findByRole("option", { name: "A conferir" }));
    await waitFor(() => expect(lastQuery(served).get("status")).toBe("to_check"));

    await userEvent.click(await screen.findByRole("combobox", { name: "Situação: A conferir" }));
    await userEvent.click(await screen.findByRole("option", { name: "Todas" }));
    await waitFor(() => expect(lastQuery(served).has("status")).toBe(false));
  });

  it("takes the address of what waits as the default, not as a filter", async () => {
    const served = serveBrokerDebits(() => []);
    renderPage(<BrokerDebitsPage />, { searchParams: "?situacao=waiting" });
    expect(await screen.findByRole("heading", { name: "Nenhuma devolução para decidir" })).toBeInTheDocument();
    expect(lastQuery(served).get("status")).toBe("waiting");
    expect(screen.getByRole("combobox", { name: "Situação: Para decidir" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Limpar filtros" })).not.toBeInTheDocument();
  });

  it("tells apart nothing to decide and a filter that finds nothing", async () => {
    serveBrokerDebits(() => []);
    renderPage(<BrokerDebitsPage />, { searchParams: "?situacao=canceled" });
    expect(await screen.findByRole("heading", { name: "Nada encontrado" })).toBeInTheDocument();
    expect(
      screen.getByText(
        "Nenhuma devolução corresponde aos filtros escolhidos. Confira o que você escolheu ou limpe os filtros.",
      ),
    ).toBeInTheDocument();

    await userEvent.click(screen.getAllByRole("button", { name: "Limpar filtros" })[0] as HTMLElement);
    expect(await screen.findByRole("heading", { name: "Nenhuma devolução para decidir" })).toBeInTheDocument();
    expect(
      screen.getByText("Aparece quando uma entrega é desfeita depois de a comissão ser paga."),
    ).toBeInTheDocument();
  });

  it.each(READER)("is forbidden with only %s, and asks for nothing", (permission) => {
    const served = serveBrokerDebits(() => []);
    renderPage(<BrokerDebitsPage />, { membership: restrictedTo(permission) });
    expect(screen.getByRole("heading", { name: "Sem permissão para ver esta página" })).toBeInTheDocument();
    expect(served.queries).toHaveLength(0);
  });

  it("is forbidden when the server refuses, and tries again after an error", async () => {
    server.use(
      http.get("/broker-debits", ({ response }) =>
        response(403).json(errorBody("forbidden", "Você não tem permissão para esta ação.")),
      ),
    );
    const refused = renderPage(<BrokerDebitsPage />);
    expect(await screen.findByRole("heading", { name: "Sem permissão para ver esta página" })).toBeInTheDocument();
    refused.unmount();

    serveBrokerDebits(() => [aBrokerDebit()]);
    server.use(
      http.get(
        "/broker-debits",
        ({ response }) => response(500).json(errorBody("internal", "Erro interno. Tente novamente.")),
        { once: true },
      ),
    );
    renderPage(<BrokerDebitsPage />);
    await userEvent.click(await screen.findByRole("button", { name: "Tentar de novo" }));
    expect(await firstRow()).toHaveTextContent("Para decidir");
  });
});

describe("the history of a return", () => {
  it("opens from its row, oldest first, stays in the address and gives the focus back", async () => {
    const updates: URLSearchParams[] = [];
    serveBrokerDebits(() => [aBrokerDebit({ ...confirmed, amount: 3_000 })]);
    serveDetail(aBrokerDebitDetail({ ...confirmed, amount: 3_000, events: ALL_EVENTS }));
    renderPage(<BrokerDebitsPage />, {
      searchParams: "?situacao=confirmed",
      onUrlUpdate: (event) => updates.push(event.searchParams),
    });
    const opener = within(await firstRow()).getByRole("button", {
      name: /^Histórico da devolução de R\$\s30,00 de João, venda de 12\/03\/2026$/,
    });
    await userEvent.click(opener);

    const dialog = await screen.findByRole("dialog", { name: "Histórico da devolução" });
    expect((await within(dialog).findAllByRole("listitem")).map(plain)).toEqual([
      "Entrega desfeitaR$ 40,0020/03/2026 11:10 · Sistema",
      "Diminuiu: parte do pagamento ao corretor foi estornadaDe R$ 40,00 para R$ 30,0022/03/2026 10:00 · Sistema",
      "ConfirmadaR$ 30,0023/03/2026 09:00 · Maria",
    ]);
    expect(within(dialog).getByRole("link", { name: "Ver a conta a receber" })).toBeInTheDocument();
    expect(updates.at(-1)?.get("proposta")).toBe(BROKER_DEBIT_ID);

    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(updates.at(-1)?.has("proposta")).toBe(false);
    await waitFor(() => expect(opener).toHaveFocus());
  });

  it("opens by its address, even when the list doesn't bring it", async () => {
    serveBrokerDebits(() => []);
    serveDetail(aBrokerDebitDetail(confirmed));
    renderPage(<BrokerDebitsPage />, { searchParams: `?situacao=confirmed&proposta=${BROKER_DEBIT_ID}` });
    const dialog = await screen.findByRole("dialog", { name: "Histórico da devolução" });
    expect(await within(dialog).findByText("Desfeita em 20/03/2026: a venda foi cancelada.")).toBeInTheDocument();
    expect(dialog).toHaveTextContent("Devolução: R$ 40,00");
    expect(within(dialog).queryByRole("button", { name: /^(Confirmar|Recusar)/ })).not.toBeInTheDocument();
  });

  it("says when it doesn't exist, without losing the list", async () => {
    serveBrokerDebits(() => [aBrokerDebit()]);
    server.use(
      http.get("/broker-debits/{id}", ({ response }) =>
        response(404).json(errorBody("not_found", "Registro não encontrado.")),
      ),
    );
    renderPage(<BrokerDebitsPage />, { searchParams: `?proposta=${BROKER_DEBIT_ID}` });
    const dialog = await screen.findByRole("dialog", { name: "Histórico da devolução" });
    expect(await within(dialog).findByText("Registro não encontrado.")).toBeInTheDocument();
    await userEvent.keyboard("{Escape}");
    expect(await firstRow()).toHaveTextContent("Para decidir");
  });
});

describe("on the phone and for a screen reader", () => {
  it("names apart two returns of the same broker and amount, by the sale's date", async () => {
    serveBrokerDebits(() => [aBrokerDebit(), aBrokerDebit({ id: "d2", sold_on: "2026-03-15" })]);
    renderPage(<BrokerDebitsPage />);
    await firstRow();
    for (const day of ["12", "15"]) {
      expect(
        screen.getByRole("button", {
          name: new RegExp(`^Histórico da devolução de R\\$\\s40,00 de João, venda de ${day}/03/2026$`),
        }),
      ).toBeInTheDocument();
    }
  });

  it("says the same in a card, with the same buttons", async () => {
    setViewportWidth(320);
    serveBrokerDebits(() => [
      aBrokerDebit({ amount: 3_000, last_change: change("reduced", "payment_undone", 3_000) }),
    ]);
    renderPage(<BrokerDebitsPage />);
    const card = within(await screen.findByRole("list", { name: LIST })).getByRole("listitem");
    expect(card).toHaveTextContent("Devolução: R$ 30,00");
    expect(card).toHaveTextContent("Comissão: R$ 50,00");
    expect(card).toHaveTextContent("Já estava paga: R$ 40,00");
    expect(card).toHaveTextContent("Venda de 12/03/2026");
    expect(card).toHaveTextContent("Diminuiu de R$ 40,00 para R$ 30,00: parte do pagamento ao corretor foi estornada.");
    expect(buttonsOf(card)).toEqual(["Confirmar", "Recusar", "Histórico"]);
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("has no serious violation in the list nor in the history", async () => {
    serveBrokerDebits(() => [aBrokerDebit()]);
    serveDetail(aBrokerDebitDetail({ events: ALL_EVENTS }));
    renderPage(<BrokerDebitsPage />);
    const row = await firstRow();
    expect(await seriousAxeViolations()).toEqual([]);

    await userEvent.click(within(row).getByRole("button", { name: /^Histórico/ }));
    const dialog = await screen.findByRole("dialog", { name: "Histórico da devolução" });
    await within(dialog).findAllByRole("listitem");
    expect(await seriousAxeViolations(document.body, { modalOpen: true })).toEqual([]);
  });
});
