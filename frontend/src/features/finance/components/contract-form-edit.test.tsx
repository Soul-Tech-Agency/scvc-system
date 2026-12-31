import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import type { Contract } from "../api/contracts";
import {
  BROKER_ID,
  CONTRACT_ID,
  PRODUCER_ID,
  SALE_CONTRACT_ID,
  SOY_ID,
  aBrokerage,
  aContract,
  aQualityItem,
  aSaleContract,
  sacks,
} from "../test/factories";
import { setupContractForm } from "../test/contract-form";
import { renderPage, serveContract } from "../test/helpers";
import { ContractEditPage, brokerageChanges, contractChanges, locksOf } from "./contract-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 60_000 });
configure({ asyncUtilTimeout: 5_000 });

function plain(text: string | null | undefined): string {
  return (text ?? "").replace(/ /g, " ");
}

function editSetup(contract: Contract) {
  setupContractForm();
  serveContract(() => contract);
  const patches: Record<string, unknown>[] = [];
  server.use(
    http.patch("/contracts/{id}", async ({ request, response }) => {
      patches.push((await request.json()) as Record<string, unknown>);
      return response(200).json({ data: contract });
    }),
  );
  return patches;
}

beforeEach(() => resetNavigation());

describe("ContractEditPage", () => {
  it("is one page with the sections of the steps, locks what a delivery fixed, and sends only what changed", async () => {
    const success = vi.spyOn(notify, "success");
    const patches = editSetup(aContract({ number: "012/2026", delivered: sacks(200) }));
    renderPage(<ContractEditPage id={CONTRACT_ID} />);

    expect(
      await screen.findByRole("heading", { level: 1, name: "Contrato de compra 012/2026 · Produtor A" }),
    ).toBeInTheDocument();
    for (const name of ["O contrato", "Quantidade e preço", "Pagamento", "Entrega", "Corretor (opcional)"]) {
      expect(screen.getByRole("heading", { level: 2, name })).toBeInTheDocument();
    }
    expect(screen.queryByText(/Etapa 1 de/)).not.toBeInTheDocument();
    expect(screen.getByText("Não podem mudar depois do cadastro.")).toBeInTheDocument();
    expect(screen.getAllByText("Já há entregas ou fixações neste contrato.")).toHaveLength(2);
    expect(plain(screen.getByText(/^Pelo menos/).textContent)).toBe("Pelo menos 200,00 sc.");
    const number = screen.getByRole("textbox", { name: "Número do contrato" });
    expect(number).toHaveValue("012/2026");
    expect(number).toHaveAccessibleDescription(
      "Pode ser o número do comprador. Não pode ficar em branco depois de definido.",
    );

    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(success).toHaveBeenCalledWith("Alterações salvas."));
    expect(patches).toEqual([]);
    expect(router.push).toHaveBeenCalledWith(`/comercial/contratos/${CONTRACT_ID}`);

    await userEvent.clear(number);
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    expect(await screen.findByText("Informe o número do contrato.")).toBeInTheDocument();
    await userEvent.type(number, "CT-9");
    await userEvent.click(screen.getByRole("radio", { name: "Numa data fixa" }));
    await userEvent.type(screen.getByRole("textbox", { name: "Data de vencimento" }), "10052026");
    await userEvent.type(screen.getByRole("textbox", { name: /Observações/ }), "Nº 15");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() =>
      expect(patches).toEqual([
        { number: "CT-9", payment_term_days: null, payment_due_on: "2026-05-10", notes: "Nº 15" },
      ]),
    );
  });

  it("leads who opens the address of a removed contract to its page", async () => {
    editSetup(aContract({ deleted_at: "2027-01-10T15:00:00Z", removed_by_name: "Maria" }));
    renderPage(<ContractEditPage id={CONTRACT_ID} />);
    await waitFor(() => expect(router.replace).toHaveBeenCalledWith(`/comercial/contratos/${CONTRACT_ID}`));
    expect(screen.queryByRole("textbox")).not.toBeInTheDocument();
  });

  it("doesn't keep the form of a contract that was already on the screen when it was removed", async () => {
    let contract = aContract();
    editSetup(contract);
    serveContract(() => contract);
    const { queryClient } = renderPage(<ContractEditPage id={CONTRACT_ID} />);
    expect(await screen.findByRole("textbox", { name: /Número do contrato/ })).toBeInTheDocument();
    contract = aContract({ deleted_at: "2027-01-10T15:00:00Z", removed_by_name: "Maria" });
    void queryClient.invalidateQueries();
    await waitFor(() => expect(router.replace).toHaveBeenCalledWith(`/comercial/contratos/${CONTRACT_ID}`));
    expect(screen.queryByRole("textbox")).not.toBeInTheDocument();
  });

  it("asks the paper's number of a contract that has none, and sends nothing when left empty", async () => {
    const patches = editSetup(aContract());
    renderPage(<ContractEditPage id={CONTRACT_ID} />);
    const number = await screen.findByRole("textbox", { name: /Número do contrato/ });
    expect(number).toHaveValue("");
    expect(number).toHaveAccessibleDescription("Digite o número que ele tem no papel.");
    await userEvent.type(screen.getByRole("textbox", { name: /Observações/ }), "x");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(patches).toEqual([{ notes: "x" }]));
  });

  it("puts a number already used under the field", async () => {
    editSetup(aContract({ number: "012/2026" }));
    server.use(
      http.patch("/contracts/{id}", ({ response }) =>
        response(409).json(errorBody("contract_number_in_use", "Já existe um contrato de compra com o número 004/2026.")),
      ),
    );
    renderPage(<ContractEditPage id={CONTRACT_ID} />);
    const number = await screen.findByRole("textbox", { name: "Número do contrato" });
    await userEvent.clear(number);
    await userEvent.type(number, "004/2026");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    expect(await screen.findByText("Já existe um contrato de compra com o número 004/2026.")).toBeInTheDocument();
  });

  it("refuses a quantity below what was used and shows a contract in use", async () => {
    editSetup(aContract({ covered: sacks(300) }));
    server.use(
      http.patch("/contracts/{id}", ({ response }) =>
        response(422).json(errorBody("contract_in_use", "O contrato já tem entregas ou fixações.")),
      ),
    );
    renderPage(<ContractEditPage id={CONTRACT_ID} />);
    const quantity = await screen.findByRole("textbox", { name: "Quantidade" });
    await userEvent.clear(quantity);
    await userEvent.type(quantity, "200");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    expect(plain((await screen.findByText(/^Use pelo menos/)).textContent)).toBe(
      "Use pelo menos 300,00 sc: é o que já foi entregue, fixado ou ligado.",
    );
    await userEvent.clear(quantity);
    await userEvent.type(quantity, "400");
    await userEvent.click(screen.getByRole("radio", { name: "A fixar" }));
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    const alert = (await screen.findByText(/O contrato já tem entregas ou fixações\./)).closest<HTMLElement>("[role=alert]");
    expect(alert).not.toBeNull();
    expect(within(alert as HTMLElement).getByRole("button", { name: "Atualizar" })).toBeInTheDocument();
  });

  it("opens a closed contract read only, with its number, broker, and standard", async () => {
    editSetup(
      aSaleContract({
        number: "004/2026",
        status: "closed",
        closed_at: "2026-04-02T13:00:00Z",
        brokerage: aBrokerage(),
        quality_items: [aQualityItem()],
      }),
    );
    renderPage(<ContractEditPage id="c" />);
    expect(
      await screen.findByText("Este contrato foi encerrado em 02/04/2026. Ele não pode mais ser alterado."),
    ).toBeInTheDocument();
    expect(screen.getByText("004/2026")).toBeInTheDocument();
    expect(screen.getByText("R$ 0,10 por saca de cada venda")).toBeInTheDocument();
    expect(screen.getByText("Umidade: até 14,00 %")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Salvar" })).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Voltar" }));
    expect(router.push).toHaveBeenCalledWith(`/comercial/contratos/${SALE_CONTRACT_ID}`);
  });
});

