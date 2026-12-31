import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { seriousAxeViolations } from "@/test/axe";
import { setViewportWidth } from "@/test/match-media";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import type { AdvanceOpenTitle, ContractAdvance } from "../api/contract-advances";
import type { Contract } from "../api/contracts";
import type { Fixation } from "../api/fixations";
import type { Purchase } from "../api/purchases";
import type { Sale } from "../api/sales";
import { aBillAdvance, aLoadBill, advancesOf, anAdvance, anAdvanceMove } from "../test/contract-advances";
import {
  SPLIT_CONTRACT_A,
  TITLE_ID,
  aContract,
  aFixation,
  aPurchase,
  aSale,
  aSaleAllocation,
  aSaleContract,
  anAccount,
} from "../test/factories";
import {
  renderPage,
  serveAccounts,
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

const offered = vi.hoisted(() => ({ value: true }));
vi.mock("../lib/contract-advances", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../lib/contract-advances")>()),
  get CONTRACT_ADVANCES_OFFERED() {
    return offered.value;
  },
}));

vi.setConfig({ testTimeout: 60_000 });
configure({ asyncUtilTimeout: 8_000 });

const DEDUCT = "Abater adiantamento";
const FROM_THE_LOAD = "Abater adiantamento da carga de 12/03/2026";
const UNDO = /^Desfazer o abatimento de 08\/03\/2026 de R\$\s5\.000,00$/;
const OTHER_TITLE = "01960000-0000-7000-8000-0000000000e9";

const FIRST: AdvanceOpenTitle = { title_id: TITLE_ID, load_on: "2026-03-12", due_on: "2026-04-10", open_amount: 4_800_000 };
const SECOND: AdvanceOpenTitle = { title_id: OTHER_TITLE, load_on: "2026-03-14", due_on: "2026-04-15", open_amount: 300_000 };

const load = aPurchase({
  title_id: TITLE_ID,
  title_description: "Compra de Soja em 12/03/2026",
  title_amount: 4_800_000,
  title_status: "partial",
  title_settled_amount: 1_500_000,
  title_open_amount: 3_300_000,
  title_advance_amount: 1_000_000,
  title_advance_available: 1_500_000,
});

function plain(element: Element | null | undefined): string {
  return (element?.textContent ?? "").replace(/\s+/g, " ");
}

function withAdvances(open: AdvanceOpenTitle[], ...items: ContractAdvance[]): Pick<Contract, "advances"> {
  return { advances: { ...advancesOf(...items), open_titles: open } };
}

function show(
  contract: Contract,
  {
    purchases = [],
    sales = [],
    fixations = [],
    ...options
  }: { purchases?: Purchase[]; sales?: Sale[]; fixations?: Fixation[] } & Parameters<typeof renderPage>[1] = {},
) {
  serveContractLinks(() => []);
  serveFixations(() => fixations);
  servePurchases(() => purchases);
  serveSales(() => sales);
  serveAccounts([anAccount()]);
  serveContract(() => contract);
  const read: string[] = [];
  server.use(
    http.get("/titles/{id}", ({ params, response }) => {
      const id = String(params.id);
      read.push(id);
      const left = id === OTHER_TITLE ? 300_000 : 4_800_000;
      return response(200).json({
        data: aLoadBill({
          id,
          open_amount: left,
          contract_advance: aBillAdvance({ available: Math.min(left, 2_000_000) }),
        }),
      });
    }),
  );
  renderPage(<ContractPage id={contract.id} />, options);
  return read;
}

function serveDeduct() {
  const sent: { id: string; amount: number }[] = [];
  server.use(
    http.post("/titles/{id}/advance-deductions", async ({ params, request, response }) => {
      const id = String(params.id);
      sent.push({ id, amount: (await request.json()).amount });
      return response(201).json({ data: { title_id: id, title_open_amount: 0, balance: 0 } });
    }),
  );
  return sent;
}

const heading = () => screen.findByRole("heading", { level: 2, name: "Adiantamentos" });
const block = async () => (await heading()).closest("section") as HTMLElement;
const amount = () => screen.findByRole("textbox", { name: "Valor a abater" });

