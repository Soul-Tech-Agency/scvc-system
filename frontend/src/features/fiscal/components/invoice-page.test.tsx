import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { anInvoice, anInvoicePreview, anIssue, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import { aSale } from "../test/factories";
import { renderPage } from "../test/helpers";
import { InvoicePage } from "./invoice-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

type Invoice = ReturnType<typeof anInvoice>;
type Answer = Invoice["issue"] extends infer T ? (T extends { answers: (infer A)[] } ? A : never) : never;

const ID = "01960000-0000-7000-8000-0000000000d9";

const sent: Answer = {
  step: "transmission",
  result: "processing",
  code: "103",
  message: "Lote recebido com sucesso",
  reference: "351000000000001",
  answered_at: "2026-10-14T14:31:07Z",
};
const authorizedAnswer: Answer = {
  step: "query",
  result: "authorized",
  code: "100",
  message: "Autorizado o uso da NF-e",
  reference: "135260000123",
  answered_at: "2026-10-14T14:31:09Z",
};
const rejectedAnswer: Answer = {
  step: "transmission",
  result: "rejected",
  code: "539",
  message: "Duplicidade de NF-e, com diferença na chave de acesso",
  reference: null,
  answered_at: "2026-10-14T14:31:09Z",
};

const authorized = anInvoice({ id: ID, issue: anIssue({ answers: [sent, authorizedAnswer] }) });
const rejected = anInvoice({
  id: ID,
  issue: anIssue({ status: "rejected", environment: "production", answers: [rejectedAnswer] }),
});
const received = anInvoice({
  id: ID,
  direction: "received",
  number: "4821",
  series: null,
  issuer_name: "Agro Insumos Ltda",
  issuer_document: "98765432000110",
  recipient_name: null,
  recipient_document: null,
  operation: null,
  operation_id: null,
  issue: null,
  files: [
    { kind: "received_xml", content_type: "application/xml", size: 12_000 },
    { kind: "received_pdf", content_type: "application/pdf", size: 310_000 },
  ],
});

function serveRecipients(count: number) {
  const documents = [
    { id: "s", unit_name: "Filial Sul", document: "11222333000424", missing: [] },
    { id: "n", unit_name: "Filial Norte", document: "11222333000262", missing: [] },
  ].slice(0, count);
  server.use(
    http.get("/invoices/issue/recipients", ({ response }) => response(200).json({ data: { documents } })),
  );
}

function serveInvoice(...sequence: Invoice[]) {
  let index = 0;
  server.use(
    http.get("/invoices/{id}", ({ response }) => {
      const current = sequence[Math.min(index, sequence.length - 1)];
      index += 1;
      return response(200).json({ data: current });
    }),
    http.get("/invoices", ({ response }) => response(200).json({ data: [], meta: { page: 1, per_page: 20, total: 0 } })),
  );
  return {
    replace: (...next: Invoice[]) => {
      sequence.splice(0, sequence.length, ...next);
      index = 0;
    },
  };
}

beforeEach(() => resetNavigation());

describe("InvoicePage", () => {
  it("shows ForbiddenState without invoice:read", () => {
    renderPage(<InvoicePage id={ID} />, { membership: restrictedTo("sale:read") });

    expect(screen.getByRole("heading", { name: "Sem permissão para ver esta página" })).toBeInTheDocument();
  });

  it("shows the not-found state", async () => {
    server.use(
      http.get("/invoices/{id}", ({ response }) =>
        response(404).json(errorBody("not_found", "Registro não encontrado.")),
      ),
    );
    renderPage(<InvoicePage id={ID} />);

    expect(await screen.findByRole("heading", { name: "Registro não encontrado" })).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Voltar para notas" })).toHaveAttribute("href", "/fiscal/notas");
  });

  it("shows an authorized note sent to homologation", async () => {
    serveInvoice(authorized);
    renderPage(<InvoicePage id={ID} />, {
      membership: restrictedTo("invoice:read", "tax_rule:read", "sale:read", "change_record:read"),
    });

    expect(await screen.findByRole("heading", { level: 1, name: "Nota 12" })).toBeInTheDocument();
    expect(screen.getByText("Série 1 · Empresa B · 14/10/2026")).toBeInTheDocument();
    const status = screen.getByRole("region", { name: "Situação: Autorizada" });
    expect(status).toHaveTextContent("A SEFAZ autorizou a nota em 14/10/2026 11:31. Protocolo 135260000123.");
    expect(within(status).getByRole("button", { name: "Baixar DANFE (PDF)" })).toBeInTheDocument();
    expect(within(status).getByRole("button", { name: "Baixar XML" })).toBeInTheDocument();
    expect(screen.getByText("Nota de teste: foi emitida em homologação e não tem valor fiscal.")).toBeInTheDocument();
    expect(screen.getByText("3526 1011 2223 3300 0181 5500 1000 0000 1210 0000 0120")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Copiar chave de acesso" })).toBeInTheDocument();
    expect(screen.getByText("NF-e (modelo 55)")).toBeInTheDocument();
    expect(screen.getByText("12 · série 1")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Venda de milho a produtor rural" })).toHaveAttribute(
      "href",
      "/fiscal/regras/01960000-0000-7000-8000-0000000000a9",
    );
    const answers = screen.getByRole("table", { name: "Respostas da SEFAZ" });
    const rows = within(answers).getAllByRole("row");
    expect(rows[1]).toHaveTextContent("14/10/2026 11:31:07");
    expect(rows[1]).toHaveTextContent("Envio");
    expect(rows[1]).toHaveTextContent("Processando");
    expect(rows[2]).toHaveTextContent("Consulta");
    expect(rows[2]).toHaveTextContent("Autorizado o uso da NF-e");
    expect(screen.getByText("XML da nota autorizada")).toBeInTheDocument();
    expect(
      screen.getByText("A lei pede que a empresa guarde o XML de cada nota por 5 anos. Baixe e guarde os arquivos."),
    ).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ver o histórico desta nota" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Cancelar nota" })).toBeNull();
  });

  it("says a rejected note keeps its number and where to fix it", async () => {
    serveInvoice(rejected);
    server.use(
      http.get("/sales/{id}", ({ response }) =>
        response(200).json({ data: aSale({ buyer_id: "p1" }) }),
      ),
    );
    renderPage(<InvoicePage id={ID} />);

    const status = await screen.findByRole("region", { name: "Situação: Rejeitada" });
    expect(status).toHaveTextContent(
      "A SEFAZ recusou a nota: 539 · Duplicidade de NF-e, com diferença na chave de acesso.",
    );
    expect(status).toHaveTextContent(
      "O número 12 continua reservado para esta nota. Corrija o que a SEFAZ apontou e reenvie.",
    );
    expect(await within(status).findByRole("link", { name: "Cadastro do cliente" })).toHaveAttribute(
      "href",
      "/parceiros/p1",
    );
    expect(within(status).getByRole("link", { name: "Regras fiscais" })).toBeInTheDocument();
    expect(within(status).getByRole("link", { name: "Dados fiscais dos produtos" })).toBeInTheDocument();
    expect(within(status).getByRole("link", { name: "Perfil fiscal" })).toBeInTheDocument();
    expect(screen.getByText("Os arquivos ficam disponíveis quando a SEFAZ autorizar a nota.")).toBeInTheDocument();
  });

  it("says a note stopped by a change of its sale was never sent, and where to check it", async () => {
    const message =
      "A venda mudou antes do envio, e a nota não foi enviada à SEFAZ. Confira a venda e envie a nota de novo.";
    const unsent = anInvoice({
      id: ID,
      issue: anIssue({ status: "rejected", answers: [{ ...rejectedAnswer, code: "sale_changed", message }] }),
    });
    serveInvoice(unsent);
    server.use(
      http.get("/sales/{id}", ({ response }) => response(200).json({ data: aSale({ buyer_id: "p1" }) })),
      http.post("/invoices/{id}/retry", ({ response }) => response(200).json({ data: unsent })),
    );
    renderPage(<InvoicePage id={ID} />);

    const status = await screen.findByRole("region", { name: "Situação: Rejeitada" });
    expect(status).toHaveTextContent(
      "A venda mudou antes do envio, e a nota 12 não foi enviada à SEFAZ. Confira a venda e envie a nota de novo: o número continua reservado para ela.",
    );
    expect(within(status).getByRole("link", { name: "Ver a venda" })).toBeInTheDocument();
    expect(screen.queryByText(/A SEFAZ recusou|o que a SEFAZ apontou|sale_changed/)).not.toBeInTheDocument();
    expect(screen.queryByRole("heading", { name: "Respostas da SEFAZ" })).not.toBeInTheDocument();
    await userEvent.click(within(status).getByRole("button", { name: "Reenviar nota" }));
    expect(await screen.findByText("A venda mudou de novo, e a nota não foi enviada.")).toBeInTheDocument();
  });

  it("says to which CNPJ a rejected note of a branch goes again, the corrected one", async () => {
    const removed = "O CNPJ desta nota mudou no cadastro do cliente. Emita uma nota nova e escolha o CNPJ.";
    let gone = false;
    serveRecipients(2);
    serveInvoice({ ...rejected, recipient_document: "11222333000343", recipient_unit_name: "Filial Sul" });
    server.use(
      http.post("/invoices/{id}/retry/preview", ({ response }) =>
        gone
          ? response(422).json(errorBody("recipient_document_removed", removed))
          : response(200).json({
              data: anInvoicePreview({
                operation: "retry",
                recipient_document: { id: "s", unit_name: "Filial Sul", document: "11222333000424" },
              }),
            }),
      ),
      http.post("/invoices/{id}/retry", ({ response }) => {
        gone = true;
        return response(422).json(errorBody("recipient_document_removed", removed));
      }),
    );
    renderPage(<InvoicePage id={ID} />);

    const status = await screen.findByRole("region", { name: "Situação: Rejeitada" });
    expect(await within(status).findByText("Para: Filial Sul · 11.222.333/0004-24")).toBeInTheDocument();
    expect(within(status).queryByText(/O reenvio vai para outro CNPJ/)).not.toBeInTheDocument();

    await userEvent.click(within(status).getByRole("button", { name: "Reenviar nota" }));
    expect(await within(status).findByText(removed)).toBeInTheDocument();
    await waitFor(() => expect(within(status).queryByText(/^Para: /)).not.toBeInTheDocument());
  });

  it("says that the note goes to another CNPJ when its branch was removed and only one is left", async () => {
    serveRecipients(1);
    serveInvoice({ ...rejected, recipient_document: "11222333000262", recipient_unit_name: "Filial Norte" });
    server.use(
      http.post("/invoices/{id}/retry/preview", ({ response }) =>
        response(200).json({
          data: anInvoicePreview({
            operation: "retry",
            recipient_document: { id: "s", unit_name: "Filial Sul", document: "11222333000424" },
          }),
        }),
      ),
    );
    renderPage(<InvoicePage id={ID} />);

    const status = await screen.findByRole("region", { name: "Situação: Rejeitada" });
    expect(await within(status).findByText("Para: Filial Sul · 11.222.333/0004-24")).toBeInTheDocument();
    expect(
      within(status).getByText("A nota rejeitada era para Filial Norte. O reenvio vai para outro CNPJ do cliente."),
    ).toBeInTheDocument();
  });

  it.each([
    ["without branches", null],
    ["with one CNPJ, which has a unit name", "Filial Sul"],
  ])("asks nothing about the CNPJ of a rejected note to a buyer %s", async (_case, recipient_unit_name) => {
    let previews = 0;
    serveRecipients(1);
    serveInvoice({ ...rejected, recipient_document: "11222333000424", recipient_unit_name });
    server.use(
      http.post("/invoices/{id}/retry/preview", ({ response }) => {
        previews += 1;
        return response(200).json({ data: anInvoicePreview() });
      }),
    );
    const { queryClient } = renderPage(<InvoicePage id={ID} />);

    const status = await screen.findByRole("region", { name: "Situação: Rejeitada" });
    await within(status).findByRole("button", { name: "Reenviar nota" });
    await waitFor(() => expect(queryClient.isFetching()).toBe(0));
    expect(within(status).queryByText(/^Para: /)).not.toBeInTheDocument();
    expect(previews).toBe(0);
  });

  it("sends a rejected note again and follows it", async () => {
    const success = vi.spyOn(notify, "success");
    const processing = anInvoice({ id: ID, issue: anIssue({ status: "processing", answers: [sent] }) });
    serveInvoice(rejected);
    let retried = false;
    server.use(
      http.post("/invoices/{id}/retry", ({ response }) => {
        retried = true;
        return response(200).json({ data: processing });
      }),
    );
    renderPage(<InvoicePage id={ID} />);

    const status = await screen.findByRole("region", { name: "Situação: Rejeitada" });
    await userEvent.click(within(status).getByRole("button", { name: "Reenviar nota" }));

    await waitFor(() => expect(success).toHaveBeenCalledWith("Nota reenviada. Aguardando a SEFAZ."));
    expect(retried).toBe(true);
    expect(await screen.findByRole("region", { name: "Situação: Processando" })).toHaveTextContent(
      "A nota foi enviada e a SEFAZ ainda não respondeu. O sistema consulta a SEFAZ sozinho a cada 5 minutos.",
    );
  });

  it("shows a refusal of the retry inside the status block with its fix", async () => {
    serveInvoice(rejected);
    server.use(
      http.post("/invoices/{id}/retry", ({ response }) =>
        response(422).json(
          errorBody(
            "tax_rule_missing",
            "Não há regra fiscal para venda a produtor rural dentro do estado. Cadastre-a com o seu contador.",
          ),
        ),
      ),
    );
    renderPage(<InvoicePage id={ID} />, { membership: restrictedTo("invoice:read", "invoice:create", "tax_rule:read") });

    const status = await screen.findByRole("region", { name: "Situação: Rejeitada" });
    await userEvent.click(within(status).getByRole("button", { name: "Reenviar nota" }));

    const alert = await within(status).findByRole("alert");
    expect(alert).toHaveTextContent("Não há regra fiscal para venda a produtor rural dentro do estado.");
    expect(within(alert).getByRole("link", { name: "Abrir as regras fiscais" })).toHaveAttribute("href", "/fiscal/regras");
  });

  it("offers Atualizar when the note is no longer rejected", async () => {
    serveInvoice(rejected);
    server.use(
      http.post("/invoices/{id}/retry", ({ response }) =>
        response(422).json(
          errorBody(
            "invoice_not_rejected",
            "Só uma nota rejeitada pela SEFAZ pode ser enviada de novo. Uma nota denegada mantém o número e não é reenviada.",
          ),
        ),
      ),
    );
    renderPage(<InvoicePage id={ID} />);

    const status = await screen.findByRole("region", { name: "Situação: Rejeitada" });
    await userEvent.click(within(status).getByRole("button", { name: "Reenviar nota" }));

    const alert = await within(status).findByRole("alert");
    expect(within(alert).getByRole("button", { name: "Atualizar" })).toBeInTheDocument();
  });

  it("says it does not know whether the note was sent after a network failure", async () => {
    serveInvoice(rejected);
    server.use(http.post("/invoices/{id}/retry", () => Response.error()));
    renderPage(<InvoicePage id={ID} />);

    const status = await screen.findByRole("region", { name: "Situação: Rejeitada" });
    await userEvent.click(within(status).getByRole("button", { name: "Reenviar nota" }));

    expect(
      await screen.findByText("Não sabemos se a nota foi enviada. Atualize a página antes de tentar de novo."),
    ).toBeInTheDocument();
  });

  it("announces a second refusal and moves focus to the block", async () => {
    serveInvoice(rejected);
    server.use(http.post("/invoices/{id}/retry", ({ response }) => response(200).json({ data: rejected })));
    renderPage(<InvoicePage id={ID} />);

    const status = await screen.findByRole("region", { name: "Situação: Rejeitada" });
    await userEvent.click(within(status).getByRole("button", { name: "Reenviar nota" }));

    expect(await screen.findByText("A SEFAZ recusou a nota de novo.")).toBeInTheDocument();
    await waitFor(() => expect(screen.getByRole("heading", { name: "Situação: Rejeitada" })).toHaveFocus());
  });

  it("follows a processing note until SEFAZ answers", async () => {
    const processing = anInvoice({ id: ID, issue: anIssue({ status: "processing", answers: [sent] }) });
    serveInvoice(processing, authorized);
    renderPage(<InvoicePage id={ID} />);

    expect(await screen.findByRole("region", { name: "Situação: Processando" })).toBeInTheDocument();
    expect(
      await screen.findByText("Situação da nota: Autorizada.", {}, { timeout: 8_000 }),
    ).toBeInTheDocument();
    expect(screen.getByRole("region", { name: "Situação: Autorizada" })).toBeInTheDocument();
  });

  it("explains a denied and a canceled note", async () => {
    const denied = anInvoice({
      id: ID,
      issue: anIssue({
        status: "denied",
        environment: "production",
        answers: [{ ...rejectedAnswer, result: "denied", code: "301", message: "Uso denegado" }],
      }),
    });
    const { replace } = serveInvoice(denied);
    const view = renderPage(<InvoicePage id={ID} />);

    expect(await screen.findByRole("region", { name: "Situação: Denegada" })).toHaveTextContent(
      "A SEFAZ denegou a nota: 301 · Uso denegado. Esta nota não pode ser enviada de novo, e o número 12 não volta. Fale com o seu contador.",
    );
    view.unmount();

    replace(
      anInvoice({
        id: ID,
        issue: anIssue({
          status: "canceled",
          cancellation: {
            reason: "Venda desfeita a pedido do comprador",
            protocol: "135260000999",
            canceled_at: "2026-10-15T13:00:00Z",
          },
        }),
      }),
    );
    renderPage(<InvoicePage id={ID} />);

    expect(await screen.findByRole("region", { name: "Situação: Cancelada" })).toHaveTextContent(
      "A nota foi cancelada em 15/10/2026 10:00. Motivo: Venda desfeita a pedido do comprador. Protocolo do cancelamento 135260000999.",
    );
    expect(screen.getByText("Nada a corrigir. A venda pode receber uma nova nota.")).toBeInTheDocument();
  });

  it("warns that SEFAZ refused a cancellation", async () => {
    serveInvoice(
      anInvoice({
        id: ID,
        issue: anIssue({
          answers: [
            authorizedAnswer,
            {
              step: "cancellation",
              result: "rejected",
              code: "501",
              message: "Prazo de cancelamento superior ao previsto",
              reference: null,
              answered_at: "2026-10-16T12:00:00Z",
            },
          ],
        }),
      }),
    );
    renderPage(<InvoicePage id={ID} />);

    expect(
      await screen.findByText(
        "A SEFAZ não aceitou o cancelamento em 16/10/2026 09:00: Prazo de cancelamento superior ao previsto. A nota continua autorizada.",
      ),
    ).toBeInTheDocument();
  });

  it("cancels an authorized note with a reason", async () => {
    const success = vi.spyOn(notify, "success");
    const canceledNote = anInvoice({
      id: ID,
      issue: anIssue({
        status: "canceled",
        cancellation: { reason: "Venda desfeita a pedido do comprador", protocol: "1", canceled_at: "2026-10-16T12:00:00Z" },
      }),
    });
    const { replace } = serveInvoice(authorized);
    let reason: unknown = null;
    server.use(
      http.post("/invoices/{id}/cancel", async ({ request, response }) => {
        reason = await request.json();
        replace(canceledNote);
        return response(200).json({ data: canceledNote });
      }),
    );
    renderPage(<InvoicePage id={ID} />);

    await userEvent.click(await screen.findByRole("button", { name: "Cancelar nota" }));
    const dialog = await screen.findByRole("dialog", { name: "Cancelar a nota 12?" });
    const field = within(dialog).getByRole("textbox", { name: "Motivo do cancelamento" });
    expect(field).toHaveFocus();
    expect(dialog).toHaveTextContent("0 de 255 caracteres. Escreva pelo menos 15.");
    await userEvent.type(field, "curto");
    await userEvent.click(within(dialog).getByRole("button", { name: "Cancelar nota" }));
    expect(await within(dialog).findByText("Escreva pelo menos 15 caracteres.")).toBeInTheDocument();

    await userEvent.type(field, " demais para valer");
    await userEvent.click(within(dialog).getByRole("button", { name: "Cancelar nota" }));

    await waitFor(() => expect(success).toHaveBeenCalledWith("Nota cancelada."));
    expect(reason).toEqual({ reason: "curto demais para valer" });
    expect(await screen.findByRole("region", { name: "Situação: Cancelada" })).toBeInTheDocument();
  });

  it("keeps the cancel dialog open when SEFAZ refuses", async () => {
    serveInvoice(authorized);
    server.use(
      http.post("/invoices/{id}/cancel", ({ response }) =>
        response(422).json(errorBody("cancel_rejected", "Rejeição: prazo de cancelamento superior ao previsto")),
      ),
    );
    renderPage(<InvoicePage id={ID} />);

    await userEvent.click(await screen.findByRole("button", { name: "Cancelar nota" }));
    const dialog = await screen.findByRole("dialog");
    await userEvent.type(within(dialog).getByRole("textbox"), "Venda desfeita a pedido do comprador");
    await userEvent.click(within(dialog).getByRole("button", { name: "Cancelar nota" }));

    expect(await within(dialog).findByRole("alert")).toHaveTextContent(
      "A SEFAZ não aceitou o cancelamento: Rejeição: prazo de cancelamento superior ao previsto. A nota continua autorizada.",
    );
  });

  it("shows the gateway failure of a cancellation with the screen's words", async () => {
    serveInvoice(authorized);
    server.use(
      http.post("/invoices/{id}/cancel", ({ response }) =>
        response(502).json(errorBody("gateway_error", "A SEFAZ não respondeu.")),
      ),
    );
    renderPage(<InvoicePage id={ID} />);

    await userEvent.click(await screen.findByRole("button", { name: "Cancelar nota" }));
    const dialog = await screen.findByRole("dialog");
    await userEvent.type(within(dialog).getByRole("textbox"), "Venda desfeita a pedido do comprador");
    await userEvent.click(within(dialog).getByRole("button", { name: "Cancelar nota" }));

    const alert = await within(dialog).findByRole("alert");
    expect(alert).toHaveTextContent("Não conseguimos falar com a SEFAZ. Tente de novo em alguns minutos.");
    expect(alert).toHaveTextContent("A SEFAZ não respondeu.");
  });

  it("shows a received note with its files, edit, and removal", async () => {
    const success = vi.spyOn(notify, "success");
    serveInvoice(received);
    server.use(http.delete("/invoices/{id}", ({ response }) => response(200).json({ data: received })));
    renderPage(<InvoicePage id={ID} />);

    expect(await screen.findByText("Nota recebida: a companhia guarda os arquivos e os dados.")).toBeInTheDocument();
    expect(screen.queryByRole("region", { name: /Situação/ })).toBeNull();
    expect(screen.getByText("XML recebido")).toBeInTheDocument();
    expect(screen.getByText("PDF recebido")).toBeInTheDocument();
    expect(screen.getByText("303 KB")).toBeInTheDocument();
    expect(screen.getAllByRole("link", { name: "Editar" })[0]).toHaveAttribute("href", `/fiscal/notas/${ID}/editar`);

    await userEvent.click(screen.getAllByRole("button", { name: "Remover nota" })[0]);
    const dialog = await screen.findByRole("alertdialog", { name: "Remover a nota 4821?" });
    await userEvent.click(within(dialog).getByRole("button", { name: "Remover" }));

    await waitFor(() => expect(success).toHaveBeenCalledWith("Nota removida."));
    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/fiscal/notas"));
  });
});
