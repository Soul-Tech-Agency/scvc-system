import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse, http as rawHttp } from "msw";
import { useState } from "react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { aDocument, aProof, aSettlementBlock, documentsOf, serveDocuments, URL_OF } from "@/test/finance-documents/factories";
import { XhrOverFetch } from "@/test/finance-documents/xhr-over-fetch";
import { errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { restrictedTo } from "@/test/render";

import type { CustomerCredit, CustomerCreditMove } from "../api/customer-credits";
import { ACCOUNT_ID, TITLE_ID, aSettlement, aTitle, anAccount } from "../test/factories";
import { giveReason, renderPage, serveAccounts, serveTitle } from "../test/helpers";
import { ReverseSettlementDialog } from "./settlement-dialog";
import { TitlePage } from "./title-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);
vi.setConfig({ testTimeout: 60_000 });
configure({ asyncUtilTimeout: 8_000 });

const CREDIT_ID = "01960000-0000-7000-8000-0000000c0001";
const MOVE_ID = "01960000-0000-7000-8000-0000000c0003";

function aCredit(overrides: Partial<CustomerCredit> = {}): CustomerCredit {
  return {
    id: CREDIT_ID,
    amount: 97_000,
    balance: 97_000,
    settlement_id: "01960000-0000-7000-8000-0000000c0004",
    title_id: "01960000-0000-7000-8000-0000000c0002",
    title_description: "Venda de milho",
    settled_on: "2026-11-13",
    reason: "Venda desfeita.",
    created_by_name: "Maria",
    created_at: "2026-11-20T12:00:00Z",
    can_use: false,
    can_return: false,
    moves: [],
    ...overrides,
  };
}

function aMove(overrides: Partial<CustomerCreditMove> = {}): CustomerCreditMove {
  return {
    id: MOVE_ID,
    kind: "use",
    amount: 30_000,
    moved_on: "2026-12-01",
    title_id: "01960000-0000-7000-8000-0000000c0005",
    title_description: "Venda de soja",
    document_ids: [],
    created_by_name: "João",
    undone: null,
    ...overrides,
  };
}

const paid = aSettlement({ amount: 100_000, interest: 2_000, discount: 5_000, net: 97_000, settled_on: "2026-11-13" });

let sent: unknown[];

beforeEach(() => {
  sent = [];
  server.use(
    http.delete("/settlements/{id}", async ({ request, response }) => {
      sent.push(await request.json());
      return response(200).json({ data: aSettlement() });
    }),
  );
});

function Reverser({
  allowed = true,
  again = false,
  proof = true,
}: {
  allowed?: boolean;
  again?: boolean;
  proof?: boolean;
}) {
  const [open, setOpen] = useState(true);
  return (
    <ReverseSettlementDialog
      settlement={{ ...paid, refund_proof_required: proof || undefined, can_keep_as_credit: allowed || undefined }}
      receivable
      again={again}
      open={open}
      onOpenChange={setOpen}
      undone={false}
      onReversed={() => undefined}
      onRefresh={() => undefined}
    />
  );
}

async function show(props: Parameters<typeof Reverser>[0] = {}) {
  renderPage(<Reverser {...props} />);
  return screen.findByRole("alertdialog");
}

const KEEP = "Deixar como crédito do cliente";
const GIVEN_BACK = "O dinheiro foi devolvido";
const MISTAKE = "Foi digitado por engano: nenhum dinheiro saiu nem entrou";
const WRONG_DATA = "O pagamento existe, lancei com dado errado";
const keepOption = (dialog: HTMLElement) => within(dialog).getByRole("radio", { name: KEEP });
const confirm = (dialog: HTMLElement) => userEvent.click(within(dialog).getByRole("button", { name: "Estornar baixa" }));

describe("the money of a sale kept as the customer's credit", () => {
  it("starts on giving the money back, with its proof", async () => {
    const dialog = await show();
    expect(within(dialog).getByRole("radio", { name: GIVEN_BACK })).toBeChecked();
    expect(within(dialog).getByLabelText("Comprovante da devolução")).toBeInTheDocument();
    await giveReason();
    await confirm(dialog);
    expect(await within(dialog).findByText("A baixa não foi estornada.")).toBeInTheDocument();
    expect(sent).toEqual([]);
  });

  it("is chosen by keyboard, asks for no proof and says what stays where", async () => {
    const dialog = await show();
    within(dialog).getByRole("radio", { name: GIVEN_BACK }).focus();
    await userEvent.keyboard("{ArrowDown}");
    await waitFor(() => expect(keepOption(dialog)).toBeChecked());
    expect(within(dialog).queryByLabelText("Comprovante da devolução")).not.toBeInTheDocument();
    expect(dialog.querySelector("[aria-live=polite]")).toHaveTextContent("fica como crédito do cliente");
    expect(dialog).toHaveAccessibleDescription(/o valor de R\$\s970,00 fica como crédito do cliente\. O dinheiro continua na conta/);

    await giveReason("Venda desfeita.");
    await confirm(dialog);
    await waitFor(() => expect(sent).toEqual([{ reason: "Venda desfeita.", to_correct: false, keep_as_credit: true }]));
  });

  it("shows the server's refusal", async () => {
    server.use(
      http.delete("/settlements/{id}", ({ response }) =>
        response(422).json(errorBody("customer_credit_not_allowed", "Só o valor recebido de uma venda.")),
      ),
    );
    const dialog = await show();
    await userEvent.click(keepOption(dialog));
    await giveReason();
    await confirm(dialog);
    expect(await within(dialog).findByText("Só o valor recebido de uma venda.")).toBeInTheDocument();
  });

  it.each<[Parameters<typeof Reverser>[0], string[]]>([
    [{}, [GIVEN_BACK, KEEP, MISTAKE, WRONG_DATA]],
    [{ proof: false }, ["Devolver o dinheiro", KEEP]],
    [{ allowed: false }, [GIVEN_BACK, MISTAKE, WRONG_DATA]],
    [{ again: true }, [GIVEN_BACK, MISTAKE, WRONG_DATA]],
    [{ allowed: false, proof: false }, []],
  ])("offers with %o only %o", async (props, labels) => {
    const dialog = await show(props);
    expect(within(dialog).queryAllByRole("radio").map((radio) => radio.closest("label")?.textContent)).toEqual(labels);
  });
});

describe("the customer's credit on the bill", () => {
  it("says how much, where it came from and that it isn't used by itself", async () => {
    const title = {
      ...aTitle({ kind: "receivable" }),
      customer_credits: [aCredit()],
    };
    serveTitle(() => title);
    renderPage(<TitlePage kind="receivable" id={TITLE_ID} />);

    expect(await screen.findByText(/Este cliente tem crédito de R\$\s970,00\. O valor não é descontado sozinho/)).toBeInTheDocument();
    const link = screen.getByRole("link", { name: "Venda de milho" });
    expect(link).toHaveAttribute("href", expect.stringContaining("01960000-0000-7000-8000-0000000c0002"));
    expect(link.closest("li")).toHaveTextContent(/recebido em 13\/11\/2026, da conta a receber Venda de milho.*Deixado como crédito por Maria\. Motivo: Venda desfeita\./);
  });

  it("leaves out why and by whom when the server doesn't say", async () => {
    const credit = aCredit({ reason: null, created_by_name: null });
    const title = { ...aTitle({ kind: "receivable" }), customer_credits: [credit] };
    serveTitle(() => title);
    renderPage(<TitlePage kind="receivable" id={TITLE_ID} />);
    const item = (await screen.findByRole("link", { name: "Venda de milho" })).closest("li");
    expect(item).not.toHaveTextContent(/Deixado|Motivo|null/);
  });

  it("says nothing without a credit", async () => {
    serveTitle(() => aTitle({ kind: "receivable" }));
    renderPage(<TitlePage kind="receivable" id={TITLE_ID} />);
    expect(await screen.findByRole("heading", { name: "A conta" })).toBeInTheDocument();
    expect(screen.queryByText(/tem crédito de/)).not.toBeInTheDocument();
  });
});

describe("the customer's credit used, returned and undone", () => {
  const moved = { data: { id: MOVE_ID, credit_id: CREDIT_ID, amount: 97_000, moved_on: "2026-12-01" } };

  async function open(credit: CustomerCredit, options?: Parameters<typeof renderPage>[1]) {
    const title = { ...aTitle({ kind: "receivable" }), customer_credits: [credit] };
    serveTitle(() => title);
    renderPage(<TitlePage kind="receivable" id={TITLE_ID} />, options);
    await screen.findByRole("link", { name: "Venda de milho" });
    return title;
  }

  it("offers nothing the server doesn't allow", async () => {
    await open(aCredit());
    expect(screen.queryByRole("button", { name: /^Usar nesta conta/ })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /^Devolver/ })).not.toBeInTheDocument();
  });

  it("pays this bill with what the person types, up to the credit, by keyboard", async () => {
    server.use(
      http.post("/partner-credits/{id}/use", async ({ params, request, response }) => {
        sent.push([params.id, await request.json()]);
        return response(201).json(moved);
      }),
    );
    const title = await open(aCredit({ balance: 10_000, can_use: true }));
    screen.getByRole("button", { name: /^Usar nesta conta o crédito de R\$\s100,00/ }).focus();
    await userEvent.keyboard("{Enter}");
    const dialog = await screen.findByRole("dialog", { name: "Usar o crédito do cliente nesta conta" });
    expect(dialog).toHaveAccessibleDescription(/nenhum dinheiro entra na conta/);
    const amount = within(dialog).getByRole("textbox", { name: /Valor/ });
    await userEvent.clear(amount);
    await userEvent.type(amount, "100,01{Enter}");
    expect(await within(dialog).findByText("O valor passa do que resta do crédito.")).toBeInTheDocument();
    expect(sent).toEqual([]);

    await userEvent.clear(amount);
    await userEvent.type(amount, "60,00{Enter}");
    await waitFor(() =>
      expect(sent).toEqual([[CREDIT_ID, { title_id: TITLE_ID, version: title.version, amount: 6_000 }]]),
    );
    await waitFor(() => expect(dialog).not.toBeInTheDocument());
  });

  it("gives the money back only with the proof, sent before the return", async () => {
    vi.stubGlobal("XMLHttpRequest", XhrOverFetch);
    serveAccounts([anAccount()]);
    const uploads: string[] = [];
    server.use(
      rawHttp.get(URL_OF("/documents/duplicates"), () => HttpResponse.json({ duplicates: [], restricted_count: 0 })),
      rawHttp.post(URL_OF("/documents"), async ({ request }) => {
        uploads.push(await request.text());
        return HttpResponse.json({ data: aDocument({ id: "new", type: "comprovante", refund: true }) }, { status: 201 });
      }),
      http.post("/partner-credits/{id}/return", async ({ request, response }) => {
        sent.push(await request.json());
        return response(201).json(moved);
      }),
    );
    await open(aCredit({ can_return: true }));
    await userEvent.click(screen.getByRole("button", { name: /^Devolver o crédito/ }));
    const dialog = await screen.findByRole("dialog", { name: "Devolver o crédito ao cliente" });
    await userEvent.click(within(dialog).getByRole("combobox", { name: /Conta de onde/ }));
    await userEvent.click(await screen.findByRole("option", { name: new RegExp(anAccount().name) }));
    const submit = within(dialog).getByRole("button", { name: "Devolver dinheiro" });
    await userEvent.click(submit);
    expect(await within(dialog).findByText("A devolução não foi registrada.")).toBeInTheDocument();
    expect(sent).toEqual([]);

    await userEvent.upload(
      within(dialog).getByLabelText("Comprovante da devolução"),
      new File(["%PDF"], "devolucao.pdf", { type: "application/pdf" }),
    );
    await within(dialog).findByText("devolucao.pdf");
    await userEvent.click(submit);

    await waitFor(() => expect(sent).toHaveLength(1));
    expect(sent[0]).toMatchObject({ account_id: ACCOUNT_ID, amount: 97_000, refund_document_id: "new" });
    expect(uploads[0]).toMatch(/name="refund"\r\n\r\ntrue/);
  });

  it("returns on a proof already attached only when the person picks it, never one in use", async () => {
    serveAccounts([anAccount()]);
    const credit = aCredit({
      can_return: true,
      moves: [
        aMove({
          kind: "return",
          title_id: null,
          title_description: null,
          document_ids: ["free"],
          undone: { at: "2026-12-03T12:00:00Z", by_name: null, reason: null },
        }),
      ],
    });
    const aRefund = (id: string, name: string, used: boolean) =>
      aProof({
        id,
        refund: true,
        original_name: name,
        links: [
          {
            id: `link-${id}`,
            target: "settlement",
            title_id: credit.title_id,
            settlement_id: credit.settlement_id,
            settlement_reversed: true,
            proves_refund: used,
          },
        ],
      });
    serveDocuments(() =>
      documentsOf({
        own: [],
        settlements: [
          aSettlementBlock({
            settlement_id: credit.settlement_id ?? "",
            reversed: true,
            documents: [aRefund("free", "livre.pdf", false), aRefund("used", "usado.pdf", true), aProof({ original_name: "pagamento.pdf" })],
          }),
        ],
      }),
    );
    server.use(
      http.post("/partner-credits/{id}/return", async ({ request, response }) => {
        sent.push(await request.json());
        return response(201).json(moved);
      }),
    );
    await open(credit);
    await userEvent.click(screen.getByRole("button", { name: /^Devolver o crédito/ }));
    const dialog = await screen.findByRole("dialog", { name: "Devolver o crédito ao cliente" });
    const free = await within(dialog).findByRole("radio", { name: "livre.pdf" });
    expect(free).not.toBeChecked();
    expect(free).toHaveAccessibleDescription(/Já usado em uma devolução desfeita\./);
    expect(within(dialog).getAllByRole("radio")).toHaveLength(2);
    expect(within(dialog).getByRole("radio", { name: "Anexar outro arquivo" })).toBeChecked();

    await userEvent.click(within(dialog).getByRole("combobox", { name: /Conta de onde/ }));
    await userEvent.click(await screen.findByRole("option", { name: new RegExp(anAccount().name) }));
    await userEvent.click(free);
    expect(within(dialog).queryByLabelText("Comprovante da devolução", { selector: "input" })).not.toBeInTheDocument();
    await userEvent.click(within(dialog).getByRole("button", { name: "Devolver dinheiro" }));

    await waitFor(() => expect(sent).toHaveLength(1));
    expect(sent[0]).toMatchObject({ amount: 97_000, refund_document_id: "free" });
  });

  it("says what is left even when the returns are hidden from the reader", async () => {
    await open(aCredit({ balance: 47_000 }));
    expect(screen.getByText(/^Resta R\$\s470,00\.$/)).toBeInTheDocument();
  });

  it("lists what was used, returned and undone, and reverses a use with a reason", async () => {
    server.use(
      http.delete("/partner-credits/{id}/moves/{move_id}", async ({ params, request, response }) => {
        sent.push([params.id, params.move_id, await request.json()]);
        return response(200).json(moved);
      }),
    );
    await open(
      aCredit({
        balance: 67_000,
        moves: [
          aMove(),
          aMove({
            id: "01960000-0000-7000-8000-0000000c0006",
            kind: "return",
            title_id: null,
            title_description: null,
            undone: { at: "2026-12-03T12:00:00Z", by_name: "Maria", reason: "Conta errada." },
          }),
          aMove({
            id: "01960000-0000-7000-8000-0000000c0007",
            amount: 10_000,
            undone: { at: "2026-12-04T12:00:00Z", by_name: null, reason: null },
          }),
        ],
      }),
    );
    const used = screen.getAllByRole("link", { name: "Venda de soja" })[0].closest("li");
    expect(used).toHaveTextContent(/R\$\s300,00 usado em 01\/12\/2026 na conta a receber Venda de soja por João/);
    expect(
      screen.getByText(/R\$\s300,00 devolvido em 01\/12\/2026 por João\. Desfeito em 03\/12\/2026 por Maria\. Motivo: Conta errada\./),
    ).toBeInTheDocument();
    expect(screen.getByText(/Estornado em 04\/12\/2026\.$/)).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /^Desfazer/ })).not.toBeInTheDocument();

    await userEvent.click(screen.getByRole("button", { name: /^Estornar R\$\s300,00 usado/ }));
    const dialog = await screen.findByRole("alertdialog", { name: "Estornar o uso do crédito?" });
    expect(within(dialog).getByRole("textbox", { name: "Motivo" })).toHaveAccessibleDescription(
      "Obrigatório, pelo menos 10 caracteres.",
    );
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Motivo" }), "Usado na conta errada.");
    await userEvent.click(within(dialog).getByRole("button", { name: "Estornar" }));
    await waitFor(() => expect(sent).toEqual([[CREDIT_ID, MOVE_ID, { reason: "Usado na conta errada." }]]));
  });

  it("undoes a return, whose entry leaves the account", async () => {
    await open(aCredit({ balance: 67_000, moves: [aMove({ kind: "return", title_id: null, title_description: null })] }));
    await userEvent.click(screen.getByRole("button", { name: /^Desfazer R\$\s300,00 devolvido/ }));
    const dialog = await screen.findByRole("alertdialog", { name: "Desfazer a devolução do crédito?" });
    expect(within(dialog).getByRole("button", { name: "Desfazer" })).toBeInTheDocument();
  });

  it("undoes only for who reverses payments, and says when nothing is left", async () => {
    await open(aCredit({ balance: 0, moves: [aMove({ amount: 97_000 })] }), {
      membership: restrictedTo("title:read", "settlement:create"),
    });
    expect(screen.getByText("O crédito deste cliente já foi todo usado ou devolvido.")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /^(Desfazer|Estornar)/ })).not.toBeInTheDocument();
  });

  it("names the payment made with a credit and doesn't reverse it here", async () => {
    const title = {
      ...aTitle({ kind: "receivable" }),
      settlements: [aSettlement({ kind: "offset", account_id: null, account_name: null, offset_purpose: "credit_use" })],
    };
    serveTitle(() => title);
    renderPage(<TitlePage kind="receivable" id={TITLE_ID} />);
    expect((await screen.findAllByText("Crédito do cliente"))[0]).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /^Estornar a baixa/ })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /^Corrigir/ })).not.toBeInTheDocument();
  });
});

