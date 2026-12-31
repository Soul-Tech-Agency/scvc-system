import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { seriousAxeViolations } from "@/test/axe";
import { errorBody } from "@/test/factories";
import { setViewportWidth } from "@/test/match-media";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import type { ContractAdvance } from "../api/contract-advances";
import type { Contract } from "../api/contracts";
import {
  ADVANCE_ID,
  REVERSAL,
  aLinkable,
  advancesOf,
  anAdvance,
  anAdvanceMove,
  serveLinkable,
} from "../test/contract-advances";
import { CONTRACT_ID, TITLE_ID, aContract, aSaleContract, anAccount } from "../test/factories";
import {
  farmCompany,
  giveReason,
  renderPage,
  serveAccounts,
  serveContract,
  serveContractLinks,
  serveFixations,
  servePurchases,
  serveSales,
} from "../test/helpers";
import { ContractPage } from "./contract-page";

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

const NAME = "Adiantamentos";
const NONE = "Nenhum adiantamento neste contrato.";
const REGISTER = "Registrar adiantamento";
const LINK = "Ligar lançamento que já existe";
const UNLINK = /^Desligar do contrato o lançamento de 05\/03\/2026 de R\$\s20\.000,00$/;
const RETURN = "Registrar devolução";
const SHOW_REVERSED = "Mostrar estornados";
const REVERSE = /^Estornar o adiantamento de 05\/03\/2026 de R\$\s20\.000,00$/;

function plain(element: Element | null | undefined): string {
  return (element?.textContent ?? "").replace(/\s+/g, " ");
}

function withAdvances(...items: ContractAdvance[]): Pick<Contract, "advances" | "advance_balance"> {
  const advances = advancesOf(...items);
  return { advances, advance_balance: advances.balance || undefined };
}

function serve(read: () => Contract) {
  serveContractLinks(() => []);
  serveFixations(() => []);
  servePurchases(() => []);
  serveSales(() => []);
  serveAccounts([anAccount()]);
  return serveContract(read);
}

function show(contract: Contract, options?: Parameters<typeof renderPage>[1]) {
  serve(() => contract);
  return renderPage(<ContractPage id={contract.id} />, options);
}

async function block() {
  const section = (await screen.findByRole("heading", { level: 2, name: NAME })).closest("section");
  if (!section) throw new Error("No block of the advances");
  return section;
}

const sections = () => screen.getAllByRole("heading", { level: 2 }).map((heading) => heading.textContent);

beforeEach(() => {
  resetNavigation();
  window.sessionStorage.clear();
  offered.value = true;
});