describe("ContractEditPage, the broker", () => {
  it("offers no new broker once the contract started, and says why", async () => {
    editSetup(aContract({ number: "012/2026", delivered: sacks(200) }));
    renderPage(<ContractEditPage id={CONTRACT_ID} />);

    expect(
      await screen.findByText("O contrato já começou: para incluir um corretor, use outro contrato."),
    ).toBeInTheDocument();
    expect(screen.queryByRole("combobox", { name: /Corretor/ })).not.toBeInTheDocument();
  });

  it("changes only the rate while the broker's conta has no payment", async () => {
    const patches = editSetup(aSaleContract({ brokerage: aBrokerage() }));
    renderPage(<ContractEditPage id="c" />);
    expect(
      await screen.findByText(
        "Enquanto a conta do corretor não tem pagamento, você escolhe ao salvar se a mudança vale para as comissões que já existem.",
      ),
    ).toBeInTheDocument();
    const rate = screen.getByRole("textbox", { name: /Comissão por saca/ });
    expect(rate).toHaveValue("0,10");
    await userEvent.clear(rate);
    await userEvent.type(rate, "12");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await userEvent.click(await screen.findByRole("radio", { name: "Também para as antigas ainda não pagas" }));
    await userEvent.click(screen.getByRole("button", { name: "Continuar" }));
    await waitFor(() =>
      expect(patches).toEqual([{ brokerage: { rate: { kind: "per_sack", value: 12 }, applies_to: "unpaid" } }]),
    );
  });

  it("says no other broker can be added when taking it off a contract that started", async () => {
    editSetup(aSaleContract({ brokerage: aBrokerage(), delivered: sacks(100) }));
    renderPage(<ContractEditPage id="c" />);
    await screen.findByRole("textbox", { name: /Comissão por saca/ });
    await userEvent.click(await screen.findByRole("button", { name: "Limpar corretor" }));
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    expect(await screen.findByRole("alertdialog", { name: "Tirar o corretor Valdemar?" })).toHaveAccessibleDescription(
      /Depois não dá para incluir outro neste contrato; para trocar, escolha o novo em vez de tirar\.$/,
    );
  });

  it("confirms taking the broker off when commissions were earned", async () => {
    const patches = editSetup(aSaleContract({ brokerage: aBrokerage() }));
    renderPage(<ContractEditPage id="c" />);
    await screen.findByRole("textbox", { name: /Comissão por saca/ });
    await userEvent.click(await screen.findByRole("button", { name: "Limpar corretor" }));
    expect(screen.getByText("O corretor sai deste contrato ao salvar.")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Tirar o corretor Valdemar?" });
    expect(dialog).toHaveAccessibleDescription(
      "As comissões já ganhas neste contrato e a conta a pagar do corretor saem junto. Esta ação não pode ser desfeita.",
    );
    await userEvent.click(within(dialog).getByRole("button", { name: "Cancelar" }));
    expect(patches).toEqual([]);

    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await userEvent.click(
      within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Tirar o corretor" }),
    );
    await waitFor(() => expect(patches).toEqual([{ brokerage: null }]));
  });

  it("warns after a payment and locks the date of a fixed commission", async () => {
    editSetup(
      aSaleContract({
        brokerage: aBrokerage({ rate: { kind: "fixed", value: 50_000 }, title_has_settlements: true }),
      }),
    );
    renderPage(<ContractEditPage id="c" />);
    expect(
      await screen.findByText(
        "A comissão deste corretor já tem pagamento. Mudar o valor muda o total a pagar a ele, nunca para menos do que já foi pago. A data não muda. Ao trocar ou tirar o corretor, você escolhe o que fazer com o que falta.",
      ),
    ).toBeInTheDocument();
    expect(screen.getByText("Não muda depois do pagamento.")).toBeInTheDocument();
    expect(screen.queryByRole("textbox", { name: /Data de pagamento ao corretor/ })).not.toBeInTheDocument();
    expect(screen.getByRole("textbox", { name: /Valor da comissão/ })).toHaveValue("500,00");
  });

  it("promises no choice about what is left of a fixed commission to who can't see the bill", async () => {
    editSetup(
      aSaleContract({
        brokerage: aBrokerage({ rate: { kind: "fixed", value: 50_000 }, title_has_settlements: true }),
      }),
    );
    renderPage(<ContractEditPage id="c" />, {
      membership: restrictedTo("contract:read", "contract:update", "commission:read", "partner:read", "product:read", "harvest:read"),
    });
    expect(
      await screen.findByText(
        "A comissão deste corretor já tem pagamento. Mudar o valor muda o total a pagar a ele, nunca para menos do que já foi pago. A data não muda.",
      ),
    ).toBeInTheDocument();
  });

  it("tells a member without commission:read that he does not see the payments, and always asks before removing", async () => {
    editSetup(aSaleContract({ brokerage: aBrokerage({ commissions_total: null, title_has_settlements: null }) }));
    renderPage(<ContractEditPage id="c" />, {
      membership: restrictedTo("contract:read", "contract:update", "partner:read", "product:read", "harvest:read"),
    });
    expect(
      await screen.findByText(
        "Você não vê as comissões nem os pagamentos do corretor. Se a conta dele já tem pagamento, mudar o corretor, o valor ou a data não altera o que já foi ganho nem pago: vale para as cargas com data a partir de hoje.",
      ),
    ).toBeInTheDocument();
    await userEvent.click(await screen.findByRole("button", { name: "Limpar corretor" }));
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    expect(await screen.findByRole("alertdialog")).toHaveAccessibleDescription(
      "As comissões já ganhas neste contrato e a conta a pagar do corretor, se houver, saem junto. Se a conta já tem pagamento, o que foi pago e ganho fica. Esta ação não pode ser desfeita.",
    );
  });

  it("puts a refusal below what was paid under the amount", async () => {
    editSetup(aSaleContract({ brokerage: aBrokerage({ rate: { kind: "fixed", value: 50_000 } }) }));
    server.use(
      http.patch("/contracts/{id}", ({ response }) =>
        response(422).json(
          errorBody("commission_below_paid", "O valor da comissão não pode ficar abaixo do que já foi pago ao corretor."),
        ),
      ),
    );
    renderPage(<ContractEditPage id="c" />);
    const amount = await screen.findByRole("textbox", { name: /Valor da comissão/ });
    await userEvent.clear(amount);
    await userEvent.type(amount, "20000");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    expect(
      await screen.findByText("O valor da comissão não pode ficar abaixo do que já foi pago ao corretor."),
    ).toBeInTheDocument();
  });
});

describe("ContractEditPage, the standard", () => {
  it("sends the whole list when it changed", async () => {
    const patches = editSetup(aSaleContract({ quality_items: [aQualityItem()] }));
    renderPage(<ContractEditPage id="c" />);
    expect(
      await screen.findByText("Os itens valem só para este contrato."),
    ).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Adicionar item" }));
    const name = screen.getByRole("textbox", { name: "Nome do item 2" });
    await waitFor(() => expect(name).toHaveFocus());
    await userEvent.type(name, "Umidade");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    expect(await screen.findByText("Este item já está no padrão.")).toBeInTheDocument();
    await userEvent.clear(name);
    await userEvent.type(name, "Temperatura");
    await userEvent.type(screen.getByRole("textbox", { name: "Limite do item 2" }), "40");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() =>
      expect(patches).toEqual([
        {
          quality_items: [
            { name: "Umidade", limit: { kind: "maximum", value: "14.00", unit: "percent" } },
            { name: "Temperatura", limit: { kind: "maximum", value: "40.00", unit: "percent" } },
          ],
        },
      ]),
    );
  });
});

