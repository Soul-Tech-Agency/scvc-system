import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { seriousAxeViolations } from "@/test/axe";
import { errorBody } from "@/test/factories";
import { setViewportWidth } from "@/test/match-media";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import {
  BROKERAGE_ID,
  SALE_CONTRACT_ID,
  TITLE_ID,
  aBrokerage,
  aCategory,
  aCommission,
  aContract,
  aContractLink,
  aQualityItem,
  aSaleContract,
  aTitle,
  sacks,
} from "../test/factories";
import {
  STEP_NAMES,
  choose,
  continueTo,
  fillAbout,
  fillFixedPrice,
  setupContractForm,
} from "../test/contract-form";
import {
  renderPage,
  serveCategories,
  serveCommissions,
  serveContract,
  serveContractLinks,
  serveContracts,
  serveFixations,
  servePartners,
  servePurchases,
  serveSales,
  serveTitle,
} from "../test/helpers";
import { CommissionsPage } from "./commissions-page";
import { ContractCreatePage, ContractEditPage } from "./contract-form";
import { ContractPage } from "./contract-page";
import { ContractsPage } from "./contracts-page";
import { TitleEditPage } from "./title-form";
import { TitlePage } from "./title-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 90_000 });
configure({ asyncUtilTimeout: 8_000 });

const brokered = aSaleContract({
  number: "004/2026",
  pricing: "fixed",
  price_per_sack: 6_500,
  payment_modality: "on_delivery",
  payment_term_days: null,
  covered: sacks(500),
  uncovered: sacks(9_500),
  margin_per_sack: 500,
  margin_total: 250_000,
  average_linked_price: 6_000,
  brokerage: aBrokerage(),
  commission_per_sack: 10,
  margin_after_commission_per_sack: 490,
  margin_after_commission_total: 245_000,
  quality_items: [aQualityItem(), aQualityItem({ position: 2, name: "Insetos vivos", limit: { kind: "yes_no", value: null, unit: null, allowed: false, text: null } })],
});

function serveContractPage(contract = brokered) {
  serveContract(() => contract);
  serveFixations(() => []);
  serveContractLinks(() => [aContractLink()]);
  serveSales(() => []);
  servePurchases(() => []);
}

beforeEach(() => resetNavigation());