beforeEach(() => {
  resetNavigation();
  window.sessionStorage.clear();
  offered.value = true;
});

describe("deducting from the contract", () => {
  it("starts on the first bill due, changes to another without losing the place, and deducts from it", async () => {
    show(aContract(withAdvances([FIRST, SECOND], anAdvance())));
    const sent = serveDeduct();
    await userEvent.click(within(await block()).getByRole("button", { name: DEDUCT }));
    const dialog = await screen.findByRole("dialog", { name: DEDUCT });
    const bill = within(dialog).getByRole("combobox", { name: "Conta" });
    expect(bill).toHaveTextContent("Carga de 12/03/2026 · vence 10/04/2026 · falta R$ 48.000,00");
    expect(await amount()).toHaveValue("20.000,00");
    await waitFor(() => expect(screen.getByRole("textbox", { name: "Valor a abater" })).toHaveFocus());

    await userEvent.click(bill);
    await userEvent.click(await screen.findByRole("option", { name: /^Carga de 14\/03\/2026/ }));
    await waitFor(() => expect(screen.getByRole("textbox", { name: "Valor a abater" })).toHaveValue("3.000,00"));
    expect(bill).toHaveFocus();
    expect(bill).toHaveTextContent("Carga de 14/03/2026 · vence 15/04/2026 · falta R$ 3.000,00");
    await userEvent.click(within(dialog).getByRole("button", { name: "Abater" }));
    await waitFor(async () => expect(await heading()).toHaveFocus());
    expect(sent).toEqual([{ id: OTHER_TITLE, amount: 300_000 }]);
  });

  it("asks for no bill when there is only one, also on a closed contract", async () => {
    show(aContract({ status: "closed", closed_at: "2026-04-02T13:00:00Z", ...withAdvances([FIRST], anAdvance()) }));
    await userEvent.click(within(await block()).getByRole("button", { name: DEDUCT }));
    await amount();
    expect(screen.queryByRole("combobox", { name: "Conta" })).not.toBeInTheDocument();
    expect(screen.getByRole("dialog")).toHaveAccessibleDescription("Compra de Soja em 10/02/2027 · contrato 012/2027");
  });

  it.each([
    ["without an open bill", [], anAdvance(), undefined, true],
    ["without a balance", [FIRST], anAdvance({ balance: 0, moves: [anAdvanceMove({ amount: 2_000_000 })] }), undefined, true],
    ["without the permission", [FIRST], anAdvance(), restrictedTo("contract:read", "title:read"), true],
    ["with the switch off", [FIRST], anAdvance(), undefined, false],
  ] as const)("offers nothing %s", async (_, open, advance, membership, on) => {
    offered.value = on;
    show(aContract(withAdvances([...open], advance)), { membership });
    expect(within(await block()).queryByRole("button", { name: DEDUCT })).not.toBeInTheDocument();
  });

  it("undoes one advance's part and says what the other keeps, also with the switch off", async () => {
    offered.value = false;
    const move = { load_on: "2026-03-05" };
    show(
      aContract(
        withAdvances(
          [],
          anAdvance({ balance: 1_500_000, moves: [anAdvanceMove({ offset_id: "o1", ...move })] }),
          anAdvance({
            id: "a2",
            paid_on: "2026-03-06",
            balance: 1_300_000,
            moves: [
              anAdvanceMove({ id: "m2", amount: 700_000, offset_id: "o2", ...move }),
              anAdvanceMove({ id: "m3", kind: "return", title_id: null, moved_on: "2026-03-18" }),
            ],
          }),
        ),
      ),
    );
    const bodies: unknown[] = [];
    server.use(
      http.post("/offsets/{id}/reverse", async ({ params, request, response }) => {
        bodies.push({ offset: params.id, ...(await request.json()) });
        return response(200).json({ data: aLoadBill() });
      }),
    );
    const section = await block();
    expect(within(section).getAllByText(/· Carga de 05\/03\/2026$/)).toHaveLength(2);
    expect(within(section).getAllByRole("button", { name: /^Desfazer/ })).toHaveLength(2);
    await userEvent.click(within(section).getByRole("button", { name: UNDO }));
    const dialog = await screen.findByRole("alertdialog", { name: /^Desfazer o abatimento de R\$\s5\.000,00\?$/ });
    expect(dialog).toHaveTextContent("Esta conta tem mais R$ 7.000,00 abatidos de adiantamento, que continuam.");
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Motivo" }), "Abatido na conta errada.");
    await userEvent.click(within(dialog).getByRole("button", { name: "Desfazer abatimento" }));
    await waitFor(async () => expect(await heading()).toHaveFocus());
    expect(bodies).toEqual([{ offset: "o1", title_id: TITLE_ID, reason: "Abatido na conta errada.", version: 3 }]);
  });

  it("doesn't offer to undo without the permission", async () => {
    const live = anAdvanceMove({ offset_id: "o1" });
    show(aContract(withAdvances([], anAdvance({ balance: 1_500_000, moves: [live] }))), {
      membership: restrictedTo("contract:read", "title:read", "settlement:create"),
    });
    expect(within(await block()).queryByRole("button", { name: /^Desfazer/ })).not.toBeInTheDocument();
  });
});

