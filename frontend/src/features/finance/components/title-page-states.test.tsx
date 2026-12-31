import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse } from "msw";
import { describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { errorBody } from "@/test/factories";
import { setViewportWidth } from "@/test/match-media";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import { BROKER_DEBIT_ID, REQUEST_EXPENSE, TITLE_ID, aSettlement, aTitle, anAccount, anInstallment } from "../test/factories";
import { renderPage, serveAccounts, serveTitle } from "../test/helpers";
import { TitlePage } from "./title-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const CONTRACT_ID = "01960000-0000-7000-8000-0000000002c1";
const FIXATION_ID = "01960000-0000-7000-8000-0000000002f1";

const fixation = aTitle({
  kind: "receivable",
  description: "Fixação de Soja",
  partner_name: "Cooperativa Sul",
  origin: "fixation",
  origin_id: FIXATION_ID,
  origin_status: null,
});

function serveFixation(status = 200) {
  const reads = { count: 0 };
  server.use(
    http.get("/fixations/{id}", ({ response }) => {
      reads.count += 1;
      if (status !== 200) return response(404).json(errorBody("not_found", "Registro não encontrado."));
      return response(200).json({
        data: {
          id: FIXATION_ID,
          contract_id: CONTRACT_ID,
          created_at: "2026-10-14T12:00:00Z",
          fixed_on: "2026-10-14",
          free_quantity: 0,
          price_per_sack: 12_000,
          quantity: 600_000,
          receivable_amount: 120_000,
          receivable_id: TITLE_ID,
          receivable_status: "open",
          used_quantity: 0,
        },
      });
    }),
  );
  return reads;
}

describe("TitlePage: the origin", () => {
  it("links a fixação to its contract after reading the fixação once", async () => {
    resetNavigation();
    const reads = serveFixation();
    serveTitle(() => fixation);
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);

    const link = await screen.findByRole("link", { name: "Fixação" });
    expect(link).toHaveAttribute("href", `/comercial/contratos/${CONTRACT_ID}`);
    expect(screen.getByRole("link", { name: "Ver a fixação" })).toHaveAttribute(
      "href",
      `/comercial/contratos/${CONTRACT_ID}`,
    );
    expect(reads.count).toBe(1);
  });

  it("keeps the fixação as plain text while it loads and when it is not found", async () => {
    serveFixation(404);
    serveTitle(() => fixation);
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);

    expect(await screen.findByRole("heading", { level: 1, name: "Fixação de Soja" })).toBeInTheDocument();
    await waitFor(() => expect(screen.getAllByText("Fixação").length).toBeGreaterThan(0));
    expect(screen.queryByRole("link", { name: "Fixação" })).not.toBeInTheDocument();
  });

  it("keeps the fixação as plain text without fixation:read or contract:read and never reads it", async () => {
    const reads = serveFixation();
    serveTitle(() => fixation);
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />, {
      membership: restrictedTo("title:read", "contract:read"),
    });

    expect(await screen.findByRole("heading", { level: 1, name: "Fixação de Soja" })).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Fixação" })).not.toBeInTheDocument();
    expect(reads.count).toBe(0);
  });

  it("leads the conta of a returned commission to its return, only for who sees commissions", async () => {
    const debit = aTitle({
      kind: "receivable",
      description: "Devolução de comissão: contrato de venda de Soja (Soja 2025/26)",
      partner_name: "João",
      origin: "broker_debit",
      origin_id: BROKER_DEBIT_ID,
    });
    const text =
      "Esta conta é de uma devolução de comissão confirmada. Se não for cobrar, o dono pode usar “Não cobrar”.";
    const href = `/financeiro/comissoes/devolucoes?situacao=confirmed&proposta=${BROKER_DEBIT_ID}`;
    serveTitle(() => debit);
    const owner = renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);
    expect(await screen.findByText(text)).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ver a devolução de comissão" })).toHaveAttribute("href", href);
    expect(screen.getByRole("link", { name: "Débito do corretor" })).toHaveAttribute("href", href);
    owner.unmount();

    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />, { membership: restrictedTo("title:read") });
    expect(await screen.findByText(text)).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Ver a devolução de comissão" })).not.toBeInTheDocument();
  });

  it("writes Manual in plain text for a conta typed by hand", async () => {
    serveTitle(() => aTitle());
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);

    const term = await screen.findByText("Origem");
    const definition = term.closest("div")?.querySelector("dd");
    expect(definition?.textContent).toBe("Manual");
    expect(screen.queryByText(/Esta conta foi criada por/)).not.toBeInTheDocument();
    expect(within(definition as HTMLElement).queryByRole("link")).toBeNull();
  });

  it("links the origin of each generated kind to its page", async () => {
    for (const [origin, label, href] of [
      ["sale", "Venda", "/comercial/vendas/o1"],
      ["withdrawal", "Retirada", "/comercial/retiradas/o1"],
      ["freight", "Frete", "/financeiro/fretes/o1"],
      ["input_purchase", "Compra de insumos", "/financeiro/compras-de-insumos/o1"],
    ] as const) {
      serveTitle(() => aTitle({ origin, origin_id: "o1", origin_status: "registered" }));
      const { unmount } = renderPage(<TitlePage id={TITLE_ID} kind="payable" />);
      expect(await screen.findByRole("link", { name: label })).toHaveAttribute("href", href);
      unmount();
    }
  });

  it("shows the notice of a canceled operation as information", async () => {
    serveTitle(() => aTitle({ origin: "sale", origin_id: "o1", origin_status: "canceled" }));
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);

    expect(await screen.findByText("A venda foi cancelada.")).toBeInTheDocument();
  });
});

