import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { Toaster } from "sonner";
import { beforeEach, describe, expect, it, vi } from "vitest";

import type { Invoice } from "@/lib/records/invoices";
import { aCompany, anInvoice, anInvoicePreview, anIssue, errorBody, pageOf } from "@/test/factories";
import { setViewportWidth } from "@/test/match-media";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, setLocation } from "@/test/navigation";
import { renderInCompany, restrictedTo } from "@/test/render";

import { OperationInvoices, type OperationInvoicesSale } from "./operation-invoices";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const SALE_ID = "01960000-0000-7000-8000-0000000000e9";
const ATTACH = { name: "Anexar nota" };

const pricedSale: OperationInvoicesSale = {
  priced: true,
  buyerId: "b1",
  buyerName: "Empresa B",
  ticketId: null,
  productName: "Milho",
  quantityText: "450,00 sc",
  fromTicket: false,
};

function listInvoices(pages: Invoice[][], seen: URLSearchParams[] = []) {
  const answers = [...pages];
  server.use(
    http.get("/invoices", ({ request, response }) => {
      seen.push(new URL(request.url).searchParams);
      const page = answers.length > 1 ? answers.shift() : answers[0];
      return response(200).json(pageOf(page ?? []));
    }),
  );
  return seen;
}

const RECIPIENTS = [
  { id: "n", unit_name: "Filial Norte", document: "11222333000262", missing: [] },
  { id: "m", unit_name: null, document: "11222333000181", missing: [] },
];

function listRecipients(count: number) {
  const documents = RECIPIENTS.slice(0, count);
  const asked: string[] = [];
  server.use(
    http.get("/invoices/issue/recipients", ({ request, response }) => {
      asked.push(new URL(request.url).searchParams.get("sale_id") ?? "");
      return response(200).json({ data: { documents } });
    }),
  );
  return asked;
}

function renderSale(sale: OperationInvoicesSale = pricedSale, options = {}) {
  return renderInCompany(
    <>
      <OperationInvoices
        operation="sale"
        operationId={SALE_ID}
        sale={sale}
        onSaleOutdated={vi.fn()}
      />
      <Toaster />
    </>,
    options,
  );
}