describe("the bills of the loads", () => {
  const deliveries = (name: string) => screen.findByRole("list", { name });

  it("shows each bill's value, deducted, paid and open, and deducts from that load", async () => {
    const waiting = aPurchase({ id: "p2", purchased_on: "2026-03-10", status: "pending", value: null });
    show(aContract(withAdvances([FIRST, SECOND], anAdvance())), { purchases: [load, waiting] });
    const list = await deliveries("Entregas do contrato");
    const [first, second] = within(list).getAllByRole("listitem");
    expect(plain(first)).toContain(
      "Valor da contaR$ 48.000,00AbatidoR$ 10.000,00PagoR$ 5.000,00Em abertoR$ 33.000,00",
    );
    expect(plain(second)).toContain("ContaSem conta ainda");
    expect(within(second).queryByRole("button")).not.toBeInTheDocument();
    await userEvent.click(within(first).getByRole("button", { name: FROM_THE_LOAD }));
    await amount();
    expect(screen.queryByRole("combobox", { name: "Conta" })).not.toBeInTheDocument();
  });

  it("tells two loads of the same day apart", async () => {
    const other = { ...load, id: "p2", title_id: OTHER_TITLE };
    show(aContract(withAdvances([FIRST, SECOND], anAdvance())), { purchases: [load, other] });
    const list = await deliveries("Entregas do contrato");
    expect(within(list).getByRole("button", { name: `${FROM_THE_LOAD}, 1 de 2` })).toBeInTheDocument();
    expect(within(list).getByRole("button", { name: `${FROM_THE_LOAD}, 2 de 2` })).toBeInTheDocument();
  });

  it("takes this contract's part of a divided sale", async () => {
    const part = { title_settled_amount: 700_000, title_advance_amount: 500_000, title_status: "partial" };
    const sale = aSale({
      contract_id: null,
      allocations: [
        aSaleAllocation({ id: "p1", title_id: TITLE_ID, title_amount: 3_000_000, title_open_amount: 2_300_000, ...part }),
        aSaleAllocation({ id: "p2", contract_id: OTHER_TITLE, title_id: OTHER_TITLE, title_amount: 9_900_000, ...part }),
      ],
    });
    const contract = aSaleContract({
      id: SPLIT_CONTRACT_A,
      pricing: "fixed",
      price_per_sack: 12_000,
      ...withAdvances([], anAdvance()),
    });
    show(contract, { sales: [sale] });
    expect(plain(await deliveries("Entregas do contrato"))).toContain(
      "Valor da contaR$ 30.000,00AbatidoR$ 5.000,00RecebidoR$ 2.000,00Em abertoR$ 23.000,00",
    );
  });

  it.each([
    ["with the switch off", false, aContract(withAdvances([FIRST], anAdvance()))],
    ["on a contract without an advance", true, aContract(withAdvances([]))],
  ] as const)("keeps today's table %s, and reads nothing more", async (_, on, contract) => {
    offered.value = on;
    const read = show(contract, { purchases: [load] });
    const table = await screen.findByRole("table", { name: "Entregas do contrato" });
    expect(table).not.toHaveTextContent("Valor da conta");
    expect(screen.queryByRole("button", { name: FROM_THE_LOAD })).not.toBeInTheDocument();
    expect(read).toEqual([]);
  });

  it("has no serious axe violation, on a computer and on a phone", async () => {
    const moves = [anAdvanceMove({ offset_id: "o1", load_on: "2026-03-05" })];
    show(aContract(withAdvances([FIRST, SECOND], anAdvance({ balance: 1_500_000, moves }))), { purchases: [load] });
    await deliveries("Entregas do contrato");
    expect(await seriousAxeViolations()).toEqual([]);
    setViewportWidth(320);
    expect(await seriousAxeViolations()).toEqual([]);
  });
});