describe("TitlePage: names and permissions", () => {
  it("reads Parceiro removido and Categoria removida when the registry no longer finds them", async () => {
    serveTitle(() => aTitle({ partner_name: null, category_name: null }));
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);

    expect(await screen.findByText("Parceiro removido")).toBeInTheDocument();
    expect(screen.getByText("Categoria removida")).toBeInTheDocument();
  });

  it("reads Conta removida for the account of a baixa that is gone", async () => {
    serveTitle(() => aTitle({ settlements: [aSettlement({ account_name: null })], has_settlements: true }));
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);

    const baixas = await screen.findByRole("table", { name: "Baixas da conta" });
    expect(within(baixas).getByText("Conta removida")).toBeInTheDocument();
    expect(within(baixas).queryByRole("link")).not.toBeInTheDocument();
  });

  it("lists the baixas that were estornadas, with when, why and what the person stated", async () => {
    serveTitle(() =>
      aTitle({
        reversed_payments: [
          {
            id: "r1",
            installment_number: 1,
            account_name: "Sicredi Principal",
            net: 1_098_000,
            settled_on: "2026-11-13",
            reversed_at: "2026-11-14T12:00:00Z",
            reason: "Digitada duas vezes.",
            no_money_moved: true,
          },
          {
            id: "r2",
            installment_number: 2,
            account_name: null,
            net: 50_000,
            settled_on: "2026-11-15",
            reversed_at: "2026-11-16T12:00:00Z",
            reason: null,
            no_money_moved: false,
          },
        ],
      }),
    );
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);

    const list = await screen.findByRole("list", { name: "Baixas estornadas" });
    const [mistaken, givenBack] = within(list).getAllByRole("listitem");
    expect(within(mistaken).getByText("13/11/2026 · Parcela 1 · R$ 10.980,00 · Sicredi Principal")).toHaveClass("line-through");
    expect(within(mistaken).getByText("Estornada")).toBeInTheDocument();
    expect(
      within(mistaken).getByText(
        "em 14/11/2026. Digitada por engano: nenhum dinheiro saiu nem entrou. Motivo: Digitada duas vezes.",
      ),
    ).toBeInTheDocument();
    expect(within(givenBack).getByText("15/11/2026 · Parcela 2 · R$ 500,00 · conta de outra companhia")).toBeInTheDocument();
    expect(within(givenBack).getByText("em 16/11/2026")).toBeInTheDocument();
    expect(screen.getByText("Nenhuma baixa nesta conta.")).toBeInTheDocument();
  });

  it("shows the partner and the account as plain text without their read permissions", async () => {
    serveTitle(() => aTitle({ settlements: [aSettlement()], has_settlements: true }));
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />, { membership: restrictedTo("title:read") });

    expect(await screen.findByText("CPFL")).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "CPFL" })).not.toBeInTheDocument();
    const baixas = screen.getByRole("table", { name: "Baixas da conta" });
    expect(within(baixas).getByText("Sicredi Principal")).toBeInTheDocument();
    expect(within(baixas).queryByRole("link", { name: "Sicredi Principal" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Dar baixa" })).not.toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Editar" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Mais ações" })).not.toBeInTheDocument();
  });

  it("offers the history link only to a member who can read the change records", async () => {
    serveTitle(() => aTitle());
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />, { membership: restrictedTo("title:read") });

    await screen.findByRole("heading", { level: 1, name: "Energia de setembro" });
    expect(screen.queryByRole("link", { name: "Ver o histórico desta conta" })).not.toBeInTheDocument();
  });

  it("uses the words of a conta a receber everywhere", async () => {
    serveTitle(() =>
      aTitle({
        kind: "receivable",
        description: "Venda de Soja",
        settlements: [aSettlement()],
        settled_amount: 1_098_000,
        has_settlements: true,
      }),
    );
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);

    expect(await screen.findByText("A receber")).toBeInTheDocument();
    expect(screen.getByText("Receber de")).toBeInTheDocument();
    expect(screen.getAllByText("Recebido").length).toBeGreaterThan(0);
    expect(screen.getByText("Entrou na conta")).toBeInTheDocument();
    expect(screen.getByText("O que entra na conta é o valor, mais juros e multa, menos o desconto.")).toBeInTheDocument();
    expect(screen.getAllByRole("link", { name: "Contas a receber" }).length).toBeGreaterThan(0);
  });
});