describe("the block Adiantamentos", () => {
  it("adds up what was paid, deducted, returned and is left, before everything else", async () => {
    show(
      aContract(
        withAdvances(
          anAdvance({
            id: "a1",
            amount: 3_000_000,
            balance: 0,
            notes: "Sinal da safra",
            moves: [anAdvanceMove({ amount: 3_000_000 })],
          }),
          anAdvance({
            id: "a2",
            paid_on: "2026-03-10",
            amount: 2_000_000,
            balance: 500_000,
            created_by_name: null,
            moves: [
              anAdvanceMove({ id: "m2", moved_on: "2026-03-12", amount: 1_200_000 }),
              anAdvanceMove({
                id: "m3",
                kind: "return",
                moved_on: "2026-03-18",
                amount: 300_000,
                title_id: null,
                account_name: "Caixa da balança",
              }),
            ],
          }),
        ),
      ),
    );

    const section = await block();
    expect(sections().slice(0, 2)).toEqual([NAME, "O contrato"]);
    const figures = section.querySelector("dl");
    expect(plain(figures)).toBe(
      "Saldo a abaterR$ 5.000,00Pago adiantadoR$ 50.000,00AbatidoR$ 42.000,00DevolvidoR$ 3.000,00",
    );

    const [first, second] = within(within(section).getByRole("list", { name: NAME }))
      .getAllByRole("heading", { level: 3 })
      .map((heading) => heading.closest("li") as HTMLElement);
    expect(plain(first)).toContain("05/03/2026 · R$ 30.000,00 · Sicredi PrincipalSaldo R$ 0,00");
    expect(plain(first)).toContain("Registrado por Ana Exemplo · “Sinal da safra”");
    expect(plain(second)).toContain("10/03/2026 · R$ 20.000,00 · Sicredi PrincipalSaldo R$ 5.000,00");
    expect(plain(second)).toContain("Registrado por (não é mais membro)");

    const moves = within(second).getByRole("list", { name: "Movimentos do adiantamento de 10/03/2026" });
    expect(within(moves).getAllByRole("listitem").map(plain)).toEqual([
      "12/03/2026 · Abatido R$ 12.000,00Ver a conta",
      "18/03/2026 · Devolvido R$ 3.000,00 · Caixa da balançaEstornar",
    ]);
    expect(within(moves).getByRole("link", { name: "Ver a conta" })).toHaveAttribute(
      "href",
      `/financeiro/contas-a-pagar/${TITLE_ID}`,
    );
    expect(within(section).queryByRole("checkbox")).not.toBeInTheDocument();
  });

  it("speaks of the buyer on a sale, leaves an empty Devolvido out and says a fixar can't deduct yet", async () => {
    show(aSaleContract(withAdvances(anAdvance({ moves: [anAdvanceMove()], balance: 1_500_000 }))));
    const section = await block();
    expect(plain(section.querySelector("dl"))).toBe(
      "Saldo a abaterR$ 15.000,00Recebido adiantadoR$ 20.000,00AbatidoR$ 5.000,00",
    );
    expect(within(section).getByRole("link", { name: "Ver a conta" })).toHaveAttribute(
      "href",
      `/financeiro/contas-a-receber/${TITLE_ID}`,
    );
    expect(
      within(section).getByText("Abatimento em contrato a fixar ainda não está disponível."),
    ).toBeInTheDocument();
  });

  it.each([
    ["Saldo do produtor", "O produtor precisa devolver este valor.", aContract],
    ["Saldo do comprador", "A devolver ao comprador.", aSaleContract],
  ] as const)("says who returns what is left of a closed contract: %s", async (label, sentence, contractOf) => {
    show(contractOf({ status: "closed", closed_at: "2026-04-02T13:00:00Z", ...withAdvances(anAdvance()) }));
    const section = await block();
    expect(plain(section.querySelector("dl"))).toContain(`${label}R$ 20.000,00${sentence}`);
    expect(within(section).queryByText("Saldo a abater")).not.toBeInTheDocument();
    expect(within(section).queryByRole("button", { name: REGISTER })).not.toBeInTheDocument();
    expect(within(section).getByRole("button", { name: REVERSE })).toBeInTheDocument();
  });

  it("keeps the label of a closed contract that has nothing left", async () => {
    const used = anAdvance({ balance: 0, moves: [anAdvanceMove({ amount: 2_000_000 })] });
    show(aContract({ status: "closed", closed_at: "2026-04-02T13:00:00Z", ...withAdvances(used) }));
    expect(plain((await block()).querySelector("dl"))).toContain("Saldo a abaterR$ 0,00");
  });

  it("shows the reversed ones only when asked, struck through, with who, when and why", async () => {
    show(
      aContract(
        withAdvances(
          anAdvance({ moves: [anAdvanceMove({ reversal: { ...REVERSAL, reason: "Conta errada." } })] }),
          anAdvance({ id: "a2", paid_on: "2026-03-06", amount: 700_000, balance: 0, reversal: REVERSAL }),
        ),
      ),
    );
    const section = await block();
    expect(plain(section.querySelector("dl"))).toBe("Saldo a abaterR$ 20.000,00Pago adiantadoR$ 20.000,00AbatidoR$ 0,00");
    expect(within(section).queryByText("Estornado")).not.toBeInTheDocument();
    expect(within(section).queryByText(/7\.000,00/)).not.toBeInTheDocument();

    await userEvent.click(within(section).getByRole("checkbox", { name: SHOW_REVERSED }));
    const gone = within(section).getByRole("heading", { level: 3, name: /06\/03\/2026/ });
    expect(gone).toHaveClass("line-through");
    const row = gone.closest("li") as HTMLElement;
    expect(within(row).getByText("Estornado")).toBeInTheDocument();
    expect(plain(row)).toContain("por Bruno Exemplo em 20/03/2026. Motivo: Lançado no contrato errado.");
    expect(plain(row)).not.toContain("Saldo");
    expect(within(row).queryByRole("button")).not.toBeInTheDocument();
    const move = within(section).getByRole("list", { name: "Movimentos do adiantamento de 05/03/2026" });
    expect(plain(move)).toContain("Motivo: Conta errada.");
    expect(within(move).getByText(/Abatido/)).toHaveClass("line-through");
    expect(within(section).getAllByRole("button", { name: /^Estornar/ })).toHaveLength(1);

    await userEvent.click(within(section).getByRole("checkbox", { name: SHOW_REVERSED }));
    expect(within(section).queryByText("Estornado")).not.toBeInTheDocument();
  });

  it("shows no figure when every advance was reversed", async () => {
    show(aContract(withAdvances(anAdvance({ balance: 0, reversal: REVERSAL }))));
    const section = await block();
    expect(within(section).getByText(NONE)).toBeInTheDocument();
    expect(section.querySelector("dl")).toBeNull();
    expect(within(section).queryByRole("list")).not.toBeInTheDocument();
    await userEvent.click(within(section).getByRole("checkbox", { name: SHOW_REVERSED }));
    expect(within(section).getByText("Estornado")).toBeInTheDocument();
  });

  it("comes after the progress while there is none, and offers the first one", async () => {
    show(aContract(withAdvances()));
    const section = await block();
    const names = sections();
    expect(names.indexOf(NAME)).toBe(names.indexOf("Andamento") + 1);
    expect(within(section).getByText(NONE)).toBeInTheDocument();
    expect(within(section).queryByRole("checkbox")).not.toBeInTheDocument();
    expect(within(section).getByRole("button", { name: REGISTER })).toBeInTheDocument();
  });

  it("offers nothing on a closed contract without one", async () => {
    show(aContract({ status: "closed", closed_at: "2026-04-02T13:00:00Z", ...withAdvances() }));
    const section = await block();
    expect(within(section).getByText(NONE)).toBeInTheDocument();
    expect(within(section).queryByRole("button")).not.toBeInTheDocument();
  });

  it("marks an advance made from an entry that already existed, and unlinks it instead of reversing", async () => {
    show(aContract(withAdvances(anAdvance({ linked: true }))));
    const section = await block();
    expect(within(section).getByText("Lançamento já existente")).toBeInTheDocument();
    expect(within(section).queryByRole("button", { name: /^Estornar/ })).not.toBeInTheDocument();
    expect(within(section).getByRole("button", { name: UNLINK })).toHaveTextContent("Desligar do contrato");
  });

  it("explains why an advance in use can't be undone, and does nothing", async () => {
    show(aContract(withAdvances(anAdvance({ balance: 1_500_000, moves: [anAdvanceMove()] }))));
    const button = within(await block()).getByRole("button", { name: REVERSE });
    expect(button).toHaveAttribute("aria-disabled", "true");
    expect(button).toHaveAccessibleDescription("Desfaça os abatimentos e as devoluções deste adiantamento antes.");
    await userEvent.click(button);
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
  });

  it("asks to undo the advance before removing, and leads to it", async () => {
    show(aContract(withAdvances(anAdvance())));
    await userEvent.click(await screen.findByRole("button", { name: "Mais ações" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Remover" }));
    const steps = await screen.findByRole("alertdialog", { name: "Ainda não dá para remover" });
    expect(within(steps).getAllByRole("listitem")[1]).toHaveTextContent("Estorne o adiantamento.");
    await userEvent.click(within(steps).getByRole("button", { name: "Ir para Adiantamentos" }));
    await waitFor(() => expect(screen.getByRole("heading", { level: 2, name: "Adiantamentos" })).toHaveFocus());
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
  });

  it.each([
    ["linked", [anAdvance({ linked: true })], "Desligue do contrato o lançamento ligado como adiantamento."],
    [
      "of both kinds",
      [anAdvance(), anAdvance({ id: "a2", linked: true })],
      "Estorne o adiantamento. Desligue do contrato o lançamento ligado como adiantamento.",
    ],
    [
      "linked, the other already reversed",
      [anAdvance({ balance: 0, reversal: REVERSAL }), anAdvance({ id: "a2", linked: true })],
      "Desligue do contrato o lançamento ligado como adiantamento.",
    ],
  ])("says how to undo, before removing, an advance %s", async (_, items, text) => {
    show(aContract(withAdvances(...items)));
    await userEvent.click(await screen.findByRole("button", { name: "Mais ações" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Remover" }));
    const steps = await screen.findByRole("alertdialog", { name: "Ainda não dá para remover" });
    expect(plain(within(steps).getAllByRole("listitem")[1])).toBe(`${text} Ir para Adiantamentos`);
  });

  it("sends who can't unlink to who can", async () => {
    show(aContract(withAdvances(anAdvance({ linked: true }))), {
      membership: restrictedTo("contract:read", "title:read", "contract:delete"),
    });
    await userEvent.click(await screen.findByRole("button", { name: "Mais ações" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Remover" }));
    const steps = await screen.findByRole("alertdialog", { name: "Ainda não dá para remover" });
    expect(within(steps).getAllByRole("listitem")[1]).toHaveTextContent(
      "Peça a quem pode desligar do contrato o lançamento ligado como adiantamento.",
    );
  });

  it("shows the server's refusal to remove a contract with an advance", async () => {
    const message = "O contrato tem adiantamento e não pode ser removido. Estorne o adiantamento antes.";
    show(aContract());
    server.use(
      http.delete("/contracts/{id}", ({ response }) => response(422).json(errorBody("contract_in_use", message))),
    );
    await userEvent.click(await screen.findByRole("button", { name: "Mais ações" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Remover" }));
    const dialog = await screen.findByRole("alertdialog");
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Motivo" }), "Digitado duas vezes.");
    await userEvent.click(within(dialog).getByRole("button", { name: "Remover" }));
    expect(await screen.findByRole("alertdialog", { name: "Ainda não dá para remover" })).toHaveTextContent(message);
  });

  it("has no serious axe violation, on a computer and on a phone", async () => {
    const contract = aContract(
      withAdvances(
        anAdvance({ balance: 1_500_000, moves: [anAdvanceMove()] }),
        anAdvance({ id: "a2", linked: true, notes: "Pago no Pix" }),
        anAdvance({ id: "a3", balance: 0, reversal: REVERSAL }),
      ),
    );
    for (const width of [1280, 320]) {
      setViewportWidth(width);
      const page = show(contract);
      await userEvent.click(within(await block()).getByRole("checkbox", { name: SHOW_REVERSED }));
      expect(await seriousAxeViolations()).toEqual([]);
      page.unmount();
    }
  });
});

describe("who sees the advances", () => {
  const readers = [
    "contract:read",
    "title:read",
    "account:read",
    "transaction:read",
    "settlement:create",
    "settlement:delete",
  ];
  const without = (permission: string) => ({
    membership: restrictedTo(...readers.filter((each) => each !== permission)),
  });

  it.each([
    ["settlement:create", REGISTER, 1],
    ["settlement:create", LINK, 1],
    ["account:read", REGISTER, 2],
    ["settlement:create", RETURN, 1],
    ["account:read", RETURN, 2],
    ["transaction:read", LINK, 3],
    ["settlement:delete", REVERSE, 3],
  ])("draws no button that needs %s", async (permission, name, left) => {
    show(aContract(withAdvances(anAdvance())), without(permission));
    const section = await block();
    expect(within(section).queryByRole("button", { name })).not.toBeInTheDocument();
    expect(within(section).getAllByRole("button")).toHaveLength(left);
  });

  it("draws nothing without what the API leaves out", async () => {
    show(aContract(), without("title:read"));
    expect(await screen.findByRole("heading", { level: 2, name: "O contrato" })).toBeInTheDocument();
    expect(screen.queryByRole("heading", { name: NAME })).not.toBeInTheDocument();
  });

  it("leaves out the account the member can't read", async () => {
    show(aContract(withAdvances(anAdvance({ account_name: null }))), without("account:read"));
    expect(plain(within(await block()).getByRole("heading", { level: 3 }))).toBe("05/03/2026 · R$ 20.000,00");
  });
});

describe("while the advances are switched off", () => {
  beforeEach(() => {
    offered.value = false;
  });

  it("draws nothing on a contract without an advance", async () => {
    show(aContract(withAdvances()));
    expect(await screen.findByRole("heading", { level: 2, name: "Andamento" })).toBeInTheDocument();
    expect(screen.queryByRole("heading", { name: NAME })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: REGISTER })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: LINK })).not.toBeInTheDocument();
  });

  it("still shows and undoes one that exists, without offering another", async () => {
    const asked = serveLinkable(() => [aLinkable()]);
    show(aContract(withAdvances(anAdvance())));
    const section = await block();
    expect(within(section).queryByRole("button", { name: REGISTER })).not.toBeInTheDocument();
    expect(within(section).queryByRole("button", { name: LINK })).not.toBeInTheDocument();
    expect(asked).toEqual([]);
    expect(within(section).getByRole("button", { name: REVERSE })).toBeInTheDocument();
  });
});

describe("registering from the contract", () => {
  it("shows the first advance at the top and puts the focus on the block", async () => {
    const success = vi.spyOn(notify, "success");
    let contract = aContract(withAdvances());
    serve(() => contract);
    server.use(
      http.post("/contracts/{id}/advances", ({ response }) => {
        contract = aContract(withAdvances(anAdvance()));
        return response(201).json({
          data: { id: ADVANCE_ID, contract_id: CONTRACT_ID, amount: 2_000_000, paid_on: "2026-03-05", balance: 2_000_000 },
        });
      }),
    );
    renderPage(<ContractPage id={CONTRACT_ID} />);
    await userEvent.click(within(await block()).getByRole("button", { name: REGISTER }));
    const dialog = await screen.findByRole("dialog", { name: REGISTER });
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Valor" }), "2000000");
    await waitFor(() =>
      expect(within(dialog).getByRole("combobox", { name: "Pago com a conta" })).toHaveTextContent("Sicredi Principal"),
    );
    await userEvent.click(within(dialog).getByRole("button", { name: REGISTER }));

    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(success).toHaveBeenCalledWith("Adiantamento registrado.");
    expect(sections()[0]).toBe(NAME);
    expect(plain((await block()).querySelector("dl"))).toContain("Saldo a abaterR$ 20.000,00");
    await waitFor(() => expect(screen.getByRole("heading", { level: 2, name: NAME })).toHaveFocus());
  });

  it("goes back to the button when the person gives up", async () => {
    show(aContract(withAdvances()));
    const button = within(await block()).getByRole("button", { name: REGISTER });
    await userEvent.click(button);
    await userEvent.click(within(await screen.findByRole("dialog")).getByRole("button", { name: "Cancelar" }));
    await waitFor(() => expect(button).toHaveFocus());
  });
});

describe("an entry that already existed", () => {
  it("is linked from the contract, and the focus goes to the block", async () => {
    const asked = serveLinkable(() => [aLinkable()]);
    let contract = aContract(withAdvances());
    serve(() => contract);
    server.use(
      http.post("/contracts/{id}/advances/link", ({ response }) => {
        contract = aContract(withAdvances(anAdvance({ linked: true })));
        return response(201).json({
          data: { id: ADVANCE_ID, contract_id: CONTRACT_ID, amount: 2_000_000, paid_on: "2026-01-10", balance: 2_000_000 },
        });
      }),
    );
    renderPage(<ContractPage id={CONTRACT_ID} />);
    const button = within(await block()).getByRole("button", { name: LINK });
    expect(asked).toEqual([]);
    await userEvent.click(button);
    const dialog = await screen.findByRole("dialog", { name: LINK });
    await userEvent.click(await within(dialog).findByRole("radio"));
    await userEvent.click(within(dialog).getByRole("button", { name: "Ligar ao contrato" }));

    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(within(await block()).getByText("Lançamento já existente")).toBeInTheDocument();
    await waitFor(() => expect(screen.getByRole("heading", { level: 2, name: NAME })).toHaveFocus());
  });

  it("isn't offered on a closed contract, which still unlinks", async () => {
    show(aContract({ status: "closed", closed_at: "2026-04-02T13:00:00Z", ...withAdvances(anAdvance({ linked: true })) }));
    const section = await block();
    expect(within(section).queryByRole("button", { name: LINK })).not.toBeInTheDocument();
    expect(within(section).getByRole("button", { name: UNLINK })).toBeInTheDocument();
  });

  async function startUnlinking() {
    let contract = aContract(withAdvances(anAdvance({ linked: true })));
    serve(() => contract);
    renderPage(<ContractPage id={CONTRACT_ID} />);
    await userEvent.click(within(await block()).getByRole("button", { name: UNLINK }));
    contract = aContract(withAdvances(anAdvance({ linked: true, balance: 0, reversal: REVERSAL })));
    return screen.findByRole("alertdialog", {
      name: /^Desligar o lançamento de R\$\s20\.000,00 deste contrato\?$/,
    });
  }

  it("is unlinked with a reason, and stays in the history as Estornado", async () => {
    const success = vi.spyOn(notify, "success");
    const sent: unknown[] = [];
    server.use(
      http.post("/contract-advances/{id}/reverse", async ({ params, request, response }) => {
        sent.push([params.id, await request.json()]);
        return response(200).json({
          data: { id: ADVANCE_ID, contract_id: CONTRACT_ID, amount: 2_000_000, paid_on: "2026-03-05", balance: 0 },
        });
      }),
    );
    const dialog = await startUnlinking();
    expect(dialog).toHaveAccessibleDescription(
      "O lançamento de 05/03/2026 continua na conta Sicredi Principal e pode ser ligado de novo. O banco não muda.",
    );
    const confirm = within(dialog).getByRole("button", { name: "Desligar do contrato" });
    await userEvent.click(confirm);
    const reason = within(dialog).getByRole("textbox", { name: "Motivo" });
    expect(reason).toHaveAccessibleDescription("Escreva o motivo (pelo menos 10 caracteres).");
    expect(sent).toEqual([]);

    await userEvent.type(reason, REVERSAL.reason);
    await userEvent.click(confirm);
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    expect(sent).toEqual([[ADVANCE_ID, { reason: REVERSAL.reason }]]);
    expect(success).toHaveBeenCalledWith("Lançamento desligado do contrato.");
    const section = await block();
    await userEvent.click(within(section).getByRole("checkbox", { name: SHOW_REVERSED }));
    expect(within(section).getByText("Estornado")).toBeInTheDocument();
  });

  it("says it was already unlinked, and closes", async () => {
    const info = vi.spyOn(notify, "info");
    server.use(
      http.post("/contract-advances/{id}/reverse", ({ response }) =>
        response(422).json(errorBody("contract_advance_reversed", "Esse adiantamento já foi estornado.")),
      ),
    );
    const dialog = await startUnlinking();
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Motivo" }), REVERSAL.reason);
    await userEvent.click(within(dialog).getByRole("button", { name: "Desligar do contrato" }));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    expect(info).toHaveBeenCalledWith("Esse lançamento já foi desligado do contrato.");
  });
});

describe("undoing an advance", () => {
  let contract: Contract;
  let sent: unknown[];

  async function start() {
    serve(() => contract);
    renderPage(<ContractPage id={contract.id} />);
    await userEvent.click(within(await block()).getByRole("button", { name: REVERSE }));
    return screen.findByRole("alertdialog", { name: /^Estornar o adiantamento de R\$\s20\.000,00\?$/ });
  }

  async function undo(dialog: HTMLElement) {
    await giveReason(REVERSAL.reason);
    await userEvent.click(within(dialog).getByRole("button", { name: "Estornar adiantamento" }));
  }

  function refuse(status: number, code: string, message: string, field?: string) {
    server.use(
      http.post("/contract-advances/{id}/reverse", ({ response }) =>
        response(status as 422).json(errorBody(code, message, field)),
      ),
    );
  }

  beforeEach(() => {
    contract = aContract(withAdvances(anAdvance()));
    sent = [];
    server.use(
      http.post("/contract-advances/{id}/reverse", async ({ params, request, response }) => {
        sent.push([params.id, await request.json()]);
        contract = aContract(withAdvances(anAdvance({ balance: 0, reversal: REVERSAL })));
        return response(200).json({
          data: { id: ADVANCE_ID, contract_id: CONTRACT_ID, amount: 2_000_000, paid_on: "2026-03-05", balance: 0 },
        });
      }),
    );
  });

  it("asks why, keeps it in the history and puts the focus on the block", async () => {
    const success = vi.spyOn(notify, "success");
    const dialog = await start();
    expect(dialog).toHaveAccessibleDescription(
      "O lançamento de 05/03/2026 sai da conta Sicredi Principal. O adiantamento fica no histórico como Estornado.",
    );
    await waitFor(() => expect(within(dialog).getByRole("button", { name: "Cancelar" })).toHaveFocus());
    const reason = within(dialog).getByRole("textbox", { name: "Motivo do estorno" });
    expect(reason).toHaveAccessibleDescription("Obrigatório, pelo menos 10 caracteres.");
    await userEvent.click(within(dialog).getByRole("button", { name: "Estornar adiantamento" }));
    expect(reason).toHaveAccessibleDescription("Escreva o motivo do estorno (pelo menos 10 caracteres).");
    expect(sent).toEqual([]);

    await undo(dialog);
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    expect(sent).toEqual([[ADVANCE_ID, { reason: REVERSAL.reason }]]);
    expect(success).toHaveBeenCalledWith("Adiantamento estornado.");
    const section = await block();
    expect(within(section).getByText(NONE)).toBeInTheDocument();
    expect(within(section).getByRole("checkbox", { name: SHOW_REVERSED })).toBeInTheDocument();
    await waitFor(() => expect(within(section).getByRole("heading", { name: NAME })).toHaveFocus());
  });

  it("goes back to the button when the person gives up", async () => {
    const dialog = await start();
    await userEvent.click(within(dialog).getByRole("button", { name: "Cancelar" }));
    await waitFor(() => expect(screen.getByRole("button", { name: REVERSE })).toHaveFocus());
    expect(sent).toEqual([]);
  });

  it("puts a refused reason under the reason", async () => {
    refuse(422, "invalid", "Escreva pelo menos 10 letras no motivo.", "reason");
    const dialog = await start();
    await undo(dialog);
    await waitFor(() =>
      expect(within(dialog).getByRole("textbox", { name: "Motivo do estorno" })).toHaveAccessibleDescription(
        "Escreva pelo menos 10 letras no motivo.",
      ),
    );
  });

  it.each([
    [422, "contract_advance_in_use", "Desfaça os abatimentos e as devoluções deste adiantamento antes.", undefined],
    [422, "period_closed", "O mês de março de 2026 está fechado.", undefined],
    [422, "invalid", "A conta foi removida. Restaure a conta antes.", "account_id"],
    [409, "conflict", "O registro foi alterado por outra pessoa.", undefined],
  ])("keeps the dialog with the API's sentence on a %i %s", async (status, code, message, field) => {
    refuse(status, code, message, field);
    const dialog = await start();
    await undo(dialog);
    expect(await within(dialog).findByRole("alert")).toHaveTextContent(message);
    expect(within(dialog).getByRole("textbox", { name: "Motivo do estorno" })).toHaveValue(REVERSAL.reason);
  });

  it("reads the contract again from Atualizar", async () => {
    refuse(409, "conflict", "O registro foi alterado por outra pessoa.");
    const dialog = await start();
    await undo(dialog);
    const refresh = await within(dialog).findByRole("button", { name: "Atualizar" });
    contract = aContract(withAdvances(anAdvance({ balance: 1_500_000, moves: [anAdvanceMove()] })));
    await userEvent.click(refresh);
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    await waitFor(() => expect(screen.getByRole("button", { name: REVERSE })).toHaveAttribute("aria-disabled", "true"));
  });

  it.each([
    [404, "not_found", "Registro não encontrado."],
    [422, "contract_advance_reversed", "Esse adiantamento já foi estornado."],
  ])("says it was already undone on a %i %s, and closes", async (status, code, message) => {
    const info = vi.spyOn(notify, "info");
    refuse(status, code, message);
    const dialog = await start();
    contract = aContract(withAdvances(anAdvance({ balance: 0, reversal: REVERSAL })));
    await undo(dialog);
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    expect(info).toHaveBeenCalledWith("Esse adiantamento já foi estornado.");
    expect(within(await block()).getByText(NONE)).toBeInTheDocument();
  });

  it("says the figures could not be read again, without hiding the rest of the contract", async () => {
    const dialog = await start();
    server.use(
      http.get("/contracts/{id}", ({ response }) =>
        response(500).json(errorBody("internal", "Erro interno. Tente novamente.")),
      ),
    );
    await undo(dialog);
    const section = await block();
    expect(await within(section).findByText("Não foi possível carregar os adiantamentos.")).toBeInTheDocument();
    expect(section.querySelector("dl")).toBeNull();
    expect(screen.getByRole("heading", { level: 2, name: "O contrato" })).toBeInTheDocument();

    serveContract(() => contract);
    await userEvent.click(within(section).getByRole("button", { name: "Tentar de novo" }));
    expect(await within(section).findByText(NONE)).toBeInTheDocument();
    expect(within(section).getByRole("heading", { name: NAME })).toHaveFocus();
  });
});

describe("a farm", () => {
  it("sees the advances of its sale contracts", async () => {
    show(aSaleContract(withAdvances(anAdvance())), { company: farmCompany });
    expect(plain((await block()).querySelector("dl"))).toContain("Recebido adiantadoR$ 20.000,00");
  });
});

describe("giving back what is left", () => {
  const back = anAdvanceMove({
    id: "r1",
    kind: "return",
    moved_on: "2026-03-18",
    amount: 300_000,
    title_id: null,
    account_name: "Sicredi Principal",
  });
  const closed = { status: "closed", closed_at: "2026-04-02T13:00:00Z" };
  const REVERSE_RETURN = /^Estornar a devolução de 18\/03\/2026 de R\$\s3\.000,00$/;

  it("is registered on a closed contract, and the focus goes to the block", async () => {
    let contract = aContract({ ...closed, ...withAdvances(anAdvance({ amount: 300_000, balance: 300_000 })) });
    serve(() => contract);
    server.use(
      http.post("/contracts/{id}/advance-returns", ({ response }) => {
        contract = aContract({ ...closed, ...withAdvances(anAdvance({ amount: 300_000, balance: 0, moves: [back] })) });
        return response(201).json({
          data: { id: ADVANCE_ID, contract_id: CONTRACT_ID, amount: 300_000, paid_on: "2026-03-05", balance: 0 },
        });
      }),
    );
    renderPage(<ContractPage id={CONTRACT_ID} />);
    await userEvent.click(within(await block()).getByRole("button", { name: RETURN }));
    const dialog = await screen.findByRole("dialog", { name: RETURN });
    await waitFor(() =>
      expect(within(dialog).getByRole("combobox", { name: "Recebido na conta" })).toHaveTextContent("Sicredi Principal"),
    );
    await userEvent.click(within(dialog).getByRole("button", { name: RETURN }));
    await waitFor(() => expect(screen.getByRole("heading", { level: 2, name: NAME })).toHaveFocus());
    const section = await block();
    expect(await within(section).findByRole("button", { name: REVERSE_RETURN })).toBeInTheDocument();
    expect(within(section).queryByRole("button", { name: RETURN })).not.toBeInTheDocument();
  });

  it("isn't offered while switched off, and one that exists can still be undone", async () => {
    offered.value = false;
    const success = vi.spyOn(notify, "success");
    show(aContract(withAdvances(anAdvance({ balance: 1_700_000, moves: [back] }))));
    const sent: unknown[] = [];
    server.use(
      http.post("/contract-advance-returns/{id}/reverse", async ({ params, request, response }) => {
        sent.push({ id: params.id, ...(await request.json()) });
        return response(200).json({
          data: { id: ADVANCE_ID, contract_id: CONTRACT_ID, amount: 2_000_000, paid_on: "2026-03-05", balance: 2_000_000 },
        });
      }),
    );
    const section = await block();
    expect(within(section).queryByRole("button", { name: RETURN })).not.toBeInTheDocument();
    await userEvent.click(within(section).getByRole("button", { name: REVERSE_RETURN }));
    const dialog = await screen.findByRole("alertdialog", { name: /^Estornar a devolução de R\$\s3\.000,00\?$/ });
    expect(dialog).toHaveTextContent(
      "O lançamento de 18/03/2026 sai da conta Sicredi Principal e o saldo do adiantamento volta.",
    );
    await giveReason("Devolvido na conta errada.");
    await userEvent.click(within(dialog).getByRole("button", { name: "Estornar devolução" }));
    await waitFor(() => expect(screen.getByRole("heading", { level: 2, name: NAME })).toHaveFocus());
    expect(sent).toEqual([{ id: "r1", reason: "Devolvido na conta errada." }]);
    expect(success).toHaveBeenCalledWith("Devolução estornada.");
  });

  it.each([
    ["contract_advance_return_reversed", null],
    ["period_closed", "O mês de março de 2026 está fechado."],
  ] as const)("answers %s", async (code, stays) => {
    const info = vi.spyOn(notify, "info");
    show(aContract(withAdvances(anAdvance({ balance: 1_700_000, moves: [back] }))));
    server.use(
      http.post("/contract-advance-returns/{id}/reverse", ({ response }) =>
        response(422).json(errorBody(code, stays ?? "Já estornada.")),
      ),
    );
    await userEvent.click(within(await block()).getByRole("button", { name: REVERSE_RETURN }));
    const dialog = await screen.findByRole("alertdialog");
    await giveReason("Devolvido na conta errada.");
    await userEvent.click(within(dialog).getByRole("button", { name: "Estornar devolução" }));
    if (stays) {
      expect(await within(dialog).findByText(stays)).toBeInTheDocument();
    } else {
      await waitFor(() => expect(info).toHaveBeenCalledWith("Essa devolução já foi estornada."));
      await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    }
  });

  it("offers nothing to give back without a balance, nor to undo without the permission", async () => {
    show(aContract(withAdvances(anAdvance({ amount: 300_000, balance: 0, moves: [back] }))), {
      membership: restrictedTo("contract:read", "title:read", "account:read", "settlement:create"),
    });
    const section = await block();
    expect(within(section).queryByRole("button", { name: RETURN })).not.toBeInTheDocument();
    expect(within(section).queryByRole("button", { name: REVERSE_RETURN })).not.toBeInTheDocument();
  });
});