describe("the bills of the fixations", () => {
  const FROM_THE_FIXATION = "Abater adiantamento da fixação de 10/03/2026";
  const fixation = aFixation({
    receivable_settled_amount: 1_500_000,
    receivable_open_amount: 6_300_000,
    receivable_advance_amount: 1_000_000,
    receivable_advance_available: 1_000_000,
  });
  const bill: AdvanceOpenTitle = {
    title_id: TITLE_ID,
    load_on: "2026-03-10",
    due_on: "2026-04-10",
    open_amount: 6_300_000,
    fixation: true,
  };

  function answerFixation(registered: Fixation) {
    server.use(http.post("/fixations", ({ response }) => response(201).json({ data: registered })));
  }

  async function registerFixation() {
    const dialog = await screen.findByRole("dialog", { name: "Registrar fixação" });
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Preço por saca (do comprador)" }), "13000");
    await userEvent.click(within(dialog).getByRole("button", { name: "Registrar fixação" }));
  }

  it("shows what was deducted, received and left, and deducts from the fixation", async () => {
    const other = aFixation({ id: "f2", fixed_on: "2026-03-20", receivable_id: null, receivable_amount: null });
    show(aSaleContract(withAdvances([bill, { ...bill, title_id: OTHER_TITLE }], anAdvance())), {
      fixations: [fixation, other],
    });
    expect(screen.queryByText(/ainda não está disponível/)).not.toBeInTheDocument();
    const list = await screen.findByRole("list", { name: "Fixações do contrato" });
    const [first, second] = within(list).getAllByRole("listitem");
    expect(plain(first)).toContain("AbatidoR$ 10.000,00RecebidoR$ 5.000,00Em abertoR$ 63.000,00");
    expect(plain(second)).not.toContain("Abatido");
    expect(within(list).getAllByRole("button", { name: /^Abater/ })).toHaveLength(1);
    await userEvent.click(within(first).getByRole("button", { name: FROM_THE_FIXATION }));
    await amount();
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());

    await userEvent.click(within(await block()).getByRole("button", { name: DEDUCT }));
    const dialog = await screen.findByRole("dialog", { name: DEDUCT });
    expect(within(dialog).getByRole("combobox", { name: "Conta" })).toHaveTextContent(
      "Fixação de 10/03/2026 · vence 10/04/2026 · falta R$ 63.000,00",
    );
  });

  it.each([
    ["with the switch off", false, aSaleContract(withAdvances([bill], anAdvance()))],
    ["on a contract without an advance", true, aSaleContract(withAdvances([]))],
  ] as const)("keeps today's table %s, and reads nothing more", async (_, on, contract) => {
    offered.value = on;
    const read = show(contract, { fixations: [aFixation()] });
    const table = await screen.findByRole("table", { name: "Fixações do contrato" });
    expect(table).not.toHaveTextContent("Abatido");
    expect(screen.queryByRole("button", { name: FROM_THE_FIXATION })).not.toBeInTheDocument();
    expect(read).toEqual([]);
  });

  it("offers to deduct right after registering the fixation, and leaves the person on Fixações", async () => {
    show(aSaleContract(withAdvances([], anAdvance())));
    answerFixation(fixation);
    await userEvent.click((await screen.findAllByRole("button", { name: "Registrar fixação" }))[0]);
    await registerFixation();
    const dialog = await screen.findByRole("dialog", { name: DEDUCT });
    await amount();
    await waitFor(() => expect(within(dialog).getByRole("heading", { name: DEDUCT })).toHaveFocus());
    await userEvent.click(within(dialog).getByRole("button", { name: "Agora não" }));
    await waitFor(() => expect(screen.getByRole("heading", { level: 2, name: "Fixações" })).toHaveFocus());
  });

  it("offers nothing after a fixation with nothing to deduct", async () => {
    const read = show(aSaleContract(withAdvances([], anAdvance())));
    answerFixation(aFixation());
    await userEvent.click((await screen.findAllByRole("button", { name: "Registrar fixação" }))[0]);
    await registerFixation();
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(read).toEqual([]);
  });

  it.each([
    ["offers it from the contracts list too", true],
    ["offers nothing from the list with the switch off", false],
  ] as const)("%s", async (_, on) => {
    offered.value = on;
    serveContracts(() => [aSaleContract({ partner_name: "Ana" })]);
    server.use(http.get("/titles/{id}", ({ response }) => response(200).json({ data: aLoadBill() })));
    answerFixation(fixation);
    renderPage(<ContractsPage />);
    await userEvent.click(await screen.findByRole("button", { name: "Ações do contrato com Ana" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Registrar fixação" }));
    await registerFixation();
    if (on) expect(await screen.findByRole("dialog", { name: DEDUCT })).toBeInTheDocument();
    else await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  });

  it.each([
    ["the contract's page", false],
    ["the contracts list", true],
  ])("offers nothing from %s for a fixation whose bill has nothing open", async (_, fromList) => {
    const undone = { ...fixation, receivable_open_amount: 0 };
    const contract = aSaleContract({ ...withAdvances([], anAdvance()), partner_name: "Ana" });
    const read: string[] = [];
    if (fromList) {
      serveContracts(() => [contract]);
      renderPage(<ContractsPage />);
      await userEvent.click(await screen.findByRole("button", { name: "Ações do contrato com Ana" }));
      await userEvent.click(await screen.findByRole("menuitem", { name: "Registrar fixação" }));
    } else {
      show(contract, { fixations: [undone] });
      await screen.findByRole("list", { name: "Fixações do contrato" });
      expect(screen.queryByRole("button", { name: FROM_THE_FIXATION })).not.toBeInTheDocument();
      await userEvent.click((await screen.findAllByRole("button", { name: "Registrar fixação" }))[0]);
    }
    server.use(
      http.get("/titles/{id}", ({ params, response }) => {
        read.push(String(params.id));
        return response(200).json({ data: aLoadBill() });
      }),
    );
    answerFixation(undone);
    await registerFixation();
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(read).toEqual([]);
  });

  it("names the fixation in the advance's movements, and asks which load when undoing", async () => {
    show(
      aSaleContract(
        withAdvances(
          [],
          anAdvance({
            balance: 1_500_000,
            moves: [anAdvanceMove({ offset_id: "o1", load_on: "2026-03-10", fixation: true })],
          }),
        ),
      ),
    );
    const undone = "01960000-0000-7000-8000-0000000c0011";
    const title = {
      ...aLoadBill(),
      payment_loads: [
        { sale_id: "01960000-0000-7000-8000-0000000c0010", sold_on: "2026-03-05", quantity: 6_000_000, value: 150_000, undone: false },
        { sale_id: undone, sold_on: "2026-03-06", quantity: 6_000_000, value: 150_000, undone: true },
      ],
    };
    const bodies: unknown[] = [];
    server.use(
      http.get("/titles/{id}", ({ response }) => response(200).json({ data: title })),
      http.post("/offsets/{id}/reverse", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(200).json({ data: aLoadBill() });
      }),
    );
    const section = await block();
    expect(within(section).getByText(/· Fixação de 10\/03\/2026$/)).toBeInTheDocument();
    await userEvent.click(within(section).getByRole("button", { name: UNDO }));
    const dialog = await screen.findByRole("alertdialog");
    await userEvent.click(await within(dialog).findByRole("radio", { name: /^Carga de 06\/03\/2026/ }));
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Motivo" }), "Abatido na conta errada.");
    await userEvent.click(within(dialog).getByRole("button", { name: "Desfazer abatimento" }));
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).toMatchObject({ title_id: TITLE_ID, load_sale_id: undone });
  });
});
