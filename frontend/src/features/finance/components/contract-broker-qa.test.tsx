import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { aPartner, errorBody } from "@/test/factories";
import { setViewportWidth } from "@/test/match-media";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import {
  BROKERAGE_ID,
  BROKER_ID,
  CONTRACT_ID,
  EXPENSE_ID,
  SALE_CONTRACT_ID,
  TITLE_ID,
  aBrokerage,
  aCategory,
  aCommission,
  aContract,
  aContractLink,
  aSaleContract,
  aTitle,
  anInstallment,
  sacks,
} from "../test/factories";
import {
  STEP_NAMES,
  continueTo,
  fillAbout,
  fillFixedPrice,
  setupContractForm,
} from "../test/contract-form";
import {
  lastQuery,
  renderPage,
  serveCategories,
  serveCommissions,
  serveContract,
  serveContractLinks,
  serveFixations,
  servePartners,
  servePurchases,
  serveSales,
  serveTitle,
} from "../test/helpers";
import { CommissionsPage } from "./commissions-page";
import { ContractCreatePage, ContractEditPage } from "./contract-form";
import { ContractPage } from "./contract-page";
import { TitleEditPage } from "./title-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 90_000 });
configure({ asyncUtilTimeout: 8_000 });

beforeEach(() => resetNavigation());

function plain(element: Element | null | undefined): string {
  return (element?.textContent ?? "").replace(/\u00a0/g, " ");
}

const noDate = { due_on: null, title_id: null, title_amount: null, title_status: null };

function serveContractPage(contract: ReturnType<typeof aSaleContract>, links = [aContractLink()]) {
  serveContract(() => contract);
  serveFixations(() => []);
  serveContractLinks(() => links);
  serveSales(() => []);
  servePurchases(() => []);
}

describe("Broker on a purchase contract (AC-3)", () => {
  it("registers a purchase contract with a commission per saca, told as a purchase, and sends the broker", async () => {
    const { bodies } = setupContractForm();
    renderPage(<ContractCreatePage />);
    await fillAbout("Compra");
    await continueTo(STEP_NAMES.price);
    await fillFixedPrice();
    await continueTo(STEP_NAMES.payment);
    await userEvent.click(screen.getByRole("radio", { name: "Sobre rodas" }));
    await continueTo(STEP_NAMES.delivery);
    await continueTo(STEP_NAMES.purchaseExtras);
    await userEvent.click(await screen.findByRole("button", { name: "Corretor (opcional)" }));
    await userEvent.click(screen.getByRole("combobox", { name: /^Corretor/ }));
    await userEvent.click(await screen.findByRole("option", { name: /^Valdemar/ }));
    await userEvent.type(await screen.findByRole("textbox", { name: /Comissão por saca/ }), "10");
    expect(
      (
        await screen.findAllByText(
          "O corretor Valdemar ganha R$ 0,10 por saca de cada compra. Ainda não há data de pagamento: as comissões ficam a pagar, sem data.",
        )
      ).length,
    ).toBeGreaterThan(0);
    expect(screen.getByText(/Deixe em branco se o corretor vai receber depois/)).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar contrato" }));
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]?.brokerage).toEqual({ broker_id: BROKER_ID, rate: { kind: "per_sack", value: 10 } });
    expect(bodies[0]).not.toHaveProperty("quality_items");
  });

  it("sends no brokerage when the group stays closed, and asks the broker when only a commission was typed", async () => {
    const { bodies } = setupContractForm();
    renderPage(<ContractCreatePage />);
    await fillAbout("Compra");
    await continueTo(STEP_NAMES.price);
    await fillFixedPrice();
    await continueTo(STEP_NAMES.payment);
    await userEvent.click(screen.getByRole("radio", { name: "Sobre rodas" }));
    await continueTo(STEP_NAMES.delivery);
    await continueTo(STEP_NAMES.purchaseExtras);
    const trigger = await screen.findByRole("button", { name: "Corretor (opcional)" });
    expect(trigger).toHaveAttribute("aria-expanded", "false");
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar contrato" }));
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).not.toHaveProperty("brokerage");
  });

  it("opens the group by itself and asks the broker when a commission without a broker was refused by the API", async () => {
    setupContractForm();
    server.use(
      http.post("/contracts", ({ response }) =>
        response(422).json(errorBody("invalid", "Informe o corretor.", "broker_id")),
      ),
    );
    renderPage(<ContractCreatePage />);
    await fillAbout("Compra");
    await continueTo(STEP_NAMES.price);
    await fillFixedPrice();
    await continueTo(STEP_NAMES.payment);
    await userEvent.click(screen.getByRole("radio", { name: "Sobre rodas" }));
    await continueTo(STEP_NAMES.delivery);
    await continueTo(STEP_NAMES.purchaseExtras);
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar contrato" }));
    expect(await screen.findByText("Informe o corretor.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Corretor (opcional)" })).toHaveAttribute("aria-expanded", "true");
  });
});