describe("ContractEditPage, items taken off or refused", () => {
  it("sends an empty list when every item is removed", async () => {
    const patches = editSetup(aSaleContract({ quality_items: [aQualityItem()] }));
    renderPage(<ContractEditPage id="c" />);
    await userEvent.click(await screen.findByRole("button", { name: "Remover o item 1" }));
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(patches).toEqual([{ quality_items: [] }]));
  });

  it("puts the refusal of an item of a closed contract in an alert at the top with a way to reload", async () => {
    editSetup(aSaleContract({ quality_items: [aQualityItem()] }));
    server.use(
      http.patch("/contracts/{id}", ({ response }) =>
        response(422).json(
          errorBody("contract_closed", "O contrato está encerrado e não recebe novas entregas, fixações ou ligações."),
        ),
      ),
    );
    renderPage(<ContractEditPage id="c" />);
    const limit = await screen.findByRole("textbox", { name: "Limite do item 1" });
    await userEvent.clear(limit);
    await userEvent.type(limit, "13");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    const alert = (
      await screen.findByText(/O contrato está encerrado e não recebe novas entregas, fixações ou ligações\./)
    ).closest<HTMLElement>("[role='alert']");
    expect(alert).not.toBeNull();
    expect(within(alert as HTMLElement).getByRole("button", { name: "Atualizar" })).toBeInTheDocument();
  });
});

