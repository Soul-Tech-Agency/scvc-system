import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import type { Title } from "../api/titles";
import { aLoadBill } from "../test/contract-advances";
import { CONTRACT_ID, TITLE_ID, aSettlement, anAccount, anInstallment } from "../test/factories";
import { renderPage, serveAccounts, serveTitle } from "../test/helpers";
import { SettlementDialog } from "./settlement-dialog";
import { TitlePage } from "./title-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const offered = vi.hoisted(() => ({ value: true }));
vi.mock("../lib/contract-advances", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../lib/contract-advances")>()),
  get CONTRACT_ADVANCES_OFFERED() {
    return offered.value;
  },
}));

vi.setConfig({ testTimeout: 60_000 });
configure({ asyncUtilTimeout: 8_000 });

const NOTICE = "Este contrato tem R$ 20.000,00 de adiantamento para abater.";
const DEDUCT = "Abater adiantamento";
const UNDO = /^Desfazer abatimento de 12\/02\/2027, R\$\s10\.000,00$/;

const deduction = aSettlement({
  account_id: null,
  account_name: null,
  kind: "offset",
  offset_id: "o1",
  offset_purpose: "contract_advance",
  amount: 1_000_000,
  net: 1_000_000,
  settled_on: "2027-02-12",
});

const partly = aLoadBill({
  settled_amount: 1_500_000,
  advance_amount: 1_000_000,
  open_amount: 3_300_000,
  status: "partial",
  has_settlements: true,
  installments: [
    anInstallment({ amount: 4_800_000, settled: 1_500_000, settled_money: 1_500_000, open: 3_300_000, status: "partial" }),
  ],
  settlements: [deduction, aSettlement({ id: "s2", amount: 500_000, net: 500_000, settled_on: "2027-02-20" })],
});

function show(bill: ReturnType<typeof aLoadBill>, options?: Parameters<typeof renderPage>[1]) {
  const record = serveTitle(() => bill);
  serveAccounts([anAccount()]);
  renderPage(<TitlePage id={TITLE_ID} kind="payable" />, options);
  return record;
}

const heading = () => screen.findByRole("heading", { level: 1, name: "Compra de Soja em 10/02/2027" });
const valueOf = (label: string) => screen.getAllByText(label, { selector: "dt" })[0].nextElementSibling;

beforeEach(() => {
  resetNavigation();
  window.sessionStorage.clear();
  offered.value = true;
});

describe("the advance on the bill's page", () => {
  it("tells what was deducted apart from what was paid, and offers the rest", async () => {
    show(partly);
    await heading();
    expect(valueOf("Pago")).toHaveTextContent("R$ 5.000,00");
    expect(valueOf("Abatido do adiantamento")).toHaveTextContent("R$ 10.000,00");
    expect(valueOf("Em aberto")).toHaveTextContent("R$ 33.000,00");
    expect(screen.getByRole("link", { name: "Ver o contrato" })).toHaveAttribute(
      "href",
      `/comercial/contratos/${CONTRACT_ID}`,
    );
    expect(screen.getByText(NOTICE)).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: DEDUCT }));
    expect(await screen.findByRole("dialog", { name: DEDUCT })).toBeInTheDocument();
  });

  it("offers no deduction on a bill nobody owes any more", async () => {
    show({ ...partly, open_amount: 0, no_longer_owed_amount: 3_300_000 });
    await heading();
    expect(valueOf("Abatido do adiantamento")).toHaveTextContent("R$ 10.000,00");
    expect(screen.queryByText(NOTICE)).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: DEDUCT })).not.toBeInTheDocument();
  });

  it("undoes a deduction, and puts the focus on Baixas", async () => {
    show(partly);
    server.use(http.post("/offsets/{id}/reverse", ({ response }) => response(200).json({ data: aLoadBill() })));
    await heading();
    expect(screen.queryByRole("button", { name: "Estornar a baixa de 12/02/2027" })).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: UNDO }));
    const dialog = await screen.findByRole("alertdialog", { name: /^Desfazer o abatimento de R\$\s10\.000,00\?$/ });
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Motivo" }), "Abatido na conta errada.");
    await userEvent.click(within(dialog).getByRole("button", { name: "Desfazer abatimento" }));
    await waitFor(() => expect(screen.getByRole("heading", { level: 2, name: "Baixas" })).toHaveFocus());
  });

  it("waits for the load when one of the bill's loads was undone", async () => {
    show({
      ...partly,
      payment_loads: [
        { sale_id: "01960000-0000-7000-8000-0000000c0010", sold_on: "2027-02-05", quantity: 6_000_000, value: 150_000, undone: false },
        { sale_id: "01960000-0000-7000-8000-0000000c0011", sold_on: "2027-02-06", quantity: 6_000_000, value: 150_000, undone: true },
      ],
    });
    await heading();
    await userEvent.click(screen.getByRole("button", { name: UNDO }));
    const dialog = await screen.findByRole("alertdialog");
    const confirm = within(dialog).getByRole("button", { name: "Desfazer abatimento" });
    expect(confirm).toBeDisabled();
    await userEvent.click(await within(dialog).findByRole("radio", { name: /^Carga de 05\/02\/2027/ }));
    expect(confirm).toBeEnabled();
  });

  it("undoes a deduction over two installments whole, and says what another one keeps", async () => {
    show(
      aLoadBill({
        ...partly,
        advance_amount: 1_700_000,
        settlements: [
          { ...deduction, amount: 600_000, net: 600_000 },
          { ...deduction, id: "s3", installment_number: 2, amount: 400_000, net: 400_000 },
          { ...deduction, id: "s4", offset_id: "o2", installment_number: 2, amount: 700_000, net: 700_000 },
        ],
      }),
    );
    await heading();
    expect(screen.getAllByRole("button", { name: UNDO })).toHaveLength(2);
    await userEvent.click(screen.getByRole("button", { name: /^Desfazer abatimento de 12\/02\/2027, R\$\s7\.000,00$/ }));
    const other = await screen.findByRole("alertdialog", { name: /^Desfazer o abatimento de R\$\s7\.000,00\?$/ });
    expect(other).not.toHaveTextContent("parcelas desta conta");
    expect(other).toHaveTextContent("Esta conta tem mais R$ 10.000,00 abatidos de adiantamento, que continuam.");
    await userEvent.click(within(other).getByRole("button", { name: "Cancelar" }));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());

    await userEvent.click(screen.getAllByRole("button", { name: UNDO })[1]);
    const dialog = await screen.findByRole("alertdialog", { name: /^Desfazer o abatimento de R\$\s10\.000,00\?$/ });
    expect(dialog).toHaveTextContent("Ele está em 2 parcelas desta conta e é desfeito inteiro.");
    expect(dialog).toHaveTextContent("Esta conta tem mais R$ 7.000,00 abatidos de adiantamento, que continuam.");
  });

  it("offers nothing without the permissions", async () => {
    show(partly, { membership: restrictedTo("title:read", "settlement:create", "settlement:delete") });
    await heading();
    expect(valueOf("Abatido do adiantamento")).toHaveTextContent("R$ 10.000,00");
    for (const name of [DEDUCT, UNDO]) expect(screen.queryByRole("button", { name })).not.toBeInTheDocument();
    expect(screen.queryByText(NOTICE)).not.toBeInTheDocument();
  });

  it("offers nothing while the switch is off, and still undoes", async () => {
    offered.value = false;
    show(partly);
    await heading();
    expect(screen.queryByText(NOTICE)).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: DEDUCT })).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: UNDO })).toBeInTheDocument();
  });

  it("offers nothing when the bill has nothing to deduct", async () => {
    show(aLoadBill({ contract_advance: null }));
    await heading();
    expect(screen.queryByRole("button", { name: DEDUCT })).not.toBeInTheDocument();
    expect(screen.queryByText("Abatido do adiantamento")).not.toBeInTheDocument();
  });
});