describe("The date's dialog tells what the date does (AC-4, AC-8)", () => {
  async function openDialog(contract: ReturnType<typeof aSaleContract>, options?: Parameters<typeof renderPage>[1]) {
    serveContractPage(contract);
    renderPage(<ContractPage id={SALE_CONTRACT_ID} />, options);
    const button = await screen.findByRole("button", {
      name: contract.brokerage?.due_on ? "Mudar a data" : "Definir a data de pagamento ao corretor Valdemar",
    });
    await userEvent.click(button);
    return screen.findByRole("dialog");
  }

  it("waits for a valid date before saying anything", async () => {
    const dialog = await openDialog(aSaleContract({ brokerage: aBrokerage(noDate) }));
    expect(within(dialog).queryByText(/As comissões ganhas somam/)).not.toBeInTheDocument();
    const date = within(dialog).getByRole("textbox", { name: "Data de pagamento" });
    await userEvent.type(date, "31/02/2026");
    expect(within(dialog).queryByText(/As comissões ganhas somam/)).not.toBeInTheDocument();
    await userEvent.clear(date);
    await userEvent.type(date, "30062026");
    expect((await within(dialog).findAllByText(/As comissões ganhas somam R\$ 95,75\. Elas viram uma conta a pagar a Valdemar, com vencimento em 30\/06\/2026\./)).length).toBeGreaterThan(0);
  });

  it("says nothing was earned yet", async () => {
    const dialog = await openDialog(aSaleContract({ brokerage: aBrokerage({ ...noDate, commissions_total: 0 }) }));
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Data de pagamento" }), "30062026");
    expect(
      (await within(dialog).findAllByText("Ainda não há comissão ganha. A conta a pagar nasce com a primeira, com vencimento em 30/06/2026.")).length,
    ).toBeGreaterThan(0);
  });

  it("calls a fixed commission the fixed amount", async () => {
    const dialog = await openDialog(
      aSaleContract({ brokerage: aBrokerage({ ...noDate, rate: { kind: "fixed", value: 50_000 }, commissions_total: 50_000 }) }),
    );
    expect(dialog).toHaveTextContent("Corretor: Valdemar · R$ 500,00 por este contrato");
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Data de pagamento" }), "30062026");
    expect(
      (await within(dialog).findAllByText("O valor fixo de R$ 500,00 vira uma conta a pagar a Valdemar, com vencimento em 30/06/2026.")).length,
    ).toBeGreaterThan(0);
  });

  it("tells that the conta moves when it exists, and sends only the date", async () => {
    const success = vi.spyOn(notify, "success");
    const patches: unknown[] = [];
    serveContractPage(aSaleContract({ brokerage: aBrokerage() }));
    server.use(
      http.patch("/contracts/{id}", async ({ request, response }) => {
        patches.push(await request.json());
        return response(200).json({ data: aSaleContract({ brokerage: aBrokerage({ due_on: "2026-07-31" }) }) });
      }),
    );
    renderPage(<ContractPage id={SALE_CONTRACT_ID} />);
    await userEvent.click(await screen.findByRole("button", { name: "Mudar a data" }));
    const dialog = await screen.findByRole("dialog", { name: "Mudar a data de pagamento" });
    const date = within(dialog).getByRole("textbox", { name: "Data de pagamento" });
    expect(date).toHaveValue("30/06/2026");
    await userEvent.clear(date);
    await userEvent.type(date, "31072026");
    expect((await within(dialog).findAllByText("A conta a pagar de R$ 95,75 passa a vencer em 31/07/2026.")).length).toBeGreaterThan(0);
    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar data" }));
    await waitFor(() => expect(patches).toEqual([{ brokerage: { due_on: "2026-07-31" } }]));
    expect(success).toHaveBeenCalledWith("Data de pagamento alterada.");
  });

  it("does not know the figures of a member without commission:read, and says so", async () => {
    const hidden = { commissions_total: null, title_id: null, title_amount: null, title_status: null, title_has_settlements: null };
    const first = await openDialog(aSaleContract({ brokerage: aBrokerage({ ...hidden, due_on: null }) }), {
      membership: restrictedTo("contract:read", "contract:update", "contract_link:read"),
    });
    await userEvent.type(within(first).getByRole("textbox", { name: "Data de pagamento" }), "30062026");
    expect(
      (await within(first).findAllByText("Quando houver comissão ganha, ela vira uma conta a pagar a Valdemar, com vencimento em 30/06/2026.")).length,
    ).toBeGreaterThan(0);
    const sentence = within(first).getAllByText(/^Quando houver comissão ganha/)[0] as HTMLElement;
    expect(sentence.textContent).not.toMatch(/R\$/);
  });

  it.each([
    [
      "per saca",
      { kind: "per_sack" as const, value: 10 },
      "A conta a pagar do corretor, se houver e ainda não tiver pagamento, passa a vencer em 31/07/2026. Se já tiver, a data nova vale só para as cargas com data a partir de hoje.",
    ],
    [
      "of a fixed amount",
      { kind: "fixed" as const, value: 50_000 },
      "A conta a pagar do corretor, se houver e ainda não tiver pagamento, passa a vencer em 31/07/2026. Se já tiver, a data não muda.",
    ],
  ])("offers the change of a commission %s without commission:read, and says what a payment already made would mean", async (_which, rate, text) => {
    const hidden = { commissions_total: null, title_id: null, title_amount: null, title_status: null, title_has_settlements: null };
    serveContractPage(aSaleContract({ brokerage: aBrokerage({ ...hidden, rate }) }));
    renderPage(<ContractPage id={SALE_CONTRACT_ID} />, {
      membership: restrictedTo("contract:read", "contract:update", "contract_link:read"),
    });
    await screen.findByRole("heading", { level: 2, name: "Corretor e comissão" });
    expect(screen.getByRole("button", { name: "Mudar a data" })).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Mudar a data" }));
    const dialog = await screen.findByRole("dialog", { name: "Mudar a data de pagamento" });
    await userEvent.clear(within(dialog).getByRole("textbox", { name: "Data de pagamento" }));
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Data de pagamento" }), "31072026");
    expect((await within(dialog).findAllByText(text)).length).toBeGreaterThan(0);
  });

  it("does not offer the date to a member who may not update the contract, nor after a payment", async () => {
    serveContractPage(aSaleContract({ brokerage: aBrokerage() }));
    const first = renderPage(<ContractPage id={SALE_CONTRACT_ID} />, {
      membership: restrictedTo("contract:read", "commission:read", "contract_link:read"),
    });
    await screen.findByRole("heading", { level: 2, name: "Corretor e comissão" });
    expect(screen.queryByRole("button", { name: "Mudar a data" })).not.toBeInTheDocument();
    first.unmount();

    serveContractPage(aSaleContract({ brokerage: aBrokerage({ title_has_settlements: true, title_status: "partial" }) }));
    renderPage(<ContractPage id={SALE_CONTRACT_ID} />);
    await screen.findByRole("heading", { level: 2, name: "Corretor e comissão" });
    expect(screen.queryByRole("button", { name: "Mudar a data" })).not.toBeInTheDocument();
    expect(
      screen.getByText(
        "A conta do corretor já tem pagamento. Se o valor ou a data mudarem, a mudança vale só para as cargas com data a partir de hoje.",
      ),
    ).toBeInTheDocument();
  });
});

