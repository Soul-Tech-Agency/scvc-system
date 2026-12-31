import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { seriousAxeViolations } from "@/test/axe";
import { errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import type { Contract } from "../api/contracts";
import { CONTRACT_ID, SALE_CONTRACT_ID, TITLE_ID, aContract, aFixation, aSaleContract, sacks } from "../test/factories";
import {
  renderPage,
  serveContract,
  serveContractLinks,
  serveContracts,
  serveFixations,
  servePurchases,
  serveSales,
} from "../test/helpers";
import { ContractPage } from "./contract-page";
import { ContractsPage } from "./contracts-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 40_000 });
configure({ asyncUtilTimeout: 5_000 });

type Member = ReturnType<typeof restrictedTo>;

const REASON = "Digitado duas vezes.";
const STEPS = "Ainda não dá para remover";
const REMOVER = restrictedTo("contract:read", "contract:delete");
const tied = aSaleContract({
  number: "004/2026",
  status: "closed",
  closed_at: "2026-04-02T13:00:00Z",
  delivered: sacks(200),
  fixed: sacks(200),
  shortfall: {
    owed_by: "partner",
    quantity: sacks(300),
    contract_price: 11_000,
    board_price: 12_500,
    suggested_amount: 450_000,
    amount: 450_000,
    title_id: TITLE_ID,
  },
});

const plain = (element: Element) => (element.textContent ?? "").replace(/\s+/g, " ").trim();

beforeEach(() => resetNavigation());

function refuseRemoval(status: 409 | 422, code: string, message: string, field?: string) {
  server.use(
    http.delete("/contracts/{id}", ({ response }) => response(status).json(errorBody(code, message, field))),
  );
}

async function openRemoval(trigger: HTMLElement) {
  await userEvent.click(trigger);
  await userEvent.click(await screen.findByRole("menuitem", { name: "Remover" }));
}

async function fromTheList(contract: Contract, membership?: Member) {
  serveContracts(() => [contract]);
  renderPage(<ContractsPage />, { searchParams: "?situacao=todos", membership });
  const trigger = await screen.findByRole("button", { name: /^Ações do contrato/ });
  await openRemoval(trigger);
  return trigger;
}

async function fromThePage(contract: Contract, membership?: Member) {
  serveContract(() => contract);
  serveContractLinks(() => []);
  serveFixations(() => [aFixation()]);
  serveSales(() => []);
  servePurchases(() => []);
  renderPage(<ContractPage id={contract.id} />, { membership });
  const trigger = await screen.findByRole("button", { name: "Mais ações" });
  await openRemoval(trigger);
  return trigger;
}

async function confirmWith(reason: string) {
  const dialog = await screen.findByRole("alertdialog", { name: /^Remover o contrato/ });
  await userEvent.type(within(dialog).getByRole("textbox", { name: "Motivo" }), reason);
  await userEvent.click(within(dialog).getByRole("button", { name: "Remover" }));
  return dialog;
}

describe("Removing a contract: the reason", () => {
  it("says what stays, what leaves and the way back, and sends nothing without a reason", async () => {
    const removal = vi.fn();
    server.use(
      http.delete("/contracts/{id}", ({ response }) => {
        removal();
        return response(200).json({ data: aContract() });
      }),
    );
    await fromTheList(aContract({ number: "901/2026" }));
    const dialog = await screen.findByRole("alertdialog", {
      name: "Remover o contrato de compra 901/2026 com Produtor A?",
    });
    expect(dialog).toHaveAccessibleDescription(
      "Ele sai da lista de contratos e dos totais. Os dados e as vias assinadas ficam guardados. Dá para trazer de volta em “Situação: Removidos”. As ligações com outros contratos e a troca saem e não voltam. Quem removeu e o motivo aparecem nos avisos.",
    );

    await userEvent.click(within(dialog).getByRole("button", { name: "Remover" }));

    const reason = within(dialog).getByRole("textbox", { name: "Motivo" });
    await waitFor(() => expect(reason).toHaveFocus());
    expect(reason).toHaveAccessibleDescription("Informe o motivo, com pelo menos 10 caracteres.");
    expect(removal).not.toHaveBeenCalled();
    expect(await seriousAxeViolations(document.body, { modalOpen: true })).toEqual([]);
  });

  it("shows under the reason what the server says about it, and keeps what was typed", async () => {
    refuseRemoval(422, "invalid", "Informe o motivo, com pelo menos 10 caracteres.", "reason");
    await fromTheList(aContract());
    const dialog = await confirmWith("curto");
    const reason = within(dialog).getByRole("textbox", { name: "Motivo" });
    await waitFor(() =>
      expect(reason).toHaveAccessibleDescription("Informe o motivo, com pelo menos 10 caracteres."),
    );
    expect(reason).toHaveValue("curto");
  });

  it.each<[string, Member | undefined, string]>([
    ["an owner", undefined, "Reabra o mês em “Fechamento” e tente de novo."],
    ["who can only remove", REMOVER, "Peça ao dono para reabrir o mês e tente de novo."],
  ])("tells %s what to do about a closed month", async (_, membership, hint) => {
    refuseRemoval(422, "period_closed", "O mês 10/2026 está fechado.");
    await fromTheList(aContract(), membership);
    const dialog = await confirmWith(REASON);
    await waitFor(() => expect(dialog).toHaveTextContent(hint));
    expect(dialog).toHaveTextContent("O mês 10/2026 está fechado.");
    expect(within(dialog).getByRole("textbox", { name: "Motivo" })).toHaveValue(REASON);
  });

  it("only closes when the commission is the broker's history", async () => {
    refuseRemoval(422, "contract_has_commission_history", "Este contrato tem comissão de uma venda antiga.");
    await fromTheList(aContract());
    const dialog = await confirmWith(REASON);
    await waitFor(() =>
      expect(dialog).toHaveTextContent("Este contrato não pode ser removido: a comissão é histórico do corretor."),
    );
    expect(within(dialog).getAllByRole("button").map((button) => button.textContent)).toEqual(["Fechar"]);
    expect(within(dialog).queryByRole("textbox")).not.toBeInTheDocument();
  });

  it("keeps the window and the reason when the contract changed meanwhile", async () => {
    refuseRemoval(409, "conflict", "O contrato mudou. Confira e tente de novo.");
    await fromTheList(aContract());
    const dialog = await confirmWith(REASON);
    expect(await within(dialog).findByRole("alert")).toHaveTextContent("O contrato mudou. Confira e tente de novo.");
    expect(within(dialog).getByRole("textbox", { name: "Motivo" })).toHaveValue(REASON);
  });
});

describe("Removing a contract: what to undo first", () => {
  it("lists the steps in the order the server accepts, and gives the focus back", async () => {
    const trigger = await fromThePage(tied);
    const steps = await screen.findByRole("alertdialog", { name: STEPS });
    expect(within(steps).getAllByRole("listitem").map(plain)).toEqual([
      "Estorne as baixas (pagamentos e recebimentos) das contas deste contrato e das cargas dele.",
      "Reabra o contrato, em “Mais ações”. A cobrança da diferença fica como Estornada.",
      "Tire as cargas do contrato: em cada venda, use “Dividir entre contratos” ou cancele a venda. Ver as vendas deste contrato",
      "Remova as fixações. Ir para Fixações",
    ]);
    expect(within(steps).getByRole("link", { name: "Ver as vendas deste contrato" })).toHaveAttribute(
      "href",
      `/comercial/vendas?contrato=${SALE_CONTRACT_ID}&periodo=todos`,
    );
    expect(within(steps).queryByRole("link", { name: "Abrir o contrato" })).not.toBeInTheDocument();
    expect(within(steps).queryByText(/^Uma carga dividida/)).not.toBeInTheDocument();
    expect(await seriousAxeViolations(document.body, { modalOpen: true })).toEqual([]);

    await userEvent.click(within(steps).getByRole("button", { name: "Fechar" }));
    await waitFor(() => expect(trigger).toHaveFocus());
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
  });

  it("takes the person to the fixations", async () => {
    await fromThePage(tied);
    const steps = await screen.findByRole("alertdialog", { name: STEPS });
    await userEvent.click(within(steps).getByRole("button", { name: "Ir para Fixações" }));
    await waitFor(() => expect(screen.getByRole("heading", { level: 2, name: "Fixações" })).toHaveFocus());
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
  });

  it("sends who can't undo a step to who can, and offers no page that person can't open", async () => {
    await fromThePage(tied, REMOVER);
    const steps = await screen.findByRole("alertdialog", { name: STEPS });
    expect(within(steps).getAllByRole("listitem").map(plain)).toEqual([
      "Peça a quem pode estornar as baixas (pagamentos e recebimentos) das contas deste contrato e das cargas dele.",
      "Peça ao dono para reabrir o contrato. A cobrança da diferença fica como Estornada.",
      "Peça a quem pode dividir ou cancelar as vendas para tirar as cargas do contrato.",
      "Peça a quem pode remover as fixações.",
    ]);
    expect(within(steps).queryByRole("link")).not.toBeInTheDocument();
    expect(within(steps).getAllByRole("button").map((button) => button.textContent)).toEqual(["Fechar"]);
  });

  it("leads from the list to the contract, once, whatever has to be undone there", async () => {
    await fromTheList(tied);
    const steps = await screen.findByRole("alertdialog", { name: STEPS });
    expect(within(steps).getByRole("link", { name: "Abrir o contrato" })).toHaveAttribute(
      "href",
      `/comercial/contratos/${SALE_CONTRACT_ID}`,
    );
    expect(within(steps).queryByRole("button", { name: /^Ir para/ })).not.toBeInTheDocument();
  });

  it("names the purchases of a purchase contract", async () => {
    await fromTheList(aContract({ delivered: sacks(100), fixed: sacks(100) }));
    const steps = await screen.findByRole("alertdialog", { name: STEPS });
    expect(within(steps).getAllByRole("listitem").map(plain)[1]).toBe(
      "Estorne as compras do contrato. Ver as compras deste contrato",
    );
    expect(within(steps).getByRole("link", { name: "Ver as compras deste contrato" })).toHaveAttribute(
      "href",
      `/comercial/compras?contrato=${CONTRACT_ID}&periodo=todos`,
    );
    expect(within(steps).queryByRole("link", { name: "Abrir o contrato" })).not.toBeInTheDocument();
  });

  it("asks somebody else to reverse the purchases for who can't", async () => {
    await fromTheList(aContract({ delivered: sacks(100), fixed: sacks(100) }), REMOVER);
    const steps = await screen.findByRole("alertdialog", { name: STEPS });
    expect(within(steps).getAllByRole("listitem").map(plain)[1]).toBe("Peça a quem pode estornar as compras do contrato.");
  });

  it("goes from a refusal to the steps, gives the focus back, and starts over the next time", async () => {
    const message = "O contrato tem uma cobrança da diferença e não pode ser removido.";
    refuseRemoval(422, "contract_in_use", message);
    const trigger = await fromTheList(aContract());
    await confirmWith(REASON);
    const steps = await screen.findByRole("alertdialog", { name: STEPS });
    expect(steps).toHaveTextContent(message);
    await userEvent.click(within(steps).getByRole("button", { name: "Fechar" }));
    await waitFor(() => expect(trigger).toHaveFocus());

    await openRemoval(trigger);
    const again = await screen.findByRole("alertdialog", { name: /^Remover o contrato/ });
    expect(within(again).getByRole("textbox", { name: "Motivo" })).toHaveValue("");
    expect(screen.queryByRole("alertdialog", { name: STEPS })).not.toBeInTheDocument();
  });
});