describe("TitlePage: failures", () => {
  it("shows a network failure with a retry", async () => {
    let failing = true;
    server.use(
      http.get("/titles/{id}", ({ response }) =>
        failing ? HttpResponse.error() : response(200).json({ data: aTitle() }),
      ),
    );
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);

    expect(
      await screen.findByText("Sem conexão com o servidor. Confira a internet e tente de novo."),
    ).toBeInTheDocument();
    failing = false;
    await userEvent.click(screen.getByRole("button", { name: "Tentar de novo" }));
    expect(await screen.findByRole("heading", { level: 1, name: "Energia de setembro" })).toBeInTheDocument();
  });

  it("shows the forbidden state when the API answers 403", async () => {
    server.use(
      http.get("/titles/{id}", ({ response }) =>
        response(403).json(errorBody("forbidden", "Você não tem permissão para esta ação.")),
      ),
    );
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);

    expect(await screen.findByRole("heading", { name: "Sem permissão para ver esta página" })).toBeInTheDocument();
  });

  it("removes a manual conta from its page and goes back to the list", async () => {
    resetNavigation();
    serveTitle(() => aTitle());
    server.use(http.delete("/titles/{id}", ({ response }) => response(200).json({ data: aTitle() })));
    const success = vi.spyOn(notify, "success");
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);

    await userEvent.click(await screen.findByRole("button", { name: "Mais ações" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Remover" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Remover a conta Energia de setembro?" });
    expect(dialog).toHaveTextContent(
      "Ela sai da lista de contas. Só é possível enquanto não tem baixa. Esta ação não pode ser desfeita.",
    );
    await userEvent.click(within(dialog).getByRole("button", { name: "Remover" }));

    await waitFor(() => expect(success).toHaveBeenCalledWith("Conta removida."));
    expect(router.push).toHaveBeenCalledWith("/financeiro/contas-a-pagar");
  });

  it("explains the API's refusal of a removal inside the dialog", async () => {
    serveTitle(() => aTitle());
    server.use(
      http.delete("/titles/{id}", ({ response }) =>
        response(422).json(errorBody("title_has_settlements", "A conta tem baixa e não pode ser removida.")),
      ),
    );
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);

    await userEvent.click(await screen.findByRole("button", { name: "Mais ações" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Remover" }));
    const dialog = await screen.findByRole("alertdialog");
    await userEvent.click(within(dialog).getByRole("button", { name: "Remover" }));

    expect(await within(dialog).findByText("A conta tem baixa e não pode ser removida.")).toBeInTheDocument();
  });

  it("closes the dialog and goes to the list when the conta is already gone on removal", async () => {
    resetNavigation();
    serveTitle(() => aTitle());
    server.use(
      http.delete("/titles/{id}", ({ response }) => response(404).json(errorBody("not_found", "Registro não encontrado."))),
    );
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);

    await userEvent.click(await screen.findByRole("button", { name: "Mais ações" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Remover" }));
    const dialog = await screen.findByRole("alertdialog");
    await userEvent.click(within(dialog).getByRole("button", { name: "Remover" }));

    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/financeiro/contas-a-pagar"));
  });
});

describe("TitlePage: the expense of a purchase request", () => {
  const HELP = "Esta conta é a despesa do pedido. Se ela for removida, o pedido volta para “Falta lançar”.";

  it("leads to the request, and says in the removal that it waits for an expense again", async () => {
    serveTitle(() => aTitle(REQUEST_EXPENSE));
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);

    expect(await screen.findByRole("link", { name: "Pedido 012/2026" })).toHaveAttribute(
      "href",
      `/comercial/compras/pedidos/${REQUEST_EXPENSE.purchase_request_id}`,
    );
    expect(screen.getByText(HELP)).toBeInTheDocument();

    await userEvent.click(screen.getByRole("button", { name: "Mais ações" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Remover" }));
    expect(await screen.findByRole("alertdialog")).toHaveTextContent(
      "Ela sai da lista de contas. Só é possível enquanto não tem baixa. O pedido 012/2026 volta para “Falta lançar”. Esta ação não pode ser desfeita.",
    );
  });

  it("names the request in plain text to who can't open it", async () => {
    serveTitle(() => aTitle(REQUEST_EXPENSE));
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />, { membership: restrictedTo("title:read") });

    expect(await screen.findByText("Pedido 012/2026")).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Pedido 012/2026" })).not.toBeInTheDocument();
  });

  it("promises nothing about a request that is not found", async () => {
    serveTitle(() => aTitle({ ...REQUEST_EXPENSE, purchase_request_number: null }));
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);

    expect(await screen.findByText("Pedido não encontrado")).toBeInTheDocument();
    expect(screen.queryByText(HELP)).not.toBeInTheDocument();
  });
});

describe("TitlePage: the line that undid the conta, from an API that doesn't list the estornos yet", () => {
  const undone = (reason: string, by_name: string | null) =>
    aTitle({
      kind: "receivable",
      status: "reversed",
      amount: 100_000,
      open_amount: 0,
      reversed_amount: 100_000,
      has_settlements: true,
      installments: [
        anInstallment({ amount: 100_000, settled: 100_000, reversed: 100_000, open: 0, status: "reversed" }),
      ],
      settlements: [
        {
          ...aSettlement({
            amount: 100_000,
            net: 100_000,
            kind: "offset",
            account_id: null,
            account_name: null,
            offset_purpose: "reversal",
          }),
          reversal: { reason, by_name },
        },
      ],
    });

  it.each([
    [1280, "table"],
    [360, "list"],
  ] as const)("says what it is and who did it, with no account, comprovante or Estornar, at %i px", async (width, role) => {
    setViewportWidth(width);
    serveTitle(() => undone("Venda cancelada", "Maria"));
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);

    const baixas = await screen.findByRole(role, { name: "Baixas da conta" });
    expect(within(baixas).getByText("Estorno da conta")).toBeInTheDocument();
    expect(within(baixas).getByText("Venda cancelada, por Maria")).toBeInTheDocument();
    expect(within(baixas).getByText("não movimenta conta")).toBeInTheDocument();
    expect(within(baixas).queryByText("Conta removida")).not.toBeInTheDocument();
    expect(within(baixas).queryByText(/Comprovante/)).not.toBeInTheDocument();
    expect(within(baixas).queryByRole("button", { name: /Estornar/ })).not.toBeInTheDocument();
  });

  it("says that it undid only a part while the rest of the conta still counts", async () => {
    serveTitle(() => ({
      ...undone("Fixação liberada", "Maria"),
      status: "open",
      amount: 250_000,
      open_amount: 150_000,
      installments: [anInstallment({ amount: 250_000, settled: 100_000, reversed: 100_000, open: 150_000 })],
    }));
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);
    expect(await screen.findByText("Estorno de parte da conta")).toBeInTheDocument();
    expect(screen.getByText("Fixação liberada, por Maria")).toBeInTheDocument();
    expect(screen.queryByText("Estorno da conta")).not.toBeInTheDocument();
  });

  it("says only why when no person undid it", async () => {
    serveTitle(() => undone("Compra recusada pelo estoque", null));
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);
    expect(await screen.findByText("Compra recusada pelo estoque")).toBeInTheDocument();
  });
});

describe("TitlePage: on a phone", () => {
  it("draws each parcela and each baixa as a block with the button full width", async () => {
    setViewportWidth(360);
    serveAccounts([anAccount()]);
    serveTitle(() =>
      aTitle({
        installments: [
          anInstallment({ number: 1, due_on: "2026-11-13", amount: 100_000, settled: 100_000, open: 0, status: "settled" }),
          anInstallment({ number: 2, due_on: "2026-12-13", amount: 100_000, open: 100_000 }),
        ],
        settlements: [aSettlement({ settled_on: "2026-11-13" })],
        has_settlements: true,
      }),
    );
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);

    const parcelas = await screen.findByRole("list", { name: "Parcelas da conta" });
    expect(within(parcelas).getAllByRole("listitem")).toHaveLength(2);
    expect(within(parcelas).getByRole("button", { name: "Dar baixa na parcela 2" })).toBeInTheDocument();
    const baixas = screen.getByRole("list", { name: "Baixas da conta" });
    expect(within(baixas).getByRole("button", { name: "Estornar a baixa de 13/11/2026" })).toBeInTheDocument();
    expect(screen.queryByRole("table")).not.toBeInTheDocument();
  });
});