describe("Contract form: accessibility of each step", () => {
  it("has no serious or critical axe violation on any step of a sale contract, with the broker and the standard open", async () => {
    setupContractForm();
    renderPage(<ContractCreatePage />);
    await fillAbout("Venda");
    await waitFor(() => expect(screen.getByRole("textbox", { name: /Número do contrato/ })).toHaveValue("004/2026"));
    expect(await seriousAxeViolations()).toEqual([]);

    await continueTo(STEP_NAMES.price);
    await fillFixedPrice();
    expect(await seriousAxeViolations()).toEqual([]);

    await continueTo(STEP_NAMES.payment);
    await userEvent.click(screen.getByRole("radio", { name: "A prazo" }));
    await userEvent.type(screen.getByRole("textbox", { name: "Dias" }), "30");
    expect(await screen.findByText("Cada venda é cobrada 30 dias depois dela.")).toBeInTheDocument();
    expect(await seriousAxeViolations()).toEqual([]);

    await continueTo(STEP_NAMES.delivery);
    expect(await seriousAxeViolations()).toEqual([]);

    await continueTo(STEP_NAMES.saleExtras);
    await userEvent.click(await screen.findByRole("button", { name: "Corretor (opcional)" }));
    await userEvent.click(screen.getByRole("combobox", { name: /^Corretor/ }));
    await userEvent.click(await screen.findByRole("option", { name: /^Valdemar/ }));
    await userEvent.type(await screen.findByRole("textbox", { name: /Comissão por saca/ }), "10");
    await userEvent.type(screen.getByRole("textbox", { name: /Data de pagamento ao corretor/ }), "30062026");
    expect(
      await screen.findAllByText("O corretor Valdemar ganha R$ 0,10 por saca de cada venda. A companhia paga em 30/06/2026."),
    ).not.toHaveLength(0);
    await userEvent.click(screen.getByRole("button", { name: "Adicionar item" }));
    await screen.findByRole("textbox", { name: "Nome do item 1" });
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("has no serious or critical axe violation on a purchase contract's broker step, on a phone", async () => {
    setViewportWidth(360);
    setupContractForm();
    renderPage(<ContractCreatePage />);
    await fillAbout("Compra");
    await continueTo(STEP_NAMES.price);
    await fillFixedPrice();
    await continueTo(STEP_NAMES.payment);
    await userEvent.click(screen.getByRole("radio", { name: "Sobre rodas" }));
    await continueTo(STEP_NAMES.delivery);
    await continueTo(STEP_NAMES.purchaseExtras);
    expect(screen.queryByText("Padrão de classificação")).not.toBeInTheDocument();
    await userEvent.click(await screen.findByRole("button", { name: "Corretor (opcional)" }));
    await choose(/^Corretor/, "Valdemar");
    await userEvent.click(screen.getByRole("radio", { name: /Valor fixo/ }));
    expect(await screen.findByRole("textbox", { name: /Valor da comissão/ })).toBeInTheDocument();
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("has no serious or critical axe violation on the edit page, with the removal confirmation open", async () => {
    setupContractForm();
    serveContract(() => brokered);
    server.use(http.patch("/contracts/{id}", ({ response }) => response(200).json({ data: brokered })));
    renderPage(<ContractEditPage id={SALE_CONTRACT_ID} />);
    await screen.findByRole("textbox", { name: /Comissão por saca/ });
    await screen.findByRole("textbox", { name: "Nome do item 1" });
    expect(await seriousAxeViolations()).toEqual([]);

    await userEvent.click(screen.getByRole("button", { name: "Limpar corretor" }));
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Tirar o corretor Valdemar?" });
    expect(dialog.contains(document.activeElement)).toBe(true);
    expect(await seriousAxeViolations(document.body, { modalOpen: true })).toEqual([]);
  });

  it("has no serious or critical axe violation on a closed contract opened read only", async () => {
    setupContractForm();
    serveContract(() => ({ ...brokered, status: "closed", closed_at: "2026-04-02T13:00:00Z" }));
    renderPage(<ContractEditPage id={SALE_CONTRACT_ID} />);
    await screen.findByText("Este contrato foi encerrado em 02/04/2026. Ele não pode mais ser alterado.");
    expect(await seriousAxeViolations()).toEqual([]);
  });
});

describe("Contract page: accessibility and focus of its dialogs", () => {
  it("has no serious or critical axe violation on the page, on a phone, and with a member who cannot read commissions", async () => {
    serveContractPage();
    const desktop = renderPage(<ContractPage id={SALE_CONTRACT_ID} />);
    await screen.findByRole("heading", { level: 2, name: "Corretor e comissão" });
    expect(await seriousAxeViolations()).toEqual([]);
    desktop.unmount();

    setViewportWidth(360);
    const phone = renderPage(<ContractPage id={SALE_CONTRACT_ID} />);
    await screen.findByRole("heading", { level: 2, name: "Corretor e comissão" });
    expect(await seriousAxeViolations()).toEqual([]);
    phone.unmount();

    setViewportWidth(1280);
    serveContractPage({
      ...brokered,
      brokerage: aBrokerage({
        commissions_total: null,
        title_id: null,
        title_status: null,
        title_amount: null,
        title_has_settlements: null,
      }),
    });
    renderPage(<ContractPage id={SALE_CONTRACT_ID} />, {
      membership: restrictedTo("contract:read", "contract:update", "contract_link:read"),
    });
    await screen.findByText("Você não tem permissão para ver as comissões do corretor.");
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("moves the focus into the number dialog, keeps it there, and gives it back to the button on Esc", async () => {
    serveContractPage();
    renderPage(<ContractPage id={SALE_CONTRACT_ID} />);
    const trigger = await screen.findByRole("button", { name: "Mudar o número" });
    await userEvent.click(trigger);
    const dialog = await screen.findByRole("dialog", { name: "Mudar o número do contrato" });
    const field = within(dialog).getByRole("textbox", { name: "Número do contrato" });
    await waitFor(() => expect(field).toHaveFocus());
    expect((field as HTMLInputElement).selectionStart).toBe(0);
    expect((field as HTMLInputElement).selectionEnd).toBe("004/2026".length);
    expect(await seriousAxeViolations(document.body, { modalOpen: true })).toEqual([]);

    for (let stop = 0; stop < 8; stop += 1) {
      await userEvent.tab();
      expect(dialog.contains(document.activeElement)).toBe(true);
    }
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    await waitFor(() => expect(trigger).toHaveFocus());
  });

  it("announces the number's refusal under the field with the focus on it, and tells the field it is invalid", async () => {
    serveContractPage();
    server.use(
      http.patch("/contracts/{id}", ({ response }) =>
        response(409).json(errorBody("contract_number_in_use", "Já existe um contrato de venda com o número 005/2026.")),
      ),
    );
    renderPage(<ContractPage id={SALE_CONTRACT_ID} />);
    await userEvent.click(await screen.findByRole("button", { name: "Mudar o número" }));
    const dialog = await screen.findByRole("dialog", { name: "Mudar o número do contrato" });
    const field = within(dialog).getByRole("textbox", { name: "Número do contrato" });
    await userEvent.clear(field);
    await userEvent.type(field, "005/2026");
    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar número" }));
    const message = await within(dialog).findByText("Já existe um contrato de venda com o número 005/2026.");
    await waitFor(() => expect(field).toHaveFocus());
    expect(field).toHaveAttribute("aria-invalid", "true");
    expect(field).toHaveAccessibleDescription(expect.stringContaining("Já existe um contrato de venda com o número 005/2026."));
    expect(message.closest("[role='alert']")).not.toBeNull();
    expect(await seriousAxeViolations(document.body, { modalOpen: true })).toEqual([]);
  });

  it("has no serious or critical axe violation in the date dialog, and gives the focus back to the button", async () => {
    serveContractPage({ ...brokered, brokerage: aBrokerage({ due_on: null, title_id: null, title_amount: null, title_status: null }) });
    renderPage(<ContractPage id={SALE_CONTRACT_ID} />);
    const trigger = await screen.findByRole("button", { name: "Definir a data de pagamento ao corretor Valdemar" });
    await userEvent.click(trigger);
    const dialog = await screen.findByRole("dialog", { name: "Data de pagamento ao corretor" });
    const date = within(dialog).getByRole("textbox", { name: "Data de pagamento" });
    await waitFor(() => expect(date).toHaveFocus());
    await userEvent.type(date, "30062026");
    expect(await within(dialog).findAllByText(/As comissões ganhas somam R\$ 95,75\./)).not.toHaveLength(0);
    expect(await seriousAxeViolations(document.body, { modalOpen: true })).toEqual([]);
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    await waitFor(() => expect(trigger).toHaveFocus());
  });

  it("has no serious or critical axe violation when the date dialog says the conta already has a payment", async () => {
    serveContractPage({ ...brokered, brokerage: aBrokerage({ title_has_settlements: false }) });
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
    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar data" }));
    expect(await within(dialog).findByText("A comissão já tem pagamento. Para mudar a data, edite o contrato.")).toBeInTheDocument();
    expect(within(dialog).getByRole("link", { name: "Editar o contrato" })).toHaveAttribute(
      "href",
      `/comercial/contratos/${SALE_CONTRACT_ID}/editar`,
    );
    expect(await seriousAxeViolations(document.body, { modalOpen: true })).toEqual([]);
  });

  it("has no serious or critical axe violation in the removal dialog of a contract with a broker whose conta was paid", async () => {
    serveContractPage();
    server.use(
      http.delete("/contracts/{id}", ({ response }) =>
        response(422).json(errorBody("title_has_settlements", "A conta já tem baixas. Estorne as baixas antes.")),
      ),
    );
    renderPage(<ContractPage id={SALE_CONTRACT_ID} />);
    await userEvent.click(await screen.findByRole("button", { name: "Mais ações" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Remover" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Remover o contrato de venda 004/2026 com Empresa B?" });
    expect(dialog).toHaveTextContent("O corretor, as comissões e a conta a pagar dele também saem e não voltam.");
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Motivo" }), "Digitado duas vezes.");
    await userEvent.click(within(dialog).getByRole("button", { name: "Remover" }));
    expect(
      await within(dialog).findByText("A conta a pagar do corretor já tem pagamento. Estorne a baixa dela antes de remover o contrato."),
    ).toBeInTheDocument();
    expect(within(dialog).getByRole("link", { name: "Ver a conta a pagar" })).toHaveAttribute(
      "href",
      expect.stringContaining("/financeiro/contas-a-pagar/"),
    );
    expect(await seriousAxeViolations(document.body, { modalOpen: true })).toEqual([]);
  });
});

describe("Contracts list and commissions: accessibility", () => {
  it("has no serious or critical axe violation on the list with the number search, a broker, and a missing number", async () => {
    serveContracts(() => [brokered, aContract({ number: null })]);
    servePartners([]);
    renderPage(<ContractsPage />);
    await screen.findByRole("table", { name: "Lista de contratos de compra e venda" });
    expect(screen.getByRole("textbox", { name: "Buscar contratos pelo número" })).toHaveAccessibleDescription(
      "Digite o número inteiro, como 004/2026, e tecle Enter.",
    );
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("has no serious or critical axe violation on the list on a phone", async () => {
    setViewportWidth(360);
    serveContracts(() => [brokered, aContract({ number: null })]);
    renderPage(<ContractsPage />);
    await screen.findByText("004/2026");
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("has no serious or critical axe violation on the commissions list, with every situation, on desktop and on a phone", async () => {
    const rows = [
      aCommission(),
      aCommission({ id: "c2", status: "pending", value: null, rate: { kind: "percentage", value: "0.50" }, contract_number: null, due_on: null, title_id: null, title_status: null }),
      aCommission({ id: "c3", status: "reverted" }),
      aCommission({ id: "c4", status: "canceled" }),
      aCommission({ id: "c5", origin: "fixed", origin_id: null, rate: { kind: "fixed", value: 50_000 }, title_status: "settled" }),
    ];
    const totals = { earned: 95_75, without_due_date: 0, open: 95_75, settled: 0 };
    serveCommissions(() => rows, totals);
    servePartners([]);
    const desktop = renderPage(<CommissionsPage />);
    await screen.findByRole("table", { name: "Lista de comissões dos corretores" });
    expect(await seriousAxeViolations()).toEqual([]);
    desktop.unmount();

    setViewportWidth(360);
    serveCommissions(() => rows, totals);
    renderPage(<CommissionsPage />);
    await screen.findAllByText("Valdemar");
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("has no serious or critical axe violation in the date dialog opened from a commission's row, and returns the focus to the page heading", async () => {
    serveCommissions(() => [aCommission({ due_on: null, title_id: null, title_status: null })]);
    serveContract(() => ({ ...brokered, brokerage: aBrokerage({ due_on: null, title_id: null, title_amount: null, title_status: null }) }));
    renderPage(<CommissionsPage />);
    await userEvent.click(await screen.findByRole("button", { name: "Ações da comissão de Valdemar em 12/03/2026" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Definir a data de pagamento" }));
    const dialog = await screen.findByRole("dialog", { name: "Data de pagamento ao corretor" });
    await waitFor(() => expect(within(dialog).getByRole("textbox", { name: "Data de pagamento" })).toHaveFocus());
    expect(await seriousAxeViolations(document.body, { modalOpen: true })).toEqual([]);
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    await waitFor(() => expect(screen.getByRole("heading", { level: 1, name: "Comissões" })).toHaveFocus());
  });
});

describe("The conta of a broker: accessibility", () => {
  const brokerTitle = aTitle({
    description: "Comissão de corretagem: contrato de venda de Soja (Soja 2025/26)",
    origin: "brokerage",
    origin_id: BROKERAGE_ID,
    origin_status: null,
  });

  it("has no serious or critical axe violation on the conta's page and edit form", async () => {
    serveTitle(() => brokerTitle);
    serveCommissions(() => [aCommission()]);
    const page = renderPage(<TitlePage id={TITLE_ID} kind="payable" />);
    await screen.findByRole("link", { name: "Ver o contrato" });
    expect(await seriousAxeViolations()).toEqual([]);
    page.unmount();

    servePartners([]);
    serveCategories([aCategory({ id: "01960000-0000-7000-8000-0000000000e1" })]);
    renderPage(<TitleEditPage id={TITLE_ID} kind="payable" />);
    await screen.findByText("A data desta conta vem do contrato. Mude a data de pagamento do corretor no contrato.");
    expect(await seriousAxeViolations()).toEqual([]);
  });
});
