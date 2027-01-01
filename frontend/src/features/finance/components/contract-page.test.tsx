import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { addDays, todayInBrasilia } from "@/lib/period";
import { errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import type { Contract } from "../api/contracts";
import {
  BUYER_ID,
  CONTRACT_ID,
  FIXATION_ID,
  SALE_CONTRACT_ID,
  TITLE_ID,
  WITHOUT_QUANTITY,
  aBoardPrice,
  aContract,
  aContractLink,
  aFixation,
  aPurchase,
  aPurchaseAboveContract,
  aSale,
  aSaleContract,
  sacks,
} from "../test/factories";
import {
  lastQuery,
  renderPage,
  serveContract,
  serveContractLinks,
  serveFixations,
  servePurchases,
  serveSales,
} from "../test/helpers";
import { ContractPage } from "./contract-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 40_000 });
configure({ asyncUtilTimeout: 5_000 });

const saleContract = aSaleContract({
  delivered: sacks(1_000),
  missing: sacks(9_000),
  fixed: sacks(1_000),
  unpriced_delivered: sacks(400),
  covered: sacks(500),
  uncovered: sacks(9_500),
  margin_per_sack: 500,
  margin_total: 250_000,
  margin_after_commission_per_sack: 500,
  margin_after_commission_total: 250_000,
  margin_partial: true,
  average_linked_price: 6_000,
});
const usedFixation = aFixation();
const freeFixation = aFixation({
  id: "f2",
  fixed_on: "2026-03-12",
  quantity: sacks(100),
  used_quantity: 0,
  free_quantity: sacks(100),
  receivable_id: null,
  receivable_amount: null,
  receivable_status: null,
});
const pendingSale = aSale({
  id: "s2",
  sold_on: "2026-03-14",
  quantity: sacks(400),
  status: "pending",
  value: null,
  unpriced_quantity: sacks(400),
  items: [],
});

function plain(element: Element | null | undefined): string {
  return (element?.textContent ?? "").replace(/ /g, " ");
}

function section(name: string): HTMLElement {
  const heading = screen.getByRole("heading", { level: 2, name });
  const element = heading.closest("section");
  if (!element) throw new Error(`No section ${name}`);
  return element;
}

function serveSaleContract(contract: Contract = saleContract) {
  serveContract(() => contract);
  const fixations = serveFixations(() => [usedFixation, freeFixation]);
  const links = serveContractLinks(() => [aContractLink()]);
  const sales = serveSales(() => [aSale(), pendingSale]);
  return { fixations, links, sales };
}

beforeEach(() => resetNavigation());

describe("ContractPage", () => {
  it("shows a sale contract a fixar with its progress, fixations, deliveries, and links", async () => {
    const served = serveSaleContract();
    renderPage(<ContractPage id={SALE_CONTRACT_ID} />);

    expect(await screen.findByRole("heading", { level: 1, name: "Contrato de venda · Empresa B" })).toBeInTheDocument();
    expect(plain(screen.getByText(/^Soja · Soja 2025\/26/))).toBe("Soja · Soja 2025/26 · 10.000,00 sc");
    expect(screen.getAllByRole("button", { name: "Registrar fixação" })).toHaveLength(2);
    expect(screen.getByRole("link", { name: "Editar" })).toHaveAttribute(
      "href",
      `/comercial/contratos/${SALE_CONTRACT_ID}/editar`,
    );

    const about = section("O contrato");
    expect(within(about).getByRole("link", { name: "Empresa B" })).toHaveAttribute("href", `/parceiros/${BUYER_ID}`);
    expect(within(about).getByRole("link", { name: "Empresa B" })).toHaveClass("min-w-0", "wrap-anywhere");
    expect(plain(about)).toContain("10.000,00 sc (600.000 kg)");
    expect(plain(about)).toContain("Cada fixação gera uma cobrança, 10 dias depois dela.");
    expect(plain(about)).toContain("01/03/2026 a 30/04/2026");

    const progress = section("Andamento");
    expect(plain(progress)).toContain("Entregue1.000,00 de 10.000,00 sc");
    expect(plain(progress)).toContain("Falta entregar9.000,00 de 10.000,00 sc");
    expect(plain(progress)).toContain("Fixado1.000,00 de 10.000,00 sc");
    expect(plain(progress)).toContain("Entregue sem preço400,00 sc");
    expect(plain(progress)).toContain("Coberto500,00 de 10.000,00 sc");
    expect(plain(progress)).toContain("Descoberto9.500,00 de 10.000,00 sc");

    await waitFor(() => expect(section("Fixações").querySelector("table")).not.toBeNull());
    const fixations = within(section("Fixações")).getByRole("table", { name: "Fixações do contrato" });
    const rows = within(fixations).getAllByRole("row");
    expect(plain(rows[1])).toContain("600,00 de 1.000,00 sc");
    expect(within(rows[1] as HTMLElement).getByRole("link", { name: /78\.000,00/ })).toHaveAttribute(
      "href",
      `/financeiro/contas-a-receber/${TITLE_ID}`,
    );
    expect(plain(rows[1])).toContain("Em aberto");
    expect(
      within(rows[1] as HTMLElement).getByRole("button", { name: "Remover a fixação de 10/03/2026" }),
    ).not.toHaveAttribute("aria-disabled");
    expect(plain(rows[2])).toContain("—");

    const deliveries = within(section("Entregas (vendas)")).getByRole("table", { name: "Entregas do contrato" });
    expect(plain(within(deliveries).getAllByRole("row")[1])).toContain("Precificada");
    expect(plain(within(deliveries).getAllByRole("row")[2])).toContain("Pendente");
    expect(screen.getByRole("link", { name: "Ver todas as vendas deste contrato" })).toHaveAttribute(
      "href",
      `/comercial/vendas?contrato=${SALE_CONTRACT_ID}&periodo=todos`,
    );

    const links = section("Ligações");
    expect(plain(links)).toContain("R$ 5,00 / sc");
    expect(within(links).getByText("Parcial")).toBeInTheDocument();
    expect(plain(links)).toContain("A margem usa só a parte que já tem preço.");
    expect(plain(links)).toContain("Faltam 400,00 sc entregues sem preço.");
    expect(plain(links)).toContain("R$ 2.500,00 no total");
    expect(within(links).getByRole("link", { name: "Produtor A" })).toHaveAttribute(
      "href",
      `/comercial/contratos/${CONTRACT_ID}`,
    );
    expect(plain(links)).toContain(
      "Diferença entre o preço de venda e o preço médio de compra. Não desconta frete, secagem, impostos, comissões nem o custo do prazo de pagamento.",
    );
    expect(plain(links)).not.toContain("Margem por saca após a comissão");

    expect(lastQuery(served.fixations).get("contract_id")).toBe(SALE_CONTRACT_ID);
    expect(lastQuery(served.links).get("sale_contract_id")).toBe(SALE_CONTRACT_ID);
    expect(lastQuery(served.sales).get("contract_id")).toBe(SALE_CONTRACT_ID);
    expect(lastQuery(served.sales).get("per_page")).toBe("10");
  });

  it("shows a purchase contract a fixar with its purchases as fixations", async () => {
    serveContract(() => aContract({ pricing: "to_be_fixed", price_per_sack: null, premium: 100, payment_modality: "on_fixation", payment_term_days: 0, delivered: sacks(200), fixed: sacks(200) }));
    serveContractLinks(() => []);
    servePurchases(() => [
      aPurchase({
        contract_premium: 100,
        items: [
          {
            quantity: sacks(200),
            price_per_sack: 12_100,
            value: 2_420_000,
            board_price: 12_000,
            board_price_effective_at: aBoardPrice().effective_at,
            board_price_id: "b",
          },
        ],
        value: 2_420_000,
      }),
    ]);
    renderPage(<ContractPage id={CONTRACT_ID} />);

    expect(await screen.findByRole("heading", { level: 1, name: "Contrato de compra · Produtor A" })).toBeInTheDocument();
    expect(screen.getAllByRole("link", { name: "Registrar fixação" })[0]).toHaveAttribute(
      "href",
      `/comercial/compras/nova?contrato=${CONTRACT_ID}`,
    );
    expect(plain(section("O contrato"))).toContain("Última lousa lançada mais R$ 1,00 / sc");
    expect(plain(section("Andamento"))).toContain("Fixado e entregue200,00 de 500,00 sc");
    const table = await within(section("Fixações")).findByRole("table", { name: "Fixações do contrato" });
    const row = within(table).getAllByRole("row")[1];
    expect(plain(row)).toContain("R$ 120,00 · 10/03/2026 08:00");
    expect(plain(row)).toContain("R$ 1,00 / sc");
    expect(plain(row)).toContain("R$ 121,00 / sc");
    expect(plain(row)).toContain("R$ 24.200,00");
    expect(screen.queryByRole("heading", { name: /Entregas/ })).not.toBeInTheDocument();
    expect(await within(section("Ligações")).findByText("Nenhuma ligação.")).toBeInTheDocument();
  });

  it("shows both prices of a delivery above the contract, never the average", async () => {
    serveContract(() => aContract({ price_per_sack: 11_000, delivered: sacks(600), missing: 0, over_delivered: true }));
    serveContractLinks(() => []);
    servePurchases(() => [aPurchaseAboveContract()]);
    renderPage(<ContractPage id={CONTRACT_ID} />);
    const table = await screen.findByRole("table", { name: "Entregas do contrato" });
    const row = plain(within(table).getAllByRole("row")[1]);
    expect(row).toContain("300,00 sc a R$ 110,00 (preço do contrato)100,00 sc a R$ 120,00 (acima do contrato)R$ 45.000,00");
    expect(row).not.toContain("112,50");
  });

  it("shows a closed contract as history, without actions", async () => {
    serveSaleContract({ ...saleContract, status: "closed", closed_at: "2026-04-02T13:00:00Z" });
    renderPage(<ContractPage id={SALE_CONTRACT_ID} />);
    expect(
      await screen.findByText(
        "Este contrato foi encerrado em 02/04/2026. Ele não recebe mais entregas, fixações nem ligações. O que foi feito continua aqui.",
      ),
    ).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Registrar fixação" })).not.toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Editar" })).not.toBeInTheDocument();
    await waitFor(() => expect(within(section("Ligações")).getByRole("table")).toBeInTheDocument());
    expect(within(section("Ligações")).queryByRole("button", { name: /Ações da ligação/ })).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Mais ações" }));
    const menu = await screen.findByRole("menu");
    expect(within(menu).queryByRole("menuitem", { name: "Encerrar contrato" })).not.toBeInTheDocument();
  });

  it("shows on a closed contract the difference that was charged, with a link to its bill when it can be read", async () => {
    let titleId: string | null = TITLE_ID;
    serveContract(() =>
      aContract({
        status: "closed",
        closed_at: "2026-04-02T13:00:00Z",
        shortfall: {
          owed_by: "partner",
          quantity: sacks(300),
          contract_price: 11_000,
          board_price: 12_500,
          suggested_amount: 450_000,
          amount: 450_000,
          title_id: titleId,
        },
      }),
    );
    serveContractLinks(() => []);
    servePurchases(() => []);
    const { queryClient } = renderPage(<ContractPage id={CONTRACT_ID} />);

    const link = await screen.findByRole("link", { name: "Ver a conta a receber" });
    expect(link).toHaveAttribute("href", `/financeiro/contas-a-receber/${TITLE_ID}`);
    expect(plain(section("O contrato"))).toContain("Cobrança da diferençaR$ 4.500,00");

    titleId = null;
    await queryClient.invalidateQueries();
    await waitFor(() => expect(screen.queryByRole("link", { name: "Ver a conta a receber" })).not.toBeInTheDocument());
    expect(plain(section("O contrato"))).toContain("Cobrança da diferençaR$ 4.500,00");
  });

  it("lets the owner reopen a closed contract with a reason", async () => {
    const bodies: unknown[] = [];
    serveSaleContract({ ...saleContract, status: "closed", closed_at: "2026-04-02T13:00:00Z" });
    server.use(
      http.post("/contracts/{id}/reopen", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(200).json({ data: saleContract });
      }),
    );
    renderPage(<ContractPage id={SALE_CONTRACT_ID} />);

    await userEvent.click(await screen.findByRole("button", { name: "Mais ações" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Reabrir contrato" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Reabrir o contrato?" });
    await userEvent.type(within(dialog).getByRole("textbox", { name: /Motivo da reabertura/ }), "Encerrado por engano.");
    await userEvent.click(within(dialog).getByRole("button", { name: "Reabrir contrato" }));

    await waitFor(() => expect(bodies).toEqual([{ reason: "Encerrado por engano." }]));
  });

  it("warns about a past due date and deliveries above the contract", async () => {
    serveContract(() =>
      aContract({
        payment_term_days: null,
        payment_due_on: addDays(todayInBrasilia(), -3),
        delivered: sacks(520),
      }),
    );
    serveContractLinks(() => []);
    servePurchases(() => []);
    renderPage(<ContractPage id={CONTRACT_ID} />);
    expect(await screen.findByText(/^A data de vencimento do contrato \(.+\) já passou\. As próximas contas vencem no dia de cada compra\.$/)).toBeInTheDocument();
    expect(plain(screen.getByText(/^As entregas passam/))).toBe("As entregas passam do que o contrato prevê em 20,00 sc.");
    expect(await screen.findByText("Nenhuma entrega ainda.")).toBeInTheDocument();
    expect(screen.getByText("As compras deste contrato aparecem aqui.")).toBeInTheDocument();
  });

  it("shows the purge refusal of a receivable with a Não cobrado in the dialog", async () => {
    const message = "Esta conta tem compensações no histórico e não pode ser excluída definitivamente.";
    serveSaleContract();
    server.use(
      http.delete("/fixations/{id}", ({ response }) => response(422).json(errorBody("title_has_offset_history", message))),
    );
    renderPage(<ContractPage id={SALE_CONTRACT_ID} />);
    await userEvent.click(await screen.findByRole("button", { name: "Remover a fixação de 12/03/2026" }));
    const dialog = await screen.findByRole("alertdialog");
    await userEvent.type(within(dialog).getByRole("textbox", { name: /Motivo da remoção/ }), "Preço digitado errado.");
    await userEvent.click(within(dialog).getByRole("button", { name: "Remover" }));
    expect(await within(dialog).findByRole("alert")).toHaveTextContent(message);
  });

  it.each([
    ["who can reverse a baixa", undefined, "estorne a baixa antes."],
    [
      "who can't",
      restrictedTo("contract:read", "fixation:read", "fixation:delete"),
      "peça a quem pode estornar a baixa antes.",
    ],
  ])("says to %s what to do before removing a used fixation already received", async (_, membership, step) => {
    serveSaleContract();
    renderPage(<ContractPage id={SALE_CONTRACT_ID} />, { membership });
    await userEvent.click(await screen.findByRole("button", { name: "Remover a fixação de 10/03/2026" }));
    const dialog = await screen.findByRole("alertdialog");
    expect(dialog).toHaveTextContent(`Com algum valor já recebido, ${step}`);
    expect(dialog).toHaveTextContent(
      "Se a comissão percentual do corretor já foi paga, o pagamento continua registrado e o sistema não desconta sozinho: se a carga ganhar preço de novo, a comissão pode ser lançada inteira. Acerte a diferença com o corretor.",
    );
  });

  it("removes a fixation and shows a refusal for money received", async () => {
    const success = vi.spyOn(notify, "success");
    serveSaleContract();
    let call = 0;
    server.use(
      http.delete("/fixations/{id}", ({ response }) => {
        call += 1;
        if (call === 1) {
          return response(422).json(errorBody("title_has_settlements", "A conta já tem baixas. Estorne as baixas antes."));
        }
        return response(200).json({ data: freeFixation });
      }),
    );
    renderPage(<ContractPage id={SALE_CONTRACT_ID} />);
    await userEvent.click(await screen.findByRole("button", { name: "Remover a fixação de 12/03/2026" }));
    const dialog = await screen.findByRole("alertdialog", { name: /^Remover a fixação de 100,00\ssc a R\$\s130,00 \/ sc\?$/ });
    expect(dialog).not.toHaveTextContent("corretor");
    await userEvent.type(within(dialog).getByRole("textbox", { name: /Motivo da remoção/ }), "Preço digitado errado.");
    await userEvent.click(within(dialog).getByRole("button", { name: "Remover" }));
    const alert = await within(dialog).findByRole("alert");
    expect(alert).toHaveTextContent("A conta já tem baixas. Estorne as baixas antes.");
    await userEvent.click(within(dialog).getByRole("button", { name: "Remover" }));
    await waitFor(() => expect(success).toHaveBeenCalledWith("Fixação removida."));
    await waitFor(() => expect(screen.getByRole("heading", { level: 2, name: "Fixações" })).toHaveFocus());
    expect(FIXATION_ID).toBeTruthy();
  });

  it("keeps the refusal of a fixation whose loads have notes in the dialog, with a link to each note", async () => {
    const message =
      "Esta fixação deu o preço de vendas com nota fiscal autorizada ou em processamento na SEFAZ: 1203, 1204. Cancele as notas antes de remover a fixação.";
    const details = [
      { path: "invoice_id", message: "n1" },
      { path: "invoice_number", message: "1203" },
      { path: "invoice_id", message: "n2" },
      { path: "invoice_number", message: "1204" },
    ];
    serveSaleContract();
    server.use(
      http.delete("/fixations/{id}", ({ response }) =>
        response.untyped(
          Response.json({ error: { code: "sale_invoiced", message, field: null, details } }, { status: 422 }),
        ),
      ),
    );
    renderPage(<ContractPage id={SALE_CONTRACT_ID} />);
    await userEvent.click(await screen.findByRole("button", { name: "Remover a fixação de 12/03/2026" }));
    const dialog = await screen.findByRole("alertdialog");
    await userEvent.type(within(dialog).getByRole("textbox", { name: /Motivo da remoção/ }), "Preço digitado errado.");
    await userEvent.click(within(dialog).getByRole("button", { name: "Remover" }));

    expect(await within(dialog).findByRole("alert")).toHaveTextContent(message);
    expect(within(dialog).getByRole("link", { name: "Ver a nota 1203" })).toHaveAttribute("href", "/fiscal/notas/n1");
    expect(within(dialog).getByRole("link", { name: "Ver a nota 1204" })).toHaveAttribute("href", "/fiscal/notas/n2");
  });

  it("shows the API's message when the fixation's title is marked as paid for a sócio", async () => {
    const failed = vi.spyOn(notify, "error");
    const message = "Esta conta está marcada como paga em nome de um sócio. Desmarque antes de excluir definitivamente.";
    serveSaleContract();
    server.use(
      http.delete("/fixations/{id}", ({ response }) =>
        response(422).json(errorBody("title_has_shareholder_mark", message)),
      ),
    );
    renderPage(<ContractPage id={SALE_CONTRACT_ID} />);
    await userEvent.click(await screen.findByRole("button", { name: "Remover a fixação de 12/03/2026" }));
    const dialog = await screen.findByRole("alertdialog");
    await userEvent.type(within(dialog).getByRole("textbox", { name: /Motivo da remoção/ }), "Preço digitado errado.");
    await userEvent.click(within(dialog).getByRole("button", { name: "Remover" }));
    await waitFor(() => expect(failed).toHaveBeenCalledWith(message));
  });

  it("removes a link and closes the contract", async () => {
    const success = vi.spyOn(notify, "success");
    serveSaleContract();
    server.use(
      http.delete("/contract-links/{id}", ({ params, response }) =>
        response(200).json({
          data: {
            id: String(params.id),
            sale_contract_id: SALE_CONTRACT_ID,
            purchase_contract_id: CONTRACT_ID,
            quantity: sacks(500),
            created_at: "2026-03-11T12:00:00Z",
          },
        }),
      ),
      http.post("/contracts/{id}/close", ({ response }) => response(200).json({ data: { ...saleContract, status: "closed" } })),
    );
    renderPage(<ContractPage id={SALE_CONTRACT_ID} />);
    await userEvent.click(await screen.findByRole("button", { name: "Ações da ligação com Produtor A" }));
    expect(await screen.findByRole("menuitem", { name: "Alterar a quantidade da ligação com Produtor A" })).toBeInTheDocument();
    await userEvent.click(screen.getByRole("menuitem", { name: "Remover a ligação" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Remover a ligação com Produtor A?" });
    await userEvent.click(within(dialog).getByRole("button", { name: "Remover" }));
    await waitFor(() => expect(success).toHaveBeenCalledWith("Ligação removida."));
    await waitFor(() => expect(screen.getByRole("heading", { level: 2, name: "Ligações" })).toHaveFocus());

    await userEvent.click(screen.getByRole("button", { name: "Mais ações" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Encerrar contrato" }));
    const close = await screen.findByRole("alertdialog", { name: "Encerrar o contrato de venda com Empresa B?" });
    expect(close).toHaveTextContent("Faltaram 9.000,00 sc.");
    await userEvent.click(within(close).getByRole("button", { name: "Encerrar contrato" }));
    await waitFor(() => expect(success).toHaveBeenCalledWith("Contrato encerrado."));
  });

  it("asks to tolerate the difference from the menu", async () => {
    const bodies: unknown[] = [];
    serveSaleContract();
    server.use(
      http.post("/contracts/{id}/tolerance", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(200).json({ data: saleContract });
      }),
    );
    renderPage(<ContractPage id={SALE_CONTRACT_ID} />);

    await userEvent.click(await screen.findByRole("button", { name: "Mais ações" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Tolerar diferença" }));

    await waitFor(() => expect(bodies).toEqual([{ tolerated: true }]));
  });

  it("says who tolerated, offers to take it back, and keeps the figures", async () => {
    const tolerated = { at: "2026-03-12T12:00:00Z", by: { user_id: SALE_CONTRACT_ID, name: "Ana" } };
    serveSaleContract({ ...saleContract, tolerated });
    renderPage(<ContractPage id={SALE_CONTRACT_ID} />);

    expect(await screen.findByText(/^Diferença tolerada por Ana em /)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Voltar a avisar" })).toBeInTheDocument();
    expect(plain(section("Andamento"))).toContain("Falta entregar9.000,00 de 10.000,00 sc");
  });

  it("saves the tolerated percentage from the menu", async () => {
    const bodies: unknown[] = [];
    serveSaleContract();
    server.use(
      http.post("/contracts/{id}/tolerance-percent", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(200).json({ data: saleContract });
      }),
    );
    renderPage(<ContractPage id={SALE_CONTRACT_ID} />);

    await userEvent.click(await screen.findByRole("button", { name: "Mais ações" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Tolerância em percentual" }));
    const dialog = await screen.findByRole("dialog", { name: "Tolerância em percentual" });
    await userEvent.type(within(dialog).getByRole("textbox", { name: /Percentual tolerado/ }), "0,5");
    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar" }));

    await waitFor(() => expect(bodies).toEqual([{ percent: "0.50" }]));
  });

  it("shows dashes, and no warning, for a contract without a quantity", async () => {
    serveSaleContract({ ...saleContract, ...WITHOUT_QUANTITY });
    renderPage(<ContractPage id={SALE_CONTRACT_ID} />);

    expect(await screen.findByRole("heading", { level: 1, name: "Contrato de venda · Empresa B" })).toBeInTheDocument();
    const progress = plain(section("Andamento"));
    expect(progress).toContain("Entregue1.000,00 sc");
    expect(progress).toContain("Falta entregar—");
    expect(progress).toContain("Fixado1.000,00 sc");
    expect(progress).toContain("Descoberto—");
    expect(plain(section("O contrato"))).toContain("Quantidade—");
    expect(screen.queryByText(/^As entregas passam do que o contrato prevê/)).not.toBeInTheDocument();
  });

  it("removes a contract with nothing done and goes back to the list", async () => {
    const success = vi.spyOn(notify, "success");
    serveContract(() => aContract());
    serveContractLinks(() => []);
    servePurchases(() => []);
    const bodies: unknown[] = [];
    server.use(
      http.delete("/contracts/{id}", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(200).json({ data: aContract() });
      }),
    );
    renderPage(<ContractPage id={CONTRACT_ID} />);
    await userEvent.click(await screen.findByRole("button", { name: "Mais ações" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Remover" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Remover o contrato de compra com Produtor A?" });
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Motivo" }), " Digitado duas vezes. ");
    await userEvent.click(within(dialog).getByRole("button", { name: "Remover" }));
    await waitFor(() => expect(success).toHaveBeenCalledWith("Contrato removido."));
    expect(bodies).toEqual([{ reason: "Digitado duas vezes." }]);
    expect(router.push).toHaveBeenCalledWith("/comercial/contratos");
  });

  it("replaces the lists the member may not read and shows plain names", async () => {
    serveContract(() => saleContract);
    renderPage(<ContractPage id={SALE_CONTRACT_ID} />, { membership: restrictedTo("contract:read") });
    expect(await screen.findByText("Você não tem permissão para ver as fixações.")).toBeInTheDocument();
    expect(screen.getByText("Você não tem permissão para ver as entregas.")).toBeInTheDocument();
    expect(screen.getByText("Você não tem permissão para ver as ligações.")).toBeInTheDocument();
    expect(within(section("O contrato")).queryByRole("link")).not.toBeInTheDocument();
    expect(within(section("O contrato")).getByText("Empresa B")).toHaveClass("min-w-0", "wrap-anywhere");
    expect(screen.queryByRole("button", { name: "Mais ações" })).not.toBeInTheDocument();
  });

  it("shows the not found state", async () => {
    serveContract(() => null);
    renderPage(<ContractPage id="missing" />);
    expect(await screen.findByRole("heading", { name: "Registro não encontrado" })).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Voltar para contratos" })).toHaveAttribute("href", "/comercial/contratos");
  });
});