describe("contract changes", () => {
  const values = {
    kind: "purchase" as const,
    number: null,
    numberTouched: false,
    numberSuggestion: "",
    partner_id: PRODUCER_ID,
    product_id: SOY_ID,
    harvest_id: "other",
    quantity: sacks(500),
    agreed_value: null,
    pricing: "to_be_fixed" as const,
    price_per_sack: null,
    premium: 0,
    payment_modality: "on_delivery" as const,
    payment_term_days: null,
    payment_due_on: null,
    delivery_from: aContract().delivery_from,
    delivery_until: aContract().delivery_until,
    notes: null,
    brokerage: null,
    quality_items: null,
    qualityTouched: false,
    barter_ids: null,
    additional_buyer_ids: null,
  };

  it("computes the update body against the contract", () => {
    const contract = aContract();
    expect(contractChanges(contract, values, locksOf(contract))).toEqual({
      harvest_id: "other",
      pricing: "to_be_fixed",
      price_per_sack: null,
      premium: 0,
      payment_modality: "on_delivery",
      payment_term_days: null,
    });
    expect(contractChanges(contract, values, locksOf({ delivered: 1, fixed: 0, covered: 0 }))).toEqual({
      payment_term_days: null,
    });
  });

  it("sends the additional buyers only when the set changed, and [] to clear it", () => {
    const withBuyer = aContract({
      payment_modality: "term",
      buyers: [
        { partner_id: PRODUCER_ID, name: "A", document: null, principal: true },
        { partner_id: "b2", name: "B", document: null, principal: false },
      ],
    });
    const locks = locksOf(withBuyer);
    const base = { ...values, harvest_id: withBuyer.harvest_id, pricing: "fixed" as const, price_per_sack: withBuyer.price_per_sack, payment_modality: "term" as const };
    expect(contractChanges(withBuyer, { ...base, additional_buyer_ids: ["b2"] }, locks).additional_buyer_ids).toBeUndefined();
    expect(contractChanges(withBuyer, { ...base, additional_buyer_ids: ["b3", "b2"] }, locks).additional_buyer_ids).toEqual(["b3", "b2"]);
    expect(contractChanges(withBuyer, { ...base, additional_buyer_ids: [] }, locks).additional_buyer_ids).toEqual([]);
    expect(contractChanges(withBuyer, { ...base, additional_buyer_ids: null }, locks).additional_buyer_ids).toBeUndefined();
  });

  it("sends the brokerage's changes only", () => {
    const current = aBrokerage();
    const same = { broker_id: BROKER_ID, rate: { kind: "per_sack" as const, cents: 10 }, due_on: "2026-06-30" };
    expect(brokerageChanges(null, null)).toBeUndefined();
    expect(brokerageChanges(null, same)).toEqual({
      broker_id: BROKER_ID,
      rate: { kind: "per_sack", value: 10 },
      due_on: "2026-06-30",
    });
    expect(brokerageChanges(current, same)).toBeUndefined();
    expect(brokerageChanges(current, null)).toBeNull();
    expect(brokerageChanges(current, { ...same, due_on: null })).toEqual({ due_on: null });
    expect(brokerageChanges(current, { ...same, broker_id: "other" })).toEqual({
      broker_id: "other",
      rate: { kind: "per_sack", value: 10 },
      due_on: "2026-06-30",
    });
    const onNet = aBrokerage({ rate: { kind: "percentage", value: "0.5" }, on_net: true });
    const percent = { ...same, rate: { kind: "percentage" as const, percent: "0.50" }, broker_id: "other" };
    expect(brokerageChanges(onNet, { ...percent, on_net: true })).not.toHaveProperty("on_net");
    expect(brokerageChanges(onNet, percent)).toHaveProperty("on_net", false);
    expect(
      brokerageChanges(aBrokerage({ rate: { kind: "percentage", value: "0.5" } }), {
        ...same,
        rate: { kind: "percentage", percent: "0.50" },
      }),
    ).toBeUndefined();
  });
});
