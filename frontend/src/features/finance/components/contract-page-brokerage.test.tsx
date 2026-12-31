import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import type { Contract } from "../api/contracts";
import {
  BROKER_ID,
  BROKER_TITLE_ID,
  SALE_CONTRACT_ID,
  aBrokerage,
  aContract,
  aContractLink,
  aQualityItem,
  aSaleContract,
  sacks,
} from "../test/factories";
import { renderPage, serveContract, serveContractLinks, serveFixations, servePurchases, serveSales } from "../test/helpers";
import { ContractPage } from "./contract-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 40_000 });
configure({ asyncUtilTimeout: 5_000 });

function plain(element: Element | null | undefined): string {
  return (element?.textContent ?? "").replace(/ /g, " ");
}

function section(name: string): HTMLElement {
  const element = screen.getByRole("heading", { level: 2, name }).closest("section");
  if (!element) throw new Error(`No section ${name}`);
  return element;
}

function serve(read: () => Contract) {
  serveContract(() => read());
  serveFixations(() => []);
  serveContractLinks(() => []);
  serveSales(() => []);
  servePurchases(() => []);
  const patches: Record<string, unknown>[] = [];
  return patches;
}

function servePatch(patches: Record<string, unknown>[], next: () => Contract) {
  server.use(
    http.patch("/contracts/{id}", async ({ request, response }) => {
      patches.push((await request.json()) as Record<string, unknown>);
      return response(200).json({ data: next() });
    }),
  );
}

const brokered = aSaleContract({
  number: "004/2026",
  pricing: "fixed",
  price_per_sack: 6_500,
  payment_modality: "on_delivery",
  payment_term_days: null,
  brokerage: aBrokerage(),
  commission_per_sack: 10,
  quality_items: [
    aQualityItem(),
    aQualityItem({ position: 2, name: "Insetos vivos", limit: { kind: "yes_no", value: null, unit: null, allowed: false, text: null } }),
  ],
});

beforeEach(() => resetNavigation());