describe("which load a payment of a fixation's conta was for", () => {
  const STANDING = "01960000-0000-7000-8000-0000000c0010";
  const UNDONE = "01960000-0000-7000-8000-0000000c0011";
  const loads = [
    { sale_id: STANDING, sold_on: "2026-11-05", quantity: 6_000_000, value: 1_250_000, undone: false },
    { sale_id: UNDONE, sold_on: "2026-11-06", quantity: 6_000_000, value: 1_250_000, undone: true },
  ];

  function Loads({ again = false }: { again?: boolean }) {
    return (
      <ReverseSettlementDialog
        settlement={paid}
        receivable
        again={again}
        loads={loads}
        open
        onOpenChange={() => undefined}
        undone={false}
        onReversed={() => undefined}
        onRefresh={() => undefined}
      />
    );
  }

  it("asks for the load with nothing chosen, by keyboard, and sends it", async () => {
    renderPage(<Loads />);
    const dialog = await screen.findByRole("alertdialog");
    const group = within(dialog).getByRole("radiogroup", { name: "De qual carga é este valor?" });
    for (const radio of within(group).getAllByRole("radio")) expect(radio).not.toBeChecked();
    expect(within(dialog).getByRole("button", { name: "Estornar baixa" })).toBeDisabled();

    const undone = within(group).getByRole("radio", { name: /^Carga de 06\/11\/2026, 100,00\ssc, R\$\s12\.500,00$/ });
    expect(undone).toHaveAccessibleDescription(/Saída desfeita/);
    undone.focus();
    await userEvent.keyboard(" ");
    await giveReason();
    await confirm(dialog);
    await waitFor(() => expect(sent).toEqual([expect.objectContaining({ to_correct: false, load_sale_id: UNDONE })]));
  });

  it("isn't asked when another payment comes next", async () => {
    renderPage(<Loads again />);
    await screen.findByRole("alertdialog");
    expect(screen.queryByRole("radiogroup", { name: "De qual carga é este valor?" })).not.toBeInTheDocument();
  });
});

it("names what was taken off a contract's advance and doesn't reverse it on the title", async () => {
  const title = {
    ...aTitle({ kind: "payable" }),
    settlements: [aSettlement({ kind: "offset", account_id: null, account_name: null, offset_purpose: "contract_advance" })],
  };
  serveTitle(() => title);
  renderPage(<TitlePage kind="payable" id={TITLE_ID} />);
  expect((await screen.findAllByText("Abatido do adiantamento"))[0]).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: /^Estornar a baixa/ })).not.toBeInTheDocument();
  expect(screen.queryByRole("button", { name: /^Corrigir/ })).not.toBeInTheDocument();
});