describe("OperationInvoices on a sale", () => {
  beforeEach(() => {
    resetNavigation();
    listRecipients(1);
  });

  it("asks for every note of the sale and lists them with their situation", async () => {
    const seen = listInvoices([[anInvoice()]]);
    renderSale();

    const section = screen.getByRole("region", { name: "Notas fiscais" });
    const table = await within(section).findByRole("table", { name: "Notas fiscais desta venda" });
    expect(within(table).getByRole("link", { name: "12" })).toHaveAttribute(
      "href",
      "/fiscal/notas/01960000-0000-7000-8000-0000000000d9",
    );
    expect(within(table).getByText("Autorizada")).toBeInTheDocument();
    expect(within(table).getByText("Homologação")).toBeInTheDocument();
    expect(within(table).getByText("R$ 78.000,00")).toBeInTheDocument();
    expect(seen[0]?.get("operation")).toBe("sale");
    expect(seen[0]?.get("operation_id")).toBe(SALE_ID);
    expect(seen[0]?.has("direction")).toBe(false);
    expect(screen.queryByRole("button", { name: "Emitir nota fiscal" })).not.toBeInTheDocument();
  });

  it("offers the DANFE of an authorized note in the row menu", async () => {
    listInvoices([[anInvoice()]]);
    renderSale();

    await userEvent.click(await screen.findByRole("button", { name: "Ações da nota 12" }));

    expect(screen.getByRole("menuitem", { name: "Ver nota" })).toBeInTheDocument();
    expect(screen.getByRole("menuitem", { name: "Baixar DANFE (PDF)" })).toBeInTheDocument();
  });

  it("invites to issue the first note of a priced sale, or to attach one, coming back here", async () => {
    setLocation(`/comercial/vendas/${SALE_ID}`);
    listInvoices([[]]);
    renderSale();

    expect(await screen.findByText("Esta venda ainda não tem nota fiscal.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Emitir nota fiscal" })).toBeEnabled();
    expect(screen.getByRole("link", ATTACH)).toHaveAttribute(
      "href",
      `/fiscal/notas/anexar?operacao=sale&operacao_id=${SALE_ID}&retorno=%2Fcomercial%2Fvendas%2F${SALE_ID}`,
    );
  });

  it("still attaches a note to a sale that already has one issued here", async () => {
    listInvoices([[anInvoice()]]);
    renderSale();

    expect(await screen.findByRole("link", ATTACH)).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Emitir nota fiscal" })).not.toBeInTheDocument();
  });

  it("only says that there is no note to a member who can't issue or attach", async () => {
    listInvoices([[]]);
    renderSale(pricedSale, { membership: restrictedTo("invoice:read") });

    expect(await screen.findByText("Esta venda ainda não tem nota fiscal.")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Emitir nota fiscal" })).not.toBeInTheDocument();
    expect(screen.queryByRole("link", ATTACH)).not.toBeInTheDocument();
  });

  it("keeps the button disabled with its reason for a sale that is not priced, which can receive a note already", async () => {
    listInvoices([[]]);
    renderSale({ ...pricedSale, priced: false });

    const button = await screen.findByRole("button", { name: "Emitir nota fiscal" });
    expect(button).toBeDisabled();
    expect(button).toHaveAccessibleDescription("A nota só é emitida para uma venda precificada.");
    expect(screen.getByRole("link", ATTACH)).toBeInTheDocument();
  });

  it("points to the rejected note instead of offering a new one", async () => {
    listInvoices([[anInvoice({ issue: anIssue({ status: "rejected" }) })]]);
    renderSale();

    expect(
      await screen.findByText(
        "A nota 12 foi rejeitada pela SEFAZ. Corrija o que ela apontou e reenvie a mesma nota.",
      ),
    ).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Abrir a nota" })).toHaveAttribute(
      "href",
      "/fiscal/notas/01960000-0000-7000-8000-0000000000d9",
    );
    expect(screen.queryByRole("button", { name: "Emitir nota fiscal" })).not.toBeInTheDocument();
  });

  it("doesn't pull the focus to the CNPJs from who already went on to the additional text", async () => {
    const rejected = anInvoice({ recipient_document: "11222333000181", issue: anIssue({ status: "rejected" }) });
    listInvoices([[rejected]]);
    listRecipients(2);
    const { queryClient } = renderSale();
    const elsewhere = await screen.findByRole("button", { name: "Emitir para outro CNPJ" });
    await waitFor(() => expect(queryClient.isFetching()).toBe(0));
    let release = () => {};
    const held = new Promise<void>((resolve) => (release = resolve));
    server.use(
      http.get("/invoices/issue/recipients", async ({ response }) => {
        await held;
        return response(200).json({ data: { documents: RECIPIENTS } });
      }),
    );
    await userEvent.click(elsewhere);
    const dialog = await screen.findByRole("dialog", { name: "Emitir nota fiscal" });
    const text = within(dialog).getByRole("textbox", { name: /^Informações adicionais/ });
    await userEvent.type(text, "Placa");
    release();
    await waitFor(() => expect(queryClient.isFetching()).toBe(0));
    expect(await within(dialog).findByRole("radio", { name: "Filial Norte" })).toBeInTheDocument();
    expect(text).toHaveFocus();
  });

  it("issues to another CNPJ of the buyer after a rejection, choosing first, and then drops the notice", async () => {
    const rejected = anInvoice({ recipient_document: "11222333000181", issue: anIssue({ status: "rejected" }) });
    const issued = anInvoice({ id: "01960000-0000-7000-8000-0000000000db", number: "13" });
    const sent: unknown[] = [];
    let notes = [rejected];
    const asked = listRecipients(2);
    server.use(
      http.get("/invoices", ({ response }) => response(200).json(pageOf(notes))),
      http.post("/invoices/issue", async ({ request, response }) => {
        sent.push(await request.json());
        notes = [issued, rejected];
        return response(201).json({ data: issued });
      }),
    );
    const { queryClient } = renderSale();

    const elsewhere = await screen.findByRole("button", { name: "Emitir para outro CNPJ" });
    expect(asked[0]).toBe(SALE_ID);
    expect(screen.queryByRole("button", { name: "Emitir nota fiscal" })).not.toBeInTheDocument();
    await userEvent.click(elsewhere);
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(elsewhere).toHaveFocus());
    await waitFor(() => expect(queryClient.isFetching()).toBe(0));

    const choose = "Escolha o CNPJ do comprador para esta nota.";
    let release = () => {};
    const held = new Promise<void>((resolve) => (release = resolve));
    server.use(
      http.get("/invoices/issue/recipients", async ({ response }) => {
        await held;
        return response(200).json({ data: { documents: RECIPIENTS } });
      }),
    );
    await userEvent.click(elsewhere);
    const dialog = await screen.findByRole("dialog", { name: "Emitir nota fiscal" });
    expect(dialog).toHaveFocus();
    expect(within(dialog).queryByText(choose)).not.toBeInTheDocument();
    release();
    expect(await within(dialog).findByText(choose)).toHaveAttribute("aria-live", "polite");
    const north = within(dialog).getByRole("radio", { name: "Filial Norte" });
    await waitFor(() => expect(north).toHaveFocus());
    expect(north).toHaveAccessibleDescription("11.222.333/0002-62");
    const refused = within(dialog).getByRole("radio", { name: "Sem nome" });
    expect(refused).toHaveAccessibleDescription("11.222.333/0001-81 · CNPJ da nota rejeitada");
    expect(refused).toBeEnabled();
    await userEvent.click(north);
    expect(sent).toEqual([]);
    await userEvent.click(within(dialog).getByRole("button", { name: "Emitir nota" }));

    await waitFor(() => expect(screen.getByRole("heading", { name: "Notas fiscais" })).toHaveFocus());
    expect(sent).toEqual([{ sale_id: SALE_ID, recipient_document_id: "n", additional_info: null }]);
    expect(screen.getByText("Rejeitada")).toBeInTheDocument();
    expect(screen.queryByText(/foi rejeitada pela SEFAZ/)).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Emitir para outro CNPJ" })).not.toBeInTheDocument();
  });

  it.each([
    ["a buyer with one CNPJ", 1, pricedSale, {}, 1],
    ["a sale that is not priced", 2, { ...pricedSale, priced: false }, {}, 0],
    ["who can't issue", 2, pricedSale, { membership: restrictedTo("invoice:read") }, 0],
  ])("does not offer another CNPJ for %s", async (_case, count, sale, options, reads) => {
    const asked = listRecipients(count);
    listInvoices([[anInvoice({ issue: anIssue({ status: "rejected" }) })]]);
    const { queryClient } = renderSale(sale, options);

    expect(await screen.findByRole("link", { name: "Abrir a nota" })).toBeInTheDocument();
    await waitFor(() => expect(queryClient.isFetching()).toBe(0));
    expect(asked).toHaveLength(reads);
    expect(screen.queryByRole("button", { name: "Emitir para outro CNPJ" })).not.toBeInTheDocument();
  });

  it("does not blame SEFAZ for a note that was not sent because its sale changed", async () => {
    listInvoices([
      [
        anInvoice({
          issue: anIssue({
            status: "rejected",
            answers: [
              {
                step: "transmission",
                result: "rejected",
                code: "sale_changed",
                message: "A venda mudou antes do envio, e a nota não foi enviada à SEFAZ.",
                reference: null,
                answered_at: "2026-12-28T14:31:07Z",
              },
            ],
          }),
        }),
      ],
    ]);
    renderSale();

    expect(await screen.findByText(/^A venda mudou antes do envio, e a nota 12 não foi enviada à SEFAZ\./)).toBeInTheDocument();
    expect(screen.queryByText(/foi rejeitada pela SEFAZ/)).not.toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Abrir a nota" })).toBeInTheDocument();
  });

  it("offers a new note when every note was denied or canceled", async () => {
    listInvoices([[anInvoice({ issue: anIssue({ status: "canceled" }) })]]);
    renderSale();

    expect(await screen.findByRole("button", { name: "Emitir nota fiscal" })).toBeEnabled();
  });

  it("follows a note in processing and says when SEFAZ answers", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    try {
      listInvoices([
        [anInvoice({ issue: anIssue({ status: "processing", answers: [] }) })],
        [anInvoice()],
      ]);
      renderSale();

      expect(await screen.findByText("Processando")).toBeInTheDocument();
      await vi.advanceTimersByTimeAsync(3_100);

      expect(await screen.findByText("Situação da nota 12: Autorizada.")).toHaveAttribute("role", "status");
    } finally {
      vi.useRealTimers();
    }
  });

  it("shows only the buttons to a member who may issue but not read notes", async () => {
    const seen = listInvoices([[anInvoice()]]);
    renderSale(pricedSale, { membership: restrictedTo("invoice:create") });

    expect(await screen.findByRole("button", { name: "Emitir nota fiscal" })).toBeEnabled();
    expect(screen.getByRole("link", ATTACH)).toBeInTheDocument();
    expect(screen.queryByRole("table")).not.toBeInTheDocument();
    expect(seen).toHaveLength(0);
  });

  it("is not drawn without invoice:read or invoice:create", () => {
    renderSale(pricedSale, { membership: restrictedTo("sale:read") });

    expect(screen.queryByRole("region", { name: "Notas fiscais" })).not.toBeInTheDocument();
  });

  it("shows the API's message and a retry when the notes do not load", async () => {
    server.use(
      http.get("/invoices", ({ response }) =>
        response(502).json(errorBody("gateway_error", "Não foi possível ler as vendas.")),
      ),
    );
    renderSale();

    expect(await screen.findByText("Não foi possível ler as vendas.", {}, { timeout: 5_000 })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Tentar de novo" })).toBeInTheDocument();
  });
});