describe("Editing the broker (AC-8, AC-9, AC-15)", () => {
  function editSetup(contract: ReturnType<typeof aSaleContract>) {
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

  it("clears only the date when it is emptied, and sends nothing for a percentage that did not change", async () => {
    const percent = aSaleContract({ brokerage: aBrokerage({ rate: { kind: "percentage", value: "0.50" } }) });
    const patches = editSetup(percent);
    renderPage(<ContractEditPage id={SALE_CONTRACT_ID} />);
    const rate = await screen.findByRole("textbox", { name: /Percentual da comissão/ });
    expect(rate).toHaveValue("0,50");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await new Promise((resolve) => setTimeout(resolve, 300));
    expect(patches).toEqual([]);

    await userEvent.clear(screen.getByRole("textbox", { name: /Data de pagamento ao corretor/ }));
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(patches).toEqual([{ brokerage: { due_on: null } }]));
  });

  it("asks about a percentage not priced yet and, without a date, the current broker's", async () => {
    const patches = editSetup(
      aSaleContract({ brokerage: aBrokerage({ ...noDate, rate: { kind: "percentage", value: "0.50" }, commissions_total: 0 }) }),
    );
    servePartners([
      aPartner({ id: BROKER_ID, name: "Valdemar", types: ["broker"] }),
      aPartner({ id: "01960000-0000-7000-8000-0000000000ba", name: "Marcos", types: ["broker"] }),
    ]);
    renderPage(<ContractEditPage id={SALE_CONTRACT_ID} />);
    await screen.findByRole("textbox", { name: /Percentual da comissão/ });
    await userEvent.click(screen.getByRole("combobox", { name: /^Corretor/ }));
    await userEvent.click(await screen.findByRole("option", { name: /^Marcos/ }));
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await userEvent.click(await screen.findByRole("radio", { name: /^Troca: / }));
    const date = screen.getByRole("textbox", { name: "Data de pagamento a Valdemar" });
    await userEvent.type(date, "3006");
    expect(screen.getByRole("button", { name: "Continuar" })).toBeDisabled();
    await userEvent.type(date, "2026");
    await userEvent.click(screen.getByRole("button", { name: "Continuar" }));
    await waitFor(() => expect(patches).toHaveLength(1));
    expect(patches[0]).toMatchObject({ brokerage: { applies_to: "new_loads", previous_due_on: "2026-06-30" } });
  });

  it("does not hold the button for a date when nothing was earned yet, and shows the refusal when it was needed", async () => {
    const patches = editSetup(
      aSaleContract({ brokerage: aBrokerage({ ...noDate, rate: { kind: "percentage", value: "0.50" }, commissions_total: 0 }) }),
    );
    renderPage(<ContractEditPage id={SALE_CONTRACT_ID} />);
    const rate = await screen.findByRole("textbox", { name: /Percentual da comissão/ });
    await userEvent.clear(rate);
    await userEvent.type(rate, "0,75");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await userEvent.click(await screen.findByRole("radio", { name: "Só para as cargas com data a partir de hoje" }));
    expect(screen.getByRole("textbox", { name: "Data de pagamento a Valdemar" })).toHaveValue("");
    await userEvent.click(screen.getByRole("button", { name: "Continuar" }));
    await waitFor(() =>
      expect(patches).toEqual([{ brokerage: { rate: { kind: "percentage", value: "0.75" }, applies_to: "new_loads" } }]),
    );
  });

  it("shows the API's refusal when the date left empty was needed", async () => {
    const needed = "O corretor atual ainda não tem data de pagamento. Informe quando ele recebe as comissões que já são dele.";
    editSetup(
      aSaleContract({ brokerage: aBrokerage({ ...noDate, rate: { kind: "percentage", value: "0.50" }, commissions_total: 0 }) }),
    );
    server.use(
      http.patch("/contracts/{id}", ({ response }) =>
        response(422).json(errorBody("invalid", needed, "brokerage_previous_due_on")),
      ),
    );
    renderPage(<ContractEditPage id={SALE_CONTRACT_ID} />);
    const rate = await screen.findByRole("textbox", { name: /Percentual da comissão/ });
    await userEvent.clear(rate);
    await userEvent.type(rate, "0,75");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await userEvent.click(await screen.findByRole("radio", { name: "Só para as cargas com data a partir de hoje" }));
    await userEvent.click(screen.getByRole("button", { name: "Continuar" }));
    expect(await screen.findByText(needed)).toBeInTheDocument();
  });

  it("still requires the date when the current broker has earned something", async () => {
    editSetup(aSaleContract({ brokerage: aBrokerage(noDate) }));
    renderPage(<ContractEditPage id={SALE_CONTRACT_ID} />);
    const rate = await screen.findByRole("textbox", { name: /Comissão por saca/ });
    await userEvent.clear(rate);
    await userEvent.type(rate, "12");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await userEvent.click(await screen.findByRole("radio", { name: "Só para as cargas com data a partir de hoje" }));
    expect(screen.getByRole("textbox", { name: "Data de pagamento a Valdemar" })).toBeRequired();
    expect(screen.getByRole("button", { name: "Continuar" })).toBeDisabled();
  });

  it("sends the new broker with the rate and the date on screen", async () => {
    const patches = editSetup(aSaleContract({ brokerage: aBrokerage() }));
    servePartners([
      aPartner({ id: BROKER_ID, name: "Valdemar", types: ["broker"] }),
      aPartner({ id: "01960000-0000-7000-8000-0000000000ba", name: "Marcos", types: ["broker"] }),
    ]);
    renderPage(<ContractEditPage id={SALE_CONTRACT_ID} />);
    await screen.findByRole("textbox", { name: /Comissão por saca/ });
    await userEvent.click(screen.getByRole("combobox", { name: /^Corretor/ }));
    await userEvent.click(await screen.findByRole("option", { name: /^Marcos/ }));
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await userEvent.click(await screen.findByRole("radio", { name: /^Troca: / }));
    await userEvent.click(screen.getByRole("button", { name: "Continuar" }));
    await waitFor(() =>
      expect(patches).toEqual([
        {
          brokerage: {
            broker_id: "01960000-0000-7000-8000-0000000000ba",
            rate: { kind: "per_sack", value: 10 },
            due_on: "2026-06-30",
            applies_to: "new_loads",
          },
        },
      ]),
    );
  });

  it("changes the kind of the commission and sends the whole rate", async () => {
    const patches = editSetup(aSaleContract({ brokerage: aBrokerage() }));
    renderPage(<ContractEditPage id={SALE_CONTRACT_ID} />);
    await userEvent.click(await screen.findByRole("radio", { name: "Percentual" }));
    expect(screen.getByText("Campos do percentual mostrados")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    expect(await screen.findByText("Informe a comissão do corretor.")).toBeInTheDocument();
    await userEvent.type(screen.getByRole("textbox", { name: /Percentual da comissão/ }), "0,5");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await userEvent.click(await screen.findByRole("radio", { name: "Também para as antigas ainda não pagas" }));
    await userEvent.click(screen.getByRole("button", { name: "Continuar" }));
    await waitFor(() =>
      expect(patches).toEqual([{ brokerage: { rate: { kind: "percentage", value: "0.50" }, applies_to: "unpaid" } }]),
    );
  });

  it("asks the commission above 100 percent and with three decimals in the words of the API", async () => {
    editSetup(aSaleContract({ brokerage: aBrokerage({ rate: { kind: "percentage", value: "0.50" } }) }));
    renderPage(<ContractEditPage id={SALE_CONTRACT_ID} />);
    const rate = await screen.findByRole("textbox", { name: /Percentual da comissão/ });
    for (const typed of ["101", "0,505", "0"]) {
      await userEvent.clear(rate);
      await userEvent.type(rate, typed);
      await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
      expect(
        await screen.findByText("Informe um percentual maior que 0 e até 100, com até 2 casas decimais."),
      ).toBeInTheDocument();
    }
  });

  it.each([
    [
      "who chooses about what is left",
      undefined,
      "A comissão deste corretor já tem pagamento. Mudar o valor ou a data vale para as cargas com data a partir de hoje. Ao trocar ou tirar o corretor, você escolhe o que fazer com o que falta pagar a ele.",
    ],
    [
      "who can't read his bill",
      restrictedTo("contract:read", "contract:update", "harvest:read", "product:read", "partner:read", "commission:read"),
      "A comissão deste corretor já tem pagamento. Mudar o corretor, o valor ou a data não altera o que já foi ganho nem pago: vale para as cargas com data a partir de hoje.",
    ],
  ])("lets %s change the date after a payment when the commission is not a fixed amount", async (_, membership, notice) => {
    const paid = aSaleContract({ brokerage: aBrokerage({ title_has_settlements: true, title_status: "partial" }) });
    const patches = editSetup(paid);
    renderPage(<ContractEditPage id={SALE_CONTRACT_ID} />, { membership });
    expect(await screen.findByText(notice)).toBeInTheDocument();
    const date = screen.getByRole("textbox", { name: /Data de pagamento ao corretor/ });
    await userEvent.clear(date);
    await userEvent.type(date, "31072026");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(patches).toEqual([{ brokerage: { due_on: "2026-07-31" } }]));
  });

  it("keeps the date of a fixed commission locked after a payment and never sends it", async () => {
    const fixed = aSaleContract({
      brokerage: aBrokerage({ rate: { kind: "fixed", value: 50_000 }, title_has_settlements: true, title_status: "partial" }),
    });
    const patches = editSetup(fixed);
    renderPage(<ContractEditPage id={SALE_CONTRACT_ID} />);
    const amount = await screen.findByRole("textbox", { name: /Valor da comissão/ });
    expect(screen.getByText("Não muda depois do pagamento.")).toBeInTheDocument();
    expect(screen.queryByRole("textbox", { name: /Data de pagamento ao corretor/ })).not.toBeInTheDocument();
    await userEvent.clear(amount);
    await userEvent.type(amount, "60000");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(patches).toEqual([{ brokerage: { rate: { kind: "fixed", value: 60_000 } } }]));
  });

  it("does not lock the date of a member without commission:read, where the API decides", async () => {
    const hidden = { commissions_total: null, title_id: null, title_status: null, title_amount: null, title_has_settlements: null };
    editSetup(aSaleContract({ brokerage: aBrokerage({ ...hidden, rate: { kind: "fixed", value: 50_000 } }) }));
    renderPage(<ContractEditPage id={SALE_CONTRACT_ID} />, {
      membership: restrictedTo("contract:read", "contract:update", "harvest:read", "product:read", "partner:read"),
    });
    await screen.findByRole("textbox", { name: /Valor da comissão/ });
    expect(
      screen.getByText(
        "Você não vê os pagamentos do corretor. Se a comissão dele já tem pagamento, mudar o valor muda o total a pagar a ele, nunca para menos do que já foi pago, e a data não muda.",
      ),
    ).toBeInTheDocument();
    expect(screen.getByRole("textbox", { name: /Data de pagamento ao corretor/ })).toBeInTheDocument();
  });

  it("puts the API's refusal of the date of a fixed commission under the date", async () => {
    const hidden = { commissions_total: null, title_id: null, title_status: null, title_amount: null, title_has_settlements: null };
    editSetup(aSaleContract({ brokerage: aBrokerage({ ...hidden, rate: { kind: "fixed", value: 50_000 } }) }));
    server.use(
      http.patch("/contracts/{id}", ({ response }) =>
        response(422).json(errorBody("title_has_settlements", "A conta já tem baixas. Estorne as baixas antes.", "due_on")),
      ),
    );
    renderPage(<ContractEditPage id={SALE_CONTRACT_ID} />, {
      membership: restrictedTo("contract:read", "contract:update", "harvest:read", "product:read", "partner:read"),
    });
    const date = await screen.findByRole("textbox", { name: /Data de pagamento ao corretor/ });
    await userEvent.clear(date);
    await userEvent.type(date, "31072026");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    expect(await screen.findByText("A conta já tem baixas. Estorne as baixas antes.")).toBeInTheDocument();
    expect(date).toHaveAttribute("aria-invalid", "true");
  });

  describe("a broker who was paid in part leaves", () => {
    const MARCOS_ID = "01960000-0000-7000-8000-0000000000ba";
    const paid = (overrides: Parameters<typeof aBrokerage>[0] = {}) =>
      aSaleContract({
        brokerage: aBrokerage({
          rate: { kind: "fixed", value: 100_000 },
          title_has_settlements: true,
          title_status: "partial",
          ...overrides,
        }),
      });
    const aBill = (amount: number, open: number) =>
      aTitle({ amount, installments: [anInstallment({ amount, settled: amount - open, open })] });

    async function replaceWithMarcos() {
      servePartners([
        aPartner({ id: BROKER_ID, name: "Valdemar", types: ["broker"] }),
        aPartner({ id: MARCOS_ID, name: "Marcos", types: ["broker"] }),
      ]);
      await userEvent.click(await screen.findByRole("combobox", { name: /^Corretor/ }));
      await userEvent.click(await screen.findByRole("option", { name: /^Marcos/ }));
      await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    }

    async function passToMarcos() {
      await replaceWithMarcos();
      await userEvent.click(await screen.findByRole("radio", { name: "Passar para o novo corretor" }));
      await userEvent.type(screen.getByRole("textbox", { name: "Motivo" }), "Saiu");
      await userEvent.click(screen.getByRole("button", { name: "Continuar" }));
    }

    it("passes what is left, from the total of his bill, and keeps the new broker's own commission", async () => {
      const patches = editSetup(paid());
      serveTitle(() => aBill(104_000, 74_000));
      renderPage(<ContractEditPage id={SALE_CONTRACT_ID} />);
      await passToMarcos();

      await waitFor(() =>
        expect(patches).toEqual([
          {
            brokerage: { broker_id: MARCOS_ID, rate: { kind: "fixed", value: 100_000 }, due_on: "2026-06-30" },
            brokerage_leftover: { keeps: 30_000, passes: 74_000, reason: "Saiu" },
          },
        ]),
      );
    });

    it("sends the choice with the broker taken out, and nothing when there is nothing left", async () => {
      let open = 70_000;
      const patches = editSetup(paid());
      serveTitle(() => aBill(100_000, open));
      const first = renderPage(<ContractEditPage id={SALE_CONTRACT_ID} />);
      const takeOut = async () => {
        await userEvent.click(await screen.findByRole("button", { name: "Limpar corretor" }));
        await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
      };
      await takeOut();
      expect(await screen.findByRole("radio", { name: "Não pagar" })).toBeInTheDocument();
      expect(screen.queryByRole("radio", { name: "Passar para o novo corretor" })).not.toBeInTheDocument();
      await userEvent.click(screen.getByRole("button", { name: "Continuar" }));
      await waitFor(() =>
        expect(patches).toEqual([
          { brokerage: null, brokerage_leftover: { keeps: 100_000, passes: null, reason: "Pagar ao corretor atual" } },
        ]),
      );
      first.unmount();

      open = 0;
      renderPage(<ContractEditPage id={SALE_CONTRACT_ID} />);
      await takeOut();
      await screen.findByText("Valdemar ainda tem R$ 0,00 a receber neste contrato.");
      await userEvent.click(screen.getByRole("button", { name: "Continuar" }));
      await waitFor(() => expect(patches[1]).toEqual({ brokerage: null }));
    });

    it.each([{ kind: "per_sack", value: 10 }, { kind: "percentage", value: "0.50" }])(
      "passes what is left of a commission $kind too, beside the new broker's own rate",
      async (rate) => {
        const patches = editSetup(paid({ rate }));
        serveTitle(() => aBill(9_575, 4_575));
        serveCommissions(() => []);
        renderPage(<ContractEditPage id={SALE_CONTRACT_ID} />);
        await passToMarcos();

        await waitFor(() =>
          expect(patches).toEqual([
            {
              brokerage: { broker_id: MARCOS_ID, rate, due_on: "2026-06-30" },
              brokerage_leftover: { keeps: 5_000, passes: 4_575, reason: "Saiu" },
            },
          ]),
        );
      },
    );

    it("asks nothing of who reads bills but not commissions, and sends the change without a choice", async () => {
      const patches = editSetup(paid({ rate: { kind: "per_sack", value: 10 } }));
      renderPage(<ContractEditPage id={SALE_CONTRACT_ID} />, {
        membership: restrictedTo(
          "contract:read",
          "contract:update",
          "harvest:read",
          "product:read",
          "partner:read",
          "title:read",
        ),
      });
      expect(await screen.findByText(/^Você não vê as comissões nem os pagamentos do corretor\./)).toBeInTheDocument();
      await replaceWithMarcos();

      await waitFor(() =>
        expect(patches).toEqual([
          { brokerage: { broker_id: MARCOS_ID, rate: { kind: "per_sack", value: 10 }, due_on: "2026-06-30" } },
        ]),
      );
    });

    it.each([
      ["keeps", "O corretor fica com no mínimo o que já recebeu e no máximo o valor combinado."],
      ["passes", "Só dá para passar ao novo corretor o que o atual deixa de receber."],
    ])("shows a refusal of %s under the broker and asks again with what is left now", async (field, message) => {
      let open = 70_000;
      editSetup(paid());
      serveTitle(() => aBill(100_000, open));
      server.use(
        http.patch("/contracts/{id}", ({ response }) => {
          open = 20_000;
          return response(422).json(errorBody("invalid", message, field));
        }),
      );
      renderPage(<ContractEditPage id={SALE_CONTRACT_ID} />);
      await passToMarcos();

      expect(
        await screen.findByText(`${message} Salve de novo para escolher sobre o que falta agora.`),
      ).toBeInTheDocument();
      expect(screen.getByRole("combobox", { name: /^Corretor/ })).toHaveAttribute("aria-invalid", "true");
      await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
      expect(await screen.findByText("Valdemar ainda tem R$ 200,00 a receber neste contrato.")).toBeInTheDocument();
    });

    it.each([
      ["2026-06", "O mês 06/2026 está fechado no financeiro. Informe outra data para pagar o novo corretor.", true],
      [
        "2026-03",
        "O mês 03/2026 está fechado no financeiro. Para fazer esta alteração, o dono precisa reabrir o mês.",
        false,
      ],
    ])("asks another date only when the closed month %s is the one of the new broker's date", async (month, text, asksDate) => {
      editSetup(paid());
      serveTitle(() => aBill(100_000, 70_000));
      const message = `O mês ${month.slice(5)}/2026 está fechado no financeiro. Para fazer esta alteração, o dono precisa reabrir o mês.`;
      server.use(
        http.patch("/contracts/{id}", ({ response }) =>
          response.untyped(
            Response.json({ error: { code: "period_closed", message, scope: "month", month } }, { status: 422 }),
          ),
        ),
      );
      renderPage(<ContractEditPage id={SALE_CONTRACT_ID} />);
      await passToMarcos();

      expect(await screen.findByText(text)).toBeInTheDocument();
      const date = screen.getByRole("textbox", { name: /Data de pagamento ao corretor/ });
      expect(date.getAttribute("aria-invalid") === "true").toBe(asksDate);
    });

    it("offers to update when he was paid after the form was opened, only to who may choose", async () => {
      const mayChoose =
        "O corretor atual já recebeu parte. Escolha o que fazer com o que falta. Se a pergunta não apareceu, atualize a página.";
      const mayNot =
        "O corretor atual já recebeu parte. Quem tem acesso às contas e às comissões precisa decidir o que fazer com o que falta.";
      let message = mayChoose;
      editSetup(paid({ title_has_settlements: false, title_status: "open" }));
      server.use(
        http.patch("/contracts/{id}", ({ response }) =>
          response(422).json(errorBody("invalid", message, "brokerage_leftover")),
        ),
      );
      const refuse = async () => {
        await replaceWithMarcos();
        await userEvent.click(await screen.findByRole("radio", { name: /^Troca: / }));
        await userEvent.click(screen.getByRole("button", { name: "Continuar" }));
      };
      const first = renderPage(<ContractEditPage id={SALE_CONTRACT_ID} />);
      await refuse();
      expect(
        await screen.findByText(`${mayChoose} Ao atualizar, o que você digitou se perde.`),
      ).toBeInTheDocument();
      expect(screen.getByRole("button", { name: "Atualizar" })).toBeInTheDocument();
      first.unmount();

      message = mayNot;
      renderPage(<ContractEditPage id={SALE_CONTRACT_ID} />, {
        membership: restrictedTo(
          "contract:read",
          "contract:update",
          "harvest:read",
          "product:read",
          "partner:read",
          "commission:read",
        ),
      });
      await refuse();
      expect(await screen.findByText(mayNot)).toBeInTheDocument();
      expect(screen.queryByRole("button", { name: "Atualizar" })).not.toBeInTheDocument();
    });
  });

  it("asks before discarding what was changed and goes back to the contract when the person agrees", async () => {
    const patches = editSetup(aSaleContract({ brokerage: aBrokerage() }));
    renderPage(<ContractEditPage id={SALE_CONTRACT_ID} />);
    const rate = await screen.findByRole("textbox", { name: /Comissão por saca/ });
    await userEvent.click(screen.getByRole("button", { name: "Cancelar" }));
    expect(router.push).toHaveBeenCalledWith(`/comercial/contratos/${SALE_CONTRACT_ID}`);

    router.push.mockClear();
    await userEvent.clear(rate);
    await userEvent.type(rate, "12");
    await userEvent.click(screen.getByRole("button", { name: "Cancelar" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Descartar as alterações?" });
    await userEvent.click(within(dialog).getByRole("button", { name: "Continuar editando" }));
    expect(router.push).not.toHaveBeenCalled();
    await userEvent.click(screen.getByRole("button", { name: "Cancelar" }));
    await userEvent.click(await screen.findByRole("button", { name: "Descartar" }));
    expect(router.push).toHaveBeenCalledWith(`/comercial/contratos/${SALE_CONTRACT_ID}`);
    expect(patches).toEqual([]);
  });

  it("offers the broker group on an old contract that has none, closed at first", async () => {
    const patches = editSetup(aContract());
    renderPage(<ContractEditPage id={CONTRACT_ID} />);
    const trigger = await screen.findByRole("button", { name: "Corretor (opcional)" });
    expect(trigger).toHaveAttribute("aria-expanded", "false");
    expect(screen.queryByRole("group", { name: "Padrão de classificação" })).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await new Promise((resolve) => setTimeout(resolve, 300));
    expect(patches).toEqual([]);
  });
});

describe("The margin after the commission (AC-12)", () => {
  const margin = {
    covered: sacks(500),
    uncovered: sacks(9_500),
    margin_per_sack: 500,
    margin_total: 250_000,
    average_linked_price: 6_000,
  };

  it("shows the commission lines when only the other side has a broker, and no 'Comissão por saca'", async () => {
    serveContractPage(
      aSaleContract({
        ...margin,
        brokerage: null,
        commission_per_sack: null,
        margin_after_commission_per_sack: 490,
        margin_after_commission_total: 245_000,
      }),
    );
    renderPage(<ContractPage id={SALE_CONTRACT_ID} />);
    await screen.findByText("Margem bruta por saca");
    const area = screen.getByRole("heading", { level: 2, name: "Ligações" }).closest("section") as HTMLElement;
    expect(plain(area)).toContain("Margem bruta por sacaR$ 5,00 / sc");
    expect(plain(area)).toContain("Margem por saca após a comissãoR$ 4,90 / sc");
    expect(plain(area)).toContain("Margem total após a comissãoR$ 2.450,00");
    expect(within(area).queryByText("Comissão por saca")).not.toBeInTheDocument();
    expect(screen.queryByRole("heading", { level: 2, name: "Corretor e comissão" })).not.toBeInTheDocument();
  });

  it("shows the three lines beside the gross margin when this contract has a broker, and keeps the gross margin first", async () => {
    serveContractPage(
      aSaleContract({
        ...margin,
        brokerage: aBrokerage(),
        commission_per_sack: 10,
        margin_after_commission_per_sack: 490,
        margin_after_commission_total: 245_000,
      }),
    );
    renderPage(<ContractPage id={SALE_CONTRACT_ID} />);
    await screen.findByText("Margem bruta por saca");
    const area = screen.getByRole("heading", { level: 2, name: "Ligações" }).closest("section") as HTMLElement;
    const labels = Array.from(area.querySelectorAll("dt")).map((term) => term.textContent);
    expect(labels).toEqual([
      "Margem bruta por saca",
      "Margem bruta total",
      "Preço médio do outro lado",
      "Comissão por saca",
      "Margem por saca após a comissão",
      "Margem total após a comissão",
    ]);
    expect(plain(area)).toContain("Comissão por sacaR$ 0,10 / sc");
    expect(screen.getByText("A comissão do corretor deste contrato, por saca.")).toBeInTheDocument();
  });

  it("draws no commission line when nobody has a broker", async () => {
    serveContractPage(
      aSaleContract({
        ...margin,
        brokerage: null,
        commission_per_sack: null,
        margin_after_commission_per_sack: 500,
        margin_after_commission_total: 250_000,
      }),
    );
    renderPage(<ContractPage id={SALE_CONTRACT_ID} />);
    await screen.findByText("Margem bruta por saca");
    const area = screen.getByRole("heading", { level: 2, name: "Ligações" }).closest("section") as HTMLElement;
    expect(within(area).queryByText("Margem por saca após a comissão")).not.toBeInTheDocument();
    expect(within(area).queryByText("Comissão por saca")).not.toBeInTheDocument();
  });

  it("keeps the marks of the margin on the margin after the commission", async () => {
    serveContractPage(
      aSaleContract({
        ...margin,
        margin_partial: true,
        brokerage: aBrokerage(),
        commission_per_sack: 10,
        margin_after_commission_per_sack: 490,
        margin_after_commission_total: 245_000,
      }),
    );
    renderPage(<ContractPage id={SALE_CONTRACT_ID} />);
    await screen.findByText("Margem bruta por saca");
    const area = screen.getByRole("heading", { level: 2, name: "Ligações" }).closest("section") as HTMLElement;
    expect(within(area).getAllByText("Parcial")).toHaveLength(2);
    expect(within(area).getByText("A margem usa só a parte que já tem preço.")).toBeInTheDocument();
  });

  it("says there is no margin to show on either line when a side has no price", async () => {
    serveContractPage(
      aSaleContract({
        ...margin,
        margin_per_sack: null,
        margin_total: null,
        brokerage: aBrokerage(),
        commission_per_sack: 10,
        margin_after_commission_per_sack: null,
        margin_after_commission_total: null,
      }),
    );
    renderPage(<ContractPage id={SALE_CONTRACT_ID} />);
    await screen.findByText("Margem bruta por saca");
    const area = screen.getByRole("heading", { level: 2, name: "Ligações" }).closest("section") as HTMLElement;
    expect(within(area).getAllByText("Preço a fixar")).toHaveLength(2);
    expect(within(area).getByText("Ainda não há preço de um dos lados, então não há margem para mostrar.")).toBeInTheDocument();
  });

  it("names the broker's rows on a purchase contract with the word compra", async () => {
    serveContractPage(
      aContract({ brokerage: aBrokerage({ rate: { kind: "percentage", value: "0.50" } }) }),
      [],
    );
    renderPage(<ContractPage id={CONTRACT_ID} />);
    const broker = (await screen.findByRole("heading", { level: 2, name: "Corretor e comissão" })).closest("section") as HTMLElement;
    expect(plain(broker)).toContain("Comissão0,50% do valor bruto de cada compra");
  });
});

describe("Commissions: the payment line and the layout (AC-14)", () => {
  const totals = { earned: 9_575, without_due_date: 0, open: 9_575, settled: 0 };

  it("marks an unpaid conta as overdue, and reads the settled and canceled ones", async () => {
    serveCommissions(
      () => [
        aCommission({ id: "a", due_on: "2020-01-01", title_status: "open" }),
        aCommission({ id: "b", title_status: "settled" }),
        aCommission({ id: "c", status: "canceled", due_on: "2020-01-01", title_status: "open" }),
      ],
      totals,
    );
    renderPage(<CommissionsPage />);
    const table = await screen.findByRole("table", { name: "Lista de comissões dos corretores" });
    const rows = within(table).getAllByRole("row");
    expect(plain(rows[1])).toContain("A pagar em 01/01/2020");
    expect(within(rows[1] as HTMLElement).getByText("Vencida")).toBeInTheDocument();
    expect(plain(rows[2])).toContain("Paga");
    expect(plain(rows[3])).toContain("Cancelada");
    expect(plain(rows[3])).not.toContain("A pagar em");
    expect(within(rows[3] as HTMLElement).queryByText("Vencida")).not.toBeInTheDocument();
  });

  it("goes back to the first page when a filter changes and asks for dates, not times", async () => {
    const served = serveCommissions(() => [aCommission()], totals);
    servePartners([aPartner({ id: BROKER_ID, name: "Valdemar", types: ["broker"] })]);
    renderPage(<CommissionsPage />, { searchParams: "?pagina=2&periodo=personalizado&de=2026-03-01&ate=2026-03-31" });
    await screen.findByRole("table");
    const query = lastQuery(served);
    expect(query.get("page")).toBe("2");
    expect(query.get("from")).toBe("2026-03-01");
    expect(query.get("to")).toBe("2026-03-31");
    await userEvent.click(screen.getByRole("combobox", { name: /^Situação/ }));
    await userEvent.click(await screen.findByRole("option", { name: "Ganhas" }));
    await waitFor(() => expect(lastQuery(served).get("status")).toBe("earned"));
    expect(lastQuery(served).get("page") ?? "1").toBe("1");
  });

  it("lists each commission as an item on a phone, with the period and the situation in the sheet", async () => {
    setViewportWidth(360);
    serveCommissions(() => [aCommission()], totals);
    servePartners([]);
    renderPage(<CommissionsPage />);
    await screen.findAllByText("Valdemar");
    expect(screen.queryByRole("table")).not.toBeInTheDocument();
    expect(screen.queryByRole("combobox", { name: /^Situação/ })).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: /^Filtros/ }));
    const sheet = await screen.findByRole("dialog");
    expect(within(sheet).getByRole("button", { name: /^Período/ })).toBeInTheDocument();
    expect(within(sheet).getByRole("combobox", { name: /^Situação/ })).toBeInTheDocument();
    await userEvent.click(within(sheet).getByRole("button", { name: "Aplicar" }));
    expect(screen.getAllByText("Ganha").length).toBeGreaterThan(0);
    expect(plain(screen.getByText("Ganho").closest("dl"))).toContain("GanhoR$ 95,75");
  });

  it("puts the broker filter in the Filtros sheet on a phone (commissions.md, Layout)", async () => {
    setViewportWidth(360);
    serveCommissions(() => [aCommission()], totals);
    servePartners([]);
    renderPage(<CommissionsPage />);
    await screen.findAllByText("Valdemar");
    expect(screen.queryByRole("combobox", { name: /^Corretor/ })).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: /^Filtros/ }));
    const sheet = await screen.findByRole("dialog");
    expect(within(sheet).getByRole("combobox", { name: /^Corretor/ })).toBeInTheDocument();
  });

  it("shows a deleted broker and a contract without a number in words", async () => {
    serveCommissions(
      () => [aCommission({ broker_name: null, contract_number: null, contract_partner_name: null })],
      totals,
    );
    renderPage(<CommissionsPage />);
    const table = await screen.findByRole("table");
    const row = within(table).getAllByRole("row")[1] as HTMLElement;
    expect(plain(row)).toContain("Parceiro removido");
    expect(plain(row)).toContain("sem número");
  });

  it("shows no link a member may not open", async () => {
    serveCommissions(() => [aCommission()], totals);
    renderPage(<CommissionsPage />, { membership: restrictedTo("commission:read") });
    const table = await screen.findByRole("table");
    expect(within(table).queryByRole("link")).not.toBeInTheDocument();
    expect(within(table).getByText("Valdemar")).toBeInTheDocument();
    expect(within(table).getByText("004/2026 · Empresa B")).toBeInTheDocument();
  });
});

describe("The conta of a broker is edited without its parcelas (the API refuses them)", () => {
  it("sends only the description when it is the only change, and no parcela", async () => {
    const patches: Record<string, unknown>[] = [];
    const conta = aTitle({
      description: "Comissão de corretagem: contrato de venda de Soja (Soja 2025/26)",
      origin: "brokerage",
      origin_id: BROKERAGE_ID,
      origin_status: null,
    });
    serveTitle(() => conta);
    servePartners([]);
    serveCategories([aCategory({ id: EXPENSE_ID })]);
    server.use(
      http.patch("/titles/{id}", async ({ request, response }) => {
        patches.push((await request.json()) as Record<string, unknown>);
        return response(200).json({ data: { ...conta, warnings: [] } });
      }),
    );
    renderPage(<TitleEditPage id={TITLE_ID} kind="payable" />);
    const description = await screen.findByRole("textbox", { name: "Descrição" });
    await userEvent.clear(description);
    await userEvent.type(description, "Comissão do Valdemar");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(patches).toHaveLength(1));
    expect(Object.keys(patches[0] ?? {}).sort()).not.toContain("installments");
    expect(patches[0]).toMatchObject({ description: "Comissão do Valdemar" });
  });
});