describe("ContractPage, the number", () => {
  it("names the contract by its number and changes it in a dialog", async () => {
    const success = vi.spyOn(notify, "success");
    let contract = brokered;
    const patches = serve(() => contract);
    servePatch(patches, () => contract);
    renderPage(<ContractPage id={SALE_CONTRACT_ID} />);
    expect(
      await screen.findByRole("heading", { level: 1, name: "Contrato de venda 004/2026 · Empresa B" }),
    ).toBeInTheDocument();
    expect(plain(section("O contrato"))).toContain("Número004/2026");

    await userEvent.click(screen.getByRole("button", { name: "Mudar o número" }));
    const dialog = await screen.findByRole("dialog", { name: "Mudar o número do contrato" });
    expect(dialog).toHaveAccessibleDescription("Contrato de venda 004/2026 · Empresa B · Soja 2025/26");
    const number = within(dialog).getByRole("textbox", { name: "Número do contrato" });
    expect(number).toHaveValue("004/2026");
    expect(number).toHaveAccessibleDescription(
      "Pode ser o número do comprador. Não pode ficar em branco depois de definido.",
    );
    await userEvent.clear(number);
    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar número" }));
    expect(await within(dialog).findByText("Informe o número do contrato.")).toBeInTheDocument();
    contract = { ...brokered, number: "CT-7781" };
    await userEvent.type(number, " CT-7781 ");
    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar número" }));
    await waitFor(() => expect(patches).toEqual([{ number: "CT-7781" }]));
    expect(success).toHaveBeenCalledWith("Número do contrato alterado.");
    expect(
      await screen.findByRole("heading", { level: 1, name: "Contrato de venda CT-7781 · Empresa B" }),
    ).toBeInTheDocument();
  });

  it("gives a number to a contract that has none, also when it is closed, and shows a repeated one under the field", async () => {
    const closed = aContract({ status: "closed", closed_at: "2026-04-02T13:00:00Z" });
    serve(() => closed);
    server.use(
      http.patch("/contracts/{id}", ({ response }) =>
        response(409).json(errorBody("contract_number_in_use", "Já existe um contrato de compra com o número 004/2026.")),
      ),
    );
    renderPage(<ContractPage id="c" />);
    await screen.findByRole("heading", { level: 1, name: "Contrato de compra · Produtor A" });
    expect(screen.getByText("sem número")).toBeInTheDocument();
    expect(screen.getByText("Digite o número que ele tem no papel.")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Dar um número" }));
    const dialog = await screen.findByRole("dialog", { name: "Dar um número ao contrato" });
    expect(dialog).toHaveAccessibleDescription("Contrato de compra · Produtor A · Soja 2025/26: sem número");
    const number = within(dialog).getByRole("textbox", { name: "Número do contrato" });
    expect(number).toHaveValue("");
    await userEvent.type(number, "004/2026");
    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar número" }));
    expect(await within(dialog).findByText("Já existe um contrato de compra com o número 004/2026.")).toBeInTheDocument();
    await waitFor(() => expect(number).toHaveFocus());
  });

  it("offers no number change to a member who may not update", async () => {
    serve(() => brokered);
    renderPage(<ContractPage id="c" />, { membership: restrictedTo("contract:read") });
    await screen.findByRole("heading", { level: 1, name: "Contrato de venda 004/2026 · Empresa B" });
    expect(screen.queryByRole("button", { name: "Mudar o número" })).not.toBeInTheDocument();
  });
});

describe("ContractPage, the standard", () => {
  it("lists the items of a sale contract, and none on a purchase contract", async () => {
    serve(() => brokered);
    const page = renderPage(<ContractPage id={SALE_CONTRACT_ID} />);
    await screen.findByRole("heading", { level: 2, name: "Padrão de classificação" });
    const items = within(section("Padrão de classificação")).getByRole("list", { name: "Padrão de classificação" });
    expect(within(items).getAllByRole("listitem").map((item) => item.textContent)).toEqual([
      "Umidade: até 14,00 %",
      "Insetos vivos: não permitido",
    ]);
    expect(screen.getByRole("link", { name: "Mudar os itens" })).toHaveAttribute(
      "href",
      `/comercial/contratos/${SALE_CONTRACT_ID}/editar`,
    );
    page.unmount();

    serve(() => aSaleContract({ quality_items: [] }));
    const empty = renderPage(<ContractPage id={SALE_CONTRACT_ID} />);
    expect(await screen.findByText("Este contrato não tem padrão de classificação.")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Definir os itens" })).toBeInTheDocument();
    empty.unmount();

    serve(() => aContract());
    renderPage(<ContractPage id="c" />);
    await screen.findByRole("heading", { level: 2, name: "O contrato" });
    expect(screen.queryByRole("heading", { level: 2, name: "Padrão de classificação" })).not.toBeInTheDocument();
  });
});

describe("ContractPage, the broker", () => {
  it("reads Compensada when only an encontro de contas closed the broker's conta", async () => {
    const brokerage = aBrokerage({ title_status: "settled", title_offset_only: true, title_encontro_amount: 9_575 });
    serve(() => ({ ...brokered, brokerage }));
    renderPage(<ContractPage id={SALE_CONTRACT_ID} />);

    await screen.findByRole("heading", { level: 2, name: "Corretor e comissão" });

    expect(within(section("Corretor e comissão")).getByText("Compensada")).toBeInTheDocument();
    expect(within(section("Corretor e comissão")).queryByText("Paga")).not.toBeInTheDocument();
  });

  it("shows the broker, his commission, what was earned, and his conta", async () => {
    serve(() => brokered);
    renderPage(<ContractPage id={SALE_CONTRACT_ID} />);
    await screen.findByRole("heading", { level: 2, name: "Corretor e comissão" });
    const broker = section("Corretor e comissão");
    expect(within(broker).getByRole("link", { name: "Valdemar" })).toHaveAttribute("href", `/parceiros/${BROKER_ID}`);
    expect(plain(broker)).toContain("ComissãoR$ 0,10 por saca de cada venda");
    expect(plain(broker)).toContain("Pagamento ao corretor30/06/2026");
    expect(plain(broker)).toContain("Comissões ganhasR$ 95,75");
    expect(within(broker).getByRole("link", { name: /95,75/ })).toHaveAttribute(
      "href",
      `/financeiro/contas-a-pagar/${BROKER_TITLE_ID}`,
    );
    expect(within(broker).getByRole("link", { name: "Ver as comissões deste contrato" })).toHaveAttribute(
      "href",
      `/financeiro/comissoes?contrato=${SALE_CONTRACT_ID}&periodo=todos`,
    );
    expect(within(broker).getByRole("button", { name: "Mudar a data" })).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Mais ações" }));
    expect(await screen.findByRole("menuitem", { name: "Ver as comissões deste contrato" })).toBeInTheDocument();
  });

  it("hides the commissions and the conta from a member without commission:read", async () => {
    serve(() =>
      ({
        ...brokered,
        brokerage: aBrokerage({ commissions_total: null, title_id: null, title_status: null, title_amount: null, title_has_settlements: null }),
      }),
    );
    renderPage(<ContractPage id={SALE_CONTRACT_ID} />, {
      membership: restrictedTo("contract:read", "contract:update", "partner:read"),
    });
    await screen.findByRole("heading", { level: 2, name: "Corretor e comissão" });
    const broker = section("Corretor e comissão");
    expect(plain(broker)).toContain(
      "Comissões e conta a pagarVocê não tem permissão para ver as comissões do corretor.",
    );
    expect(plain(broker)).not.toContain("R$ 0,00");
    expect(within(broker).queryByRole("link", { name: "Ver as comissões deste contrato" })).not.toBeInTheDocument();
    expect(plain(broker)).toContain(
      "Você não vê os pagamentos do corretor. Se a conta dele já tem pagamento, mudar o corretor, o valor ou a data vale só para as cargas com data a partir de hoje.",
    );
  });

  it.each([
    [
      true,
      undefined,
      "A comissão deste corretor já tem pagamento. Mudar o valor muda o total a pagar a ele, nunca para menos do que já foi pago. A data não muda.",
    ],
    [
      null,
      restrictedTo("contract:read", "contract:update", "partner:read"),
      "Você não vê os pagamentos do corretor. Se a comissão dele já tem pagamento, mudar o valor muda o total a pagar a ele, nunca para menos do que já foi pago, e a data não muda.",
    ],
  ])("says that a new amount changes the whole of a fixed commission (paid: %s)", async (paid, membership, text) => {
    serve(() => ({
      ...brokered,
      brokerage: aBrokerage({ rate: { kind: "fixed", value: 100_000 }, title_has_settlements: paid }),
    }));
    renderPage(<ContractPage id={SALE_CONTRACT_ID} />, { membership });
    expect(await screen.findByText(text)).toBeInTheDocument();
    expect(screen.queryByText(/a partir de hoje/)).not.toBeInTheDocument();
  });

  it("sets the broker's date in a dialog, which tells the conta it creates", async () => {
    const success = vi.spyOn(notify, "success");
    const waiting = { ...brokered, brokerage: aBrokerage({ due_on: null, title_id: null, title_status: null, title_amount: null }) };
    const patches = serve(() => waiting);
    servePatch(patches, () => brokered);
    renderPage(<ContractPage id={SALE_CONTRACT_ID} />);
    await screen.findByRole("heading", { level: 2, name: "Corretor e comissão" });
    const broker = section("Corretor e comissão");
    expect(within(broker).getByText("Sem data")).toBeInTheDocument();
    expect(plain(broker)).toContain("Ainda não há: ela nasce quando você definir a data.");
    await userEvent.click(within(broker).getByRole("button", { name: "Definir a data de pagamento ao corretor Valdemar" }));
    const dialog = await screen.findByRole("dialog", { name: "Data de pagamento ao corretor" });
    expect(plain(within(dialog).getByText(/^Corretor:/))).toBe("Corretor: Valdemar · R$ 0,10 por saca");
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Data de pagamento" }), "30062026");
    await waitFor(() =>
      expect(plain(within(dialog).getAllByText(/^As comissões ganhas somam/)[0])).toBe(
        "As comissões ganhas somam R$ 95,75. Elas viram uma conta a pagar a Valdemar, com vencimento em 30/06/2026.",
      ),
    );
    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar data" }));
    await waitFor(() => expect(patches).toEqual([{ brokerage: { due_on: "2026-06-30" } }]));
    expect(success).toHaveBeenCalledWith("Data de pagamento definida.");
  });

  it("leads to the form when the conta got a payment meanwhile", async () => {
    serve(() => brokered);
    server.use(
      http.patch("/contracts/{id}", ({ response }) =>
        response(422).json(errorBody("title_has_settlements", "A conta já tem baixas. Estorne as baixas antes.")),
      ),
    );
    renderPage(<ContractPage id={SALE_CONTRACT_ID} />);
    await userEvent.click(await screen.findByRole("button", { name: "Mudar a data" }));
    const dialog = await screen.findByRole("dialog", { name: "Mudar a data de pagamento" });
    const date = within(dialog).getByRole("textbox", { name: "Data de pagamento" });
    await userEvent.clear(date);
    await userEvent.type(date, "31072026");
    await waitFor(() =>
      expect(plain(within(dialog).getAllByText(/^A conta a pagar de/)[0])).toBe(
        "A conta a pagar de R$ 95,75 passa a vencer em 31/07/2026.",
      ),
    );
    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar data" }));
    expect(await within(dialog).findByText("A conta já tem baixas. Estorne as baixas antes.")).toBeInTheDocument();
    expect(within(dialog).getByText("A comissão já tem pagamento. Para mudar a data, edite o contrato.")).toBeInTheDocument();
    expect(within(dialog).getByRole("link", { name: "Editar o contrato" })).toHaveAttribute(
      "href",
      `/comercial/contratos/${SALE_CONTRACT_ID}/editar`,
    );
  });

  it("shows the margin after the commission beside the gross margin", async () => {
    serveContract(() => ({
      ...brokered,
      covered: sacks(500),
      margin_per_sack: 500,
      margin_total: 250_000,
      margin_after_commission_per_sack: 490,
      margin_after_commission_total: 245_000,
      average_linked_price: 6_000,
    }));
    serveFixations(() => []);
    serveContractLinks(() => [aContractLink({ purchase_contract: { ...aContractLink().purchase_contract, number: "011/2026" } })]);
    serveSales(() => []);
    renderPage(<ContractPage id={SALE_CONTRACT_ID} />);
    await screen.findByRole("heading", { level: 2, name: "Ligações" });
    await waitFor(() => expect(plain(section("Ligações"))).toContain("Margem por saca após a comissão"));
    const links = plain(section("Ligações"));
    expect(links).toContain("Comissão por sacaR$ 0,10 / scA comissão do corretor deste contrato, por saca.");
    expect(links).toContain("Margem por saca após a comissãoR$ 4,90 / sc");
    expect(links).toContain("Margem total após a comissãoR$ 2.450,00 no total");
    expect(links).toContain("Margem bruta por sacaR$ 5,00 / sc");
    expect(within(section("Ligações")).getByRole("link", { name: "011/2026 · Produtor A" })).toBeInTheDocument();
  });

  it("sends who can't reverse the broker's payment to who can, when removing the contract", async () => {
    serve(() => brokered);
    server.use(
      http.delete("/contracts/{id}", ({ response }) =>
        response(422).json(errorBody("title_has_settlements", "A conta já tem baixas. Estorne as baixas antes.")),
      ),
    );
    renderPage(<ContractPage id={SALE_CONTRACT_ID} />, { membership: restrictedTo("contract:read", "contract:delete") });
    await userEvent.click(await screen.findByRole("button", { name: "Mais ações" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Remover" }));
    const dialog = await screen.findByRole("alertdialog");
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Motivo" }), "Digitado duas vezes.");
    await userEvent.click(within(dialog).getByRole("button", { name: "Remover" }));
    expect(
      await within(dialog).findByText(
        "A conta a pagar do corretor já tem pagamento. Peça a quem pode estornar a baixa dela antes de remover o contrato.",
      ),
    ).toBeInTheDocument();
  });

  it("warns that the broker leaves with the contract and explains a paid conta", async () => {
    serve(() => brokered);
    server.use(
      http.delete("/contracts/{id}", ({ response }) =>
        response(422).json(errorBody("title_has_settlements", "A conta já tem baixas. Estorne as baixas antes.")),
      ),
    );
    renderPage(<ContractPage id={SALE_CONTRACT_ID} />);
    await screen.findByRole("heading", { level: 2, name: "Corretor e comissão" });
    await userEvent.click(screen.getByRole("button", { name: "Mais ações" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Remover" }));
    const dialog = await screen.findByRole("alertdialog", {
      name: "Remover o contrato de venda 004/2026 com Empresa B?",
    });
    expect(plain(dialog)).toContain("O corretor, as comissões e a conta a pagar dele também saem e não voltam.");
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Motivo" }), "Digitado duas vezes.");
    await userEvent.click(within(dialog).getByRole("button", { name: "Remover" }));
    expect(
      await within(dialog).findByText(
        "A conta a pagar do corretor já tem pagamento. Estorne a baixa dela antes de remover o contrato.",
      ),
    ).toBeInTheDocument();
    expect(within(dialog).getByRole("link", { name: "Ver a conta a pagar" })).toHaveAttribute(
      "href",
      `/financeiro/contas-a-pagar/${BROKER_TITLE_ID}`,
    );
  });
});