describe("OperationInvoices on a sale with a note issued outside the system", () => {
  const outside = (overrides: Partial<Invoice> = {}) =>
    anInvoice({
      id: "01960000-0000-7000-8000-0000000000da",
      number: "1203",
      direction: "received",
      issue: null,
      ...overrides,
    });
  const ISSUE = { name: "Emitir nota fiscal" };

  beforeEach(() => resetNavigation());

  it("lists it with who issued it, and issuing another is no longer the main action", async () => {
    listInvoices([[outside()]]);
    renderSale({ ...pricedSale, primary: true });

    const table = await screen.findByRole("table", { name: "Notas fiscais desta venda" });
    expect(within(table).getByRole("link", { name: "1203" })).toHaveAttribute(
      "href",
      "/fiscal/notas/01960000-0000-7000-8000-0000000000da",
    );
    expect(within(table).getByText("Emitida fora do sistema")).toBeInTheDocument();
    expect(within(table).getByText("Cerealista Boa Safra")).toBeInTheDocument();
    expect(screen.queryByText("Esta venda ainda não tem nota fiscal.")).not.toBeInTheDocument();
    expect(screen.getByRole("button", ISSUE)).toHaveAttribute("data-variant", "outline");
  });

  it("says the same on a phone", async () => {
    setViewportWidth(320);
    listInvoices([[outside()]]);
    renderSale();

    const list = await screen.findByRole("list", { name: "Notas fiscais desta venda" });
    expect(within(list).getByRole("link", { name: "Nota 1203" })).toBeInTheDocument();
    expect(within(list).getByText("Emitida fora do sistema")).toBeInTheDocument();
    expect(within(list).getByText("Cerealista Boa Safra")).toBeInTheDocument();
  });

  it("asks before issuing another, and Voltar changes nothing", async () => {
    listInvoices([[outside()]]);
    renderSale();

    const issue = await screen.findByRole("button", ISSUE);
    await userEvent.click(issue);
    const question = await screen.findByRole("alertdialog", { name: "Emitir outra nota para esta venda?" });
    expect(question).toHaveTextContent(
      "Esta venda já tem a nota 1203, emitida fora do sistema por Cerealista Boa Safra. Se emitir outra, a venda fica com duas notas. Se a nota 1203 foi cancelada na SEFAZ, remova-a antes, na página dela.",
    );
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();

    await userEvent.click(within(question).getByRole("button", { name: "Voltar" }));
    await waitFor(() => expect(issue).toHaveFocus());
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });

  it("tells who can't remove notes to ask for it", async () => {
    listInvoices([[outside()]]);
    renderSale(pricedSale, { membership: restrictedTo("invoice:read", "invoice:create") });

    await userEvent.click(await screen.findByRole("button", ISSUE));
    const question = await screen.findByRole("alertdialog");
    expect(question).toHaveTextContent(
      "Se a nota 1203 foi cancelada na SEFAZ, peça a quem pode remover notas que a remova antes.",
    );
    expect(question).not.toHaveTextContent("na página dela");
  });

  it("sends the yes with the plates and with the note", async () => {
    const sent: unknown[] = [];
    server.use(
      http.post("/invoices/issue/preview", async ({ request, response }) => {
        sent.push(await request.json());
        return response(200).json({ data: anInvoicePreview() });
      }),
      http.post("/invoices/issue", async ({ request, response }) => {
        sent.push(await request.json());
        return response(201).json({ data: anInvoice() });
      }),
    );
    listInvoices([[outside()]]);
    renderSale({ ...pricedSale, fromTicket: true });

    await userEvent.click(await screen.findByRole("button", ISSUE));
    await userEvent.click(await screen.findByRole("button", { name: "Emitir outra nota" }));
    const submit = within(await screen.findByRole("dialog", ISSUE)).getByRole("button", { name: "Emitir nota" });
    await waitFor(() => expect(submit).toBeEnabled());
    await userEvent.click(submit);

    await waitFor(() =>
      expect(sent).toEqual([
        { sale_id: SALE_ID, confirm_second_note: true },
        { sale_id: SALE_ID, additional_info: null, confirm_second_note: true },
      ]),
    );
  });

  it("opens the window to issue after the yes, and closing it goes back to the button", async () => {
    server.use(
      http.post("/invoices/issue/preview", ({ response }) => response(200).json({ data: anInvoicePreview() })),
    );
    listInvoices([[outside()]]);
    renderSale();

    const issue = await screen.findByRole("button", ISSUE);
    await userEvent.click(issue);
    await userEvent.click(await screen.findByRole("button", { name: "Emitir outra nota" }));
    expect(await screen.findByRole("dialog", { name: "Emitir nota fiscal" })).toBeInTheDocument();
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();

    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(issue).toHaveFocus());
  });

  it("names every note when there are several", async () => {
    listInvoices([[outside(), outside({ id: "01960000-0000-7000-8000-0000000000db", number: "1204" })]]);
    renderSale();

    await userEvent.click(await screen.findByRole("button", ISSUE));
    expect(await screen.findByRole("alertdialog")).toHaveTextContent(
      "Esta venda já tem as notas 1203 e 1204, emitidas fora do sistema. Se emitir outra, a venda fica com mais uma nota. Se alguma delas foi cancelada na SEFAZ, remova-a antes, na página dela.",
    );
  });
});