describe("the advance in Dar baixa", () => {
  function Opener({ title }: { title: Title }) {
    const [visible, setVisible] = useState(true);
    return <SettlementDialog open={visible} onOpenChange={setVisible} title={title} />;
  }

  async function settle(title: Title = aLoadBill()) {
    serveAccounts([anAccount()]);
    const record = serveTitle(() => aLoadBill());
    renderPage(<Opener title={title} />);
    const dialog = await screen.findByRole("dialog", { name: /^Dar baixa em/ });
    await waitFor(() => expect(within(dialog).getByRole("textbox", { name: "Valor pago" })).toHaveFocus());
    return { dialog, record };
  }

  it("warns without taking the focus or blocking, and opens the deduction instead", async () => {
    const { dialog } = await settle();
    expect(await within(dialog).findByText(NOTICE)).toBeInTheDocument();
    expect(within(dialog).getByRole("textbox", { name: "Valor pago" })).toHaveFocus();
    expect(within(dialog).getByRole("button", { name: "Dar baixa" })).toBeEnabled();

    await userEvent.click(within(dialog).getByRole("button", { name: DEDUCT }));
    const deduct = await screen.findByRole("dialog", { name: DEDUCT });
    expect(screen.queryByRole("dialog", { name: /^Dar baixa em/ })).not.toBeInTheDocument();
    await waitFor(() => expect(within(deduct).getByRole("textbox", { name: "Valor a abater" })).toHaveFocus());
  });

  it("asks before leaving what was typed, and keeps it when the person goes on", async () => {
    const { dialog } = await settle();
    const paid = within(dialog).getByRole("textbox", { name: "Valor pago" });
    await userEvent.clear(paid);
    await userEvent.type(paid, "123456");
    const button = await within(dialog).findByRole("button", { name: DEDUCT });
    await userEvent.click(button);
    const question = await screen.findByRole("alertdialog", { name: "Descartar as alterações?" });
    await userEvent.click(within(question).getByRole("button", { name: "Continuar editando" }));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    expect(within(dialog).getByRole("textbox", { name: "Valor pago" })).toHaveValue("1.234,56");

    await userEvent.click(within(dialog).getByRole("button", { name: DEDUCT }));
    await userEvent.click(
      within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Descartar" }),
    );
    const deduct = await screen.findByRole("dialog", { name: DEDUCT });
    await waitFor(() => expect(within(deduct).getByRole("textbox", { name: "Valor a abater" })).toHaveFocus());
  });

  it("reads nothing more while the switch is off", async () => {
    offered.value = false;
    const { dialog, record } = await settle();
    await waitFor(() =>
      expect(within(dialog).getByRole("combobox", { name: "Pagar com" })).toHaveTextContent("Sicredi Principal"),
    );
    expect(record.queries).toHaveLength(0);
    expect(screen.queryByText(NOTICE)).not.toBeInTheDocument();
  });

  it("warns on a fixation's bill too", async () => {
    const { dialog } = await settle(aLoadBill({ origin: "fixation" }));
    expect(await within(dialog).findByText(NOTICE)).toBeInTheDocument();
  });

  it("reads nothing more for a bill that is not of a load", async () => {
    const { record } = await settle(aLoadBill({ origin: "manual" }));
    expect(record.queries).toHaveLength(0);
  });
});