describe("OperationInvoices on a purchase, a purchase of supplies, and a freight", () => {
  beforeEach(() => resetNavigation());

  it("lists the received notes with who issued them", async () => {
    const seen = listInvoices([
      [anInvoice({ direction: "received", issue: null, issuer_name: "Ana Pereira", operation: "purchase" })],
    ]);
    renderInCompany(<OperationInvoices operation="purchase" operationId="p1" />);

    const table = await screen.findByRole("table", { name: "Notas fiscais desta compra" });
    expect(within(table).getByText("Ana Pereira")).toBeInTheDocument();
    expect(seen[0]?.get("direction")).toBe("received");
  });

  it("shows no nameless dash on a phone, where the situation has no heading", async () => {
    setViewportWidth(390);
    listInvoices([
      [anInvoice({ direction: "received", issue: null, issuer_name: "Ana Pereira", operation: "purchase" })],
    ]);
    renderInCompany(<OperationInvoices operation="purchase" operationId="p1" />);

    const list = await screen.findByRole("list", { name: "Notas fiscais desta compra" });
    expect(within(list).getByText("Ana Pereira")).toBeInTheDocument();
    expect(list).not.toHaveTextContent("—");
  });

  it("says plainly that no note was attached and links to attaching one, coming back here", async () => {
    setLocation("/comercial/compras/p1");
    listInvoices([[]]);
    renderInCompany(<OperationInvoices operation="purchase" operationId="p1" />);

    expect(await screen.findByText("Nenhuma nota anexada a esta compra.")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Anexar nota" })).toHaveAttribute(
      "href",
      "/fiscal/notas/anexar?operacao=purchase&operacao_id=p1&retorno=%2Fcomercial%2Fcompras%2Fp1",
    );
  });

  it("says what the screen knows in place of the empty text, or nothing while it is still reading", async () => {
    listInvoices([[]]);
    const known = renderInCompany(
      <OperationInvoices operation="purchase" operationId="p1" empty="A nota está na conta a pagar desta compra." />,
    );
    expect(await screen.findByText("A nota está na conta a pagar desta compra.")).toBeInTheDocument();
    expect(screen.queryByText("Nenhuma nota anexada a esta compra.")).not.toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Anexar nota" })).toBeInTheDocument();
    known.unmount();

    const { queryClient } = renderInCompany(<OperationInvoices operation="purchase" operationId="p1" empty={null} />);
    await waitFor(() => expect(queryClient.isFetching()).toBe(0));
    expect(screen.getByRole("link", { name: "Anexar nota" })).toBeInTheDocument();
    expect(screen.queryByText("Nenhuma nota anexada a esta compra.")).not.toBeInTheDocument();
  });

  it("waits for the note the purchase was registered from, never says that there is none, and tells when it arrives", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    try {
      const note = anInvoice({ direction: "received", issue: null, number: "4821", operation: "purchase" });
      listInvoices([[], [note]]);
      renderInCompany(
        <OperationInvoices operation="purchase" operationId="p1" expected={{ invoice_id: note.id, number: "4821" }} />,
      );

      expect(await screen.findByText("Ligando a nota 4821…")).toHaveAttribute("role", "status");
      expect(screen.queryByText("Nenhuma nota anexada a esta compra.")).not.toBeInTheDocument();
      expect(screen.queryByText("Nota ligada à compra.")).not.toBeInTheDocument();
      await vi.advanceTimersByTimeAsync(3_100);

      expect(await screen.findByText("Nota ligada à compra.")).toHaveAttribute("role", "status");
      expect(screen.getByRole("table", { name: "Notas fiscais desta compra" })).toBeInTheDocument();
      expect(screen.queryByText("Ligando a nota 4821…")).not.toBeInTheDocument();
    } finally {
      vi.useRealTimers();
    }
  });

  it("stops asking after 40 tries, says that the note didn't show up, and leads to it", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    try {
      const seen = listInvoices([[]]);
      renderInCompany(
        <OperationInvoices operation="purchase" operationId="p1" expected={{ invoice_id: "n1", number: "4821" }} />,
      );

      await screen.findByText("Ligando a nota 4821…");
      for (let step = 1; step <= 42; step += 1) {
        await vi.advanceTimersByTimeAsync(3_000);
        await waitFor(() => expect(seen.length).toBeGreaterThanOrEqual(Math.min(step + 1, 41)));
      }

      expect(await screen.findByText("A nota 4821 ainda não apareceu aqui.")).toHaveAttribute("role", "status");
      expect(screen.queryByText("Nenhuma nota anexada a esta compra.")).not.toBeInTheDocument();
      expect(screen.getByRole("link", { name: "Abrir a nota" })).toHaveAttribute("href", "/fiscal/notas/n1");
      const settled = seen.length;
      await userEvent.click(screen.getByRole("button", { name: "Atualizar" }));
      await waitFor(() => expect(seen.length).toBeGreaterThan(settled));
      expect(await screen.findByText("Ligando a nota 4821…")).toBeInTheDocument();
    } finally {
      vi.useRealTimers();
    }
  }, 60_000);

  it("names the freight in its empty text and hides the button without invoice:create", async () => {
    listInvoices([[]]);
    renderInCompany(<OperationInvoices operation="freight" operationId="f1" />, {
      company: aCompany(),
      membership: restrictedTo("invoice:read"),
    });

    expect(await screen.findByText("Nenhuma nota anexada a este frete.")).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Anexar nota" })).not.toBeInTheDocument();
  });
});
