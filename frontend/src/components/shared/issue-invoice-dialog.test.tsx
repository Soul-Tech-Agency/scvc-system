import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { toast, Toaster } from "sonner";
import { afterEach, describe, expect, it, vi } from "vitest";

import { companyKeys } from "@/lib/account/keys";
import type { components } from "@/lib/api/schema";
import { notify } from "@/lib/notify";
import { aTicketFreight, anInvoice, anInvoicePreview, anIssue, errorBody, pageOf } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { renderInCompany, restrictedTo } from "@/test/render";

import { IssueInvoiceDialog, type IssueInvoiceSale } from "./issue-invoice-dialog";

type Profile = components["schemas"]["ProfileData"];

const sale: IssueInvoiceSale = {
  id: "s1",
  buyerId: "b1",
  buyerName: "Empresa B",
  ticketId: null,
  productName: "Milho",
  quantityText: "450,00 sc",
  fromTicket: false,
};

function Host({
  value = sale,
  onIssued = vi.fn(),
  onCheckNotes = vi.fn(),
  onSaleOutdated = vi.fn(),
}: {
  value?: IssueInvoiceSale;
  onIssued?: () => void;
  onCheckNotes?: () => void;
  onSaleOutdated?: () => void;
}) {
  const [open, setOpen] = useState(false);
  return (
    <>
      <button type="button" onClick={() => setOpen(true)}>
        Emitir nota fiscal
      </button>
      <IssueInvoiceDialog
        open={open}
        onOpenChange={setOpen}
        sale={value}
        secondNoteConfirmed={false}
        onIssued={onIssued}
        onCheckNotes={onCheckNotes}
        onSaleOutdated={onSaleOutdated}
      />
      <Toaster />
    </>
  );
}

function environment(value: "homologation" | "production") {
  server.use(
    http.get("/fiscal-profile", ({ response }) =>
      response(200).json({ data: { environment: value, certificate: null } as unknown as Profile }),
    ),
  );
}

async function open() {
  await userEvent.click(screen.getByRole("button", { name: "Emitir nota fiscal" }));
  return screen.getByRole("dialog", { name: "Emitir nota fiscal" });
}

function answerIssue(status: number, body: unknown) {
  const sent: unknown[] = [];
  server.use(
    http.post("/invoices/issue", async ({ request, response }) => {
      sent.push(await request.json());
      return status === 201
        ? response(201).json(body as { data: components["schemas"]["InvoiceData"] })
        : response(422).json(body as ReturnType<typeof errorBody>);
    }),
  );
  return sent;
}

type PreviewVehicle = components["schemas"]["InvoicePreviewVehicle"];

const ticketSale: IssueInvoiceSale = { ...sale, fromTicket: true, ticketId: "t1" };

const tractor: PreviewVehicle = { role: "tractor", plate: "ABC1D23", uf: null, suggested_uf: "SP" };
const trailer: PreviewVehicle = { role: "trailer", plate: "XYZ-9876", uf: null, suggested_uf: null };

function answerPreview(vehicles: PreviewVehicle[]) {
  server.use(
    http.post("/invoices/issue/preview", ({ response }) =>
      response(200).json({ data: anInvoicePreview({ vehicles }) }),
    ),
  );
}

function refusePreview(code: string, message: string) {
  server.use(
    http.post("/invoices/issue/preview", ({ response }) => response(422).json(errorBody(code, message))),
  );
}

type Recipient = components["schemas"]["IssueRecipientData"];

const CHOOSE = "Escolha o CNPJ do comprador para esta nota.";
const GONE = "Este CNPJ não está mais no cadastro. Escolha outro.";
const north: Recipient = { id: "n", unit_name: "Filial Norte", document: "11222333000262", missing: [] };
const south: Recipient = { id: "s", unit_name: "Filial Sul", document: "11222333000343", missing: ["address"] };
const unnamed: Recipient = { id: "m", unit_name: null, document: "11222333000181", missing: [] };

function serveRecipients(read: () => Recipient[]) {
  const asked: string[] = [];
  server.use(
    http.get("/invoices/issue/recipients", ({ request, response }) => {
      asked.push(new URL(request.url).searchParams.get("sale_id") ?? "");
      return response(200).json({ data: { documents: read() } });
    }),
  );
  return asked;
}

function previewByRecipient(refusals: Readonly<Record<string, { status: 404 | 422; body: unknown }>> = {}) {
  const sent: unknown[] = [];
  server.use(
    http.post("/invoices/issue/preview", async ({ request, response }) => {
      const body = (await request.json()) as { recipient_document_id?: string };
      sent.push(body);
      const id = body.recipient_document_id;
      if (!id) return response(422).json(errorBody("recipient_document_required", CHOOSE, "recipient_document_id"));
      const refusal = refusals[id];
      if (refusal) return response.untyped(Response.json(refusal.body, { status: refusal.status }));
      return response(200).json({ data: anInvoicePreview({ vehicles: [tractor] }) });
    }),
  );
  return sent;
}

afterEach(() => {
  toast.dismiss();
});

describe("IssueInvoiceDialog", () => {
  it("describes the sale, starts on the text, and says the system picks the rule", async () => {
    environment("production");
    renderInCompany(<Host />);

    const dialog = await open();
    expect(dialog).toHaveAccessibleDescription("Venda de 450,00 sc de Milho para Empresa B.");
    const field = within(dialog).getByRole("textbox", { name: "Informações adicionais (opcional)" });
    await waitFor(() => expect(field).toHaveFocus());
    expect(field).toHaveAccessibleDescription(
      "Saem no corpo da nota, junto com o texto legal da regra fiscal.",
    );
    expect(field).toHaveAttribute("maxlength", "5000");
    expect(dialog).toHaveTextContent(
      "O sistema escolhe a regra fiscal pelo tipo do cliente e pelo destino da venda. Você não precisa escolher.",
    );
    expect(dialog).toHaveTextContent(
      "As bases de cálculo do PIS, da COFINS, do IBS e da CBS ainda precisam ser confirmadas pelo contador.",
    );
    expect(dialog).not.toHaveTextContent("Ambiente de homologação");
  });

  it("warns an owner that the environment is homologation, and shows no plates when the note carries none", async () => {
    environment("homologation");
    answerPreview([]);
    renderInCompany(<Host value={ticketSale} />);

    const dialog = await open();
    expect(
      await within(dialog).findByText("Ambiente de homologação: a nota é de teste e não tem valor fiscal."),
    ).toBeInTheDocument();
    expect(within(dialog).getByRole("textbox")).toHaveAccessibleDescription(
      "Saem no corpo da nota, junto com o texto legal da regra fiscal.",
    );
    await waitFor(() => expect(within(dialog).getByRole("button", { name: "Emitir nota" })).toBeEnabled());
    expect(within(dialog).queryByRole("group", { name: "Placas do caminhão" })).not.toBeInTheDocument();
  });

  it("fills the state of a known plate, asks for the other one, and sends both", async () => {
    environment("production");
    answerPreview([tractor, trailer]);
    const sent = answerIssue(201, { data: anInvoice() });
    renderInCompany(<Host value={ticketSale} />);

    const dialog = await open();
    const known = await within(dialog).findByRole("combobox", { name: "UF da placa ABC1D23" });
    expect(known).toHaveTextContent("SP");
    expect(known).toHaveAccessibleDescription("UF da última nota com esta placa.");
    await userEvent.click(within(dialog).getByRole("button", { name: "Emitir nota" }));

    const empty = within(dialog).getByRole("combobox", { name: "UF da placa XYZ-9876" });
    await waitFor(() => expect(empty).toHaveFocus());
    expect(empty).toHaveAccessibleDescription("Informe a UF da placa XYZ-9876.");
    expect(dialog).toHaveTextContent("Falta informar a UF de 1 placa.");
    expect(sent).toEqual([]);

    await userEvent.click(empty);
    await userEvent.click(await screen.findByRole("option", { name: "PR · Paraná" }));
    expect(dialog).not.toHaveTextContent("Informe a UF da placa XYZ-9876.");
    await userEvent.click(within(dialog).getByRole("button", { name: "Emitir nota" }));

    await waitFor(() =>
      expect(sent).toEqual([
        {
          sale_id: "s1",
          additional_info: null,
          vehicles: [
            { plate: "ABC1D23", uf: "SP" },
            { plate: "XYZ-9876", uf: "PR" },
          ],
        },
      ]),
    );
  });

  it("links a plate that cannot go on the note to the ticket's correction", async () => {
    const message = "A placa do ticket está em branco. Corrija o ticket antes de emitir a nota.";
    environment("production");
    refusePreview("vehicle_plate_invalid", message);
    renderInCompany(<Host value={ticketSale} />);

    const dialog = await open();
    const alert = await within(dialog).findByRole("alert");
    expect(alert).toHaveTextContent(message);
    expect(within(alert).getByRole("link", { name: "Corrigir o ticket" })).toHaveAttribute(
      "href",
      "/balanca/tickets/t1/corrigir",
    );
    expect(within(alert).queryByRole("button", { name: "Tentar de novo" })).not.toBeInTheDocument();
    expect(within(dialog).getByRole("button", { name: "Emitir nota" })).toBeDisabled();
  });

  it("tells a member who cannot correct tickets whom to ask about the plate", async () => {
    refusePreview("vehicle_plate_invalid", "A placa AB12 não está no formato da nota (7 letras e números).");
    renderInCompany(<Host value={ticketSale} />, { membership: restrictedTo("invoice:create") });

    const alert = await within(await open()).findByRole("alert");
    expect(alert).toHaveTextContent("Peça a quem corrige tickets para ajustar a placa.");
    expect(within(alert).queryByRole("link")).not.toBeInTheDocument();
  });

  it("holds the issue while the plates cannot be read, and reads them again", async () => {
    environment("production");
    refusePreview("tax_rule_missing", "Não há regra fiscal para esta venda.");
    renderInCompany(<Host value={ticketSale} />);

    const dialog = await open();
    const again = await within(dialog).findByRole("button", { name: "Tentar de novo" });
    expect(within(dialog).getByRole("button", { name: "Emitir nota" })).toBeDisabled();
    answerPreview([tractor]);
    await userEvent.click(again);

    expect(await within(dialog).findByRole("combobox", { name: "UF da placa ABC1D23" })).toBeInTheDocument();
    expect(within(dialog).getByRole("button", { name: "Emitir nota" })).toBeEnabled();
  });

  it("does not read the fiscal profile for a member who is not an owner", async () => {
    let reads = 0;
    server.use(
      http.get("/fiscal-profile", ({ response }) => {
        reads += 1;
        return response(403).json(errorBody("forbidden", "Você não tem permissão para esta ação."));
      }),
    );
    renderInCompany(<Host />, { membership: restrictedTo("invoice:create") });

    await open();
    expect(reads).toBe(0);
  });

  it("sends the sale and the text, closes, and toasts an authorized note", async () => {
    environment("production");
    const sent = answerIssue(201, { data: anInvoice() });
    const onIssued = vi.fn();
    renderInCompany(<Host onIssued={onIssued} />);

    const dialog = await open();
    await userEvent.type(within(dialog).getByRole("textbox"), "Pedido 123");
    await userEvent.click(within(dialog).getByRole("button", { name: "Emitir nota" }));

    expect(await screen.findByText("Nota autorizada.")).toBeInTheDocument();
    expect(sent).toEqual([{ sale_id: "s1", additional_info: "Pedido 123" }]);
    expect(onIssued).toHaveBeenCalledOnce();
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  });

  it("closes with a waiting toast while SEFAZ has not answered", async () => {
    environment("production");
    const sent = answerIssue(201, { data: anInvoice({ issue: anIssue({ status: "processing" }) }) });
    renderInCompany(<Host />);

    const dialog = await open();
    await userEvent.click(within(dialog).getByRole("button", { name: "Emitir nota" }));

    expect(await screen.findByText("Nota enviada. Aguardando a SEFAZ.")).toBeInTheDocument();
    expect(sent).toEqual([{ sale_id: "s1", additional_info: null }]);
  });

  it("shows what SEFAZ said about a rejected note, with the way to the note", async () => {
    environment("production");
    answerIssue(201, {
      data: anInvoice({
        issue: anIssue({
          status: "rejected",
          answers: [
            {
              step: "authorization",
              result: "rejected",
              code: "539",
              message: "Duplicidade de NF-e, com diferença na chave de acesso",
              reference: null,
              answered_at: "2026-10-14T14:31:07Z",
            },
          ],
        }),
      }),
    });
    renderInCompany(<Host />);

    const dialog = await open();
    await userEvent.click(within(dialog).getByRole("button", { name: "Emitir nota" }));

    const result = await screen.findByRole("dialog", { name: "A SEFAZ rejeitou a nota" });
    expect(result).toHaveTextContent("A nota 12 foi criada, mas não foi autorizada.");
    expect(result).toHaveTextContent("539 · Duplicidade de NF-e, com diferença na chave de acesso");
    expect(result).toHaveTextContent(
      "O número 12 continua reservado para esta nota. Corrija o que a SEFAZ apontou e reenvie.",
    );
    expect(within(result).getByRole("link", { name: "Ver nota" })).toHaveAttribute(
      "href",
      "/fiscal/notas/01960000-0000-7000-8000-0000000000d9",
    );
    await waitFor(() =>
      expect(within(result).getByRole("heading", { name: "A SEFAZ rejeitou a nota" })).toHaveFocus(),
    );
  });

  it("says a note was not sent when its sale changed after the numbering", async () => {
    environment("production");
    answerIssue(201, {
      data: anInvoice({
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
    });
    renderInCompany(<Host />);

    const dialog = await open();
    await userEvent.click(within(dialog).getByRole("button", { name: "Emitir nota" }));

    const result = await screen.findByRole("dialog", { name: "A nota não foi enviada" });
    expect(result).toHaveTextContent("Confira a venda e envie a nota de novo: o número continua reservado para ela.");
    expect(result).not.toHaveTextContent("sale_changed");
    expect(result).not.toHaveTextContent("a SEFAZ apontou");
  });

  it("reads the sale again and keeps the text when the sale changed before the numbering", async () => {
    environment("production");
    const message = "A venda mudou enquanto a nota era montada. Monte a nota de novo.";
    server.use(http.post("/invoices/issue", ({ response }) => response(409).json(errorBody("sale_changed", message))));
    const onSaleOutdated = vi.fn();
    renderInCompany(<Host onSaleOutdated={onSaleOutdated} />);

    const dialog = await open();
    await userEvent.type(within(dialog).getByRole("textbox"), "Pedido 123");
    await userEvent.click(within(dialog).getByRole("button", { name: "Emitir nota" }));

    const alert = await within(dialog).findByRole("alert");
    expect(alert).toHaveTextContent(message);
    expect(alert).toHaveTextContent("Confira a venda e emita de novo. O que você digitou foi mantido.");
    expect(onSaleOutdated).toHaveBeenCalledOnce();
    expect(within(dialog).getByRole("textbox")).toHaveValue("Pedido 123");
    expect(within(dialog).getByRole("button", { name: "Emitir nota" })).toBeEnabled();
  });

  it("says a denied note does not come back", async () => {
    environment("production");
    answerIssue(201, { data: anInvoice({ issue: anIssue({ status: "denied", answers: [] }) }) });
    renderInCompany(<Host />);

    const dialog = await open();
    await userEvent.click(within(dialog).getByRole("button", { name: "Emitir nota" }));

    expect(await screen.findByRole("dialog", { name: "A SEFAZ denegou a nota" })).toHaveTextContent(
      "Esta nota não pode ser enviada de novo, e o número 12 não volta. Fale com o seu contador.",
    );
  });

  it.each([
    [
      "tax_rule_missing",
      "Não há regra fiscal para venda a produtor rural dentro do estado. Cadastre-a com o seu contador.",
      { role: "link", name: "Abrir as regras fiscais", href: "/fiscal/regras" },
    ],
    [
      "recipient_incomplete",
      "O cadastro do cliente está incompleto: endereço. Complete-o antes de emitir a nota.",
      { role: "link", name: "Completar o cadastro de Empresa B", href: "/parceiros/b1" },
    ],
    [
      "fiscal_profile_incomplete",
      "Para emitir notas, complete o perfil fiscal e envie um certificado digital válido.",
      { role: "link", name: "Abrir o perfil fiscal", href: "/fiscal/perfil" },
    ],
  ])("keeps a %s refusal in the dialog with the place to fix it", async (code, message, fix) => {
    environment("production");
    answerIssue(422, errorBody(code, message));
    renderInCompany(<Host />);

    const dialog = await open();
    await userEvent.click(within(dialog).getByRole("button", { name: "Emitir nota" }));

    const alert = await within(dialog).findByRole("alert");
    expect(alert).toHaveTextContent(message);
    expect(within(alert).getByRole("link", { name: fix.name })).toHaveAttribute("href", fix.href);
    expect(within(dialog).getByRole("button", { name: "Emitir nota" })).toBeEnabled();
  });

  it("links a carrier refusal to the carrier of the sale's ticket, never to the buyer", async () => {
    const freight = aTicketFreight();
    const message = "Não é possível emitir NF-e: o transportador Transp. Alfa está sem CPF/CNPJ.";
    environment("production");
    answerIssue(422, errorBody("carrier_incomplete", message));
    answerPreview([]);
    server.use(
      http.get("/freights", ({ response }) => response(200).json(pageOf([freight], 1))),
    );
    renderInCompany(<Host value={{ ...sale, fromTicket: true, ticketId: freight.ticket_id }} />);

    const dialog = await open();
    await waitFor(() => expect(within(dialog).getByRole("button", { name: "Emitir nota" })).toBeEnabled());
    await userEvent.click(within(dialog).getByRole("button", { name: "Emitir nota" }));

    const alert = await within(dialog).findByRole("alert");
    expect(alert).toHaveTextContent(message);
    expect(await within(alert).findByRole("link", { name: "Completar o cadastro de Transp. Alfa" })).toHaveAttribute(
      "href",
      `/parceiros/${freight.carrier_id}`,
    );
    expect(within(alert).queryByRole("link", { name: /Empresa B/ })).not.toBeInTheDocument();
  });

  it("tells a member without the permission whom to ask", async () => {
    answerIssue(
      422,
      errorBody("product_without_ncm", "O produto da venda não tem NCM. Informe os dados fiscais do produto."),
    );
    renderInCompany(<Host />, { membership: restrictedTo("invoice:create") });

    const dialog = await open();
    await userEvent.click(within(dialog).getByRole("button", { name: "Emitir nota" }));

    const alert = await within(dialog).findByRole("alert");
    expect(alert).toHaveTextContent("Peça a quem cuida dos dados fiscais para informar o NCM do produto.");
    expect(within(alert).queryByRole("link")).not.toBeInTheDocument();
  });

  it("lists each pending item on its own line with one link to the profile", async () => {
    const lines = [
      "Falta preencher a série da nota fiscal. Preencha no Perfil fiscal.",
      "Falta preencher o número da última nota emitida em produção. Preencha no Perfil fiscal.",
    ];
    environment("production");
    answerIssue(422, errorBody("nfe_data_pending", lines.join("\n")));
    renderInCompany(<Host />);

    const dialog = await open();
    await userEvent.click(within(dialog).getByRole("button", { name: "Emitir nota" }));

    const alert = await within(dialog).findByRole("alert");
    expect(within(alert).getAllByRole("listitem").map((item) => item.textContent)).toEqual(lines);
    expect(within(alert).getAllByRole("link", { name: "Abrir o perfil fiscal" })).toHaveLength(1);
    expect(alert).not.toHaveTextContent("contador");
  });

  it.each([
    ["by the plates", ticketSale],
    ["by the issue", sale],
  ])("asks in the window about a second note refused %s, and only then sends the yes", async (_where, value) => {
    const message = "Esta venda já tem a nota 1203, emitida fora do sistema. Confirme para emitir outra.";
    const sent: unknown[] = [];
    const answer = async (request: Request, data: unknown) => {
      const body = (await request.json()) as { confirm_second_note?: boolean };
      if (!body.confirm_second_note) {
        return Response.json(errorBody("sale_has_outside_note", message), { status: 422 });
      }
      sent.push(body);
      return Response.json({ data }, { status: 201 });
    };
    environment("production");
    server.use(
      http.post("/invoices/issue/preview", ({ request }) => answer(request, anInvoicePreview({ vehicles: [] }))),
      http.post("/invoices/issue", ({ request }) => answer(request, anInvoice())),
    );
    renderInCompany(<Host value={value} />);

    const dialog = await open();
    const submit = within(dialog).getByRole("button", { name: "Emitir nota" });
    if (!value.fromTicket) await userEvent.click(submit);
    const alert = await within(dialog).findByRole("alert");
    expect(alert).toHaveTextContent(message);
    expect(within(alert).queryByRole("button", { name: "Tentar de novo" })).not.toBeInTheDocument();
    expect(sent).toEqual([]);

    await userEvent.click(within(alert).getByRole("button", { name: "Emitir outra nota" }));
    expect(within(dialog).queryByRole("alert")).not.toBeInTheDocument();
    await waitFor(() => expect(within(dialog).getByRole("textbox")).toHaveFocus());
    await waitFor(() => expect(submit).toBeEnabled());
    await userEvent.click(submit);

    expect(await screen.findByText("Nota autorizada.")).toBeInTheDocument();
    expect(sent.at(-1)).toEqual({ sale_id: "s1", additional_info: null, confirm_second_note: true });
  });

  it("closes to read the sale again when it is not priced anymore", async () => {
    environment("production");
    answerIssue(422, errorBody("sale_not_priced", "A nota só é emitida para uma venda com todo o preço definido."));
    const onSaleOutdated = vi.fn();
    renderInCompany(<Host onSaleOutdated={onSaleOutdated} />);

    const dialog = await open();
    await userEvent.click(within(dialog).getByRole("button", { name: "Emitir nota" }));
    await userEvent.click(await within(dialog).findByRole("button", { name: "Atualizar a venda" }));

    expect(onSaleOutdated).toHaveBeenCalledOnce();
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  });

  it("does not guess after a network failure and offers to check the notes", async () => {
    environment("production");
    server.use(http.post("/invoices/issue", () => Response.error()));
    const onCheckNotes = vi.fn();
    renderInCompany(<Host onCheckNotes={onCheckNotes} />);

    const dialog = await open();
    await userEvent.click(within(dialog).getByRole("button", { name: "Emitir nota" }));

    const alert = await within(dialog).findByRole("alert");
    expect(alert).toHaveTextContent(
      "Não sabemos se a nota foi enviada. Confira as notas desta venda antes de tentar de novo.",
    );
    await userEvent.click(within(alert).getByRole("button", { name: "Conferir as notas" }));
    expect(onCheckNotes).toHaveBeenCalledOnce();
  });

  it.each([
    ["timeout", "A requisição demorou demais. Tente novamente em instantes."],
    ["busy", "Muitos arquivos sendo enviados agora. Tente novamente em instantes."],
  ])("does not guess after a 503 %s and offers to check the notes", async (code, message) => {
    environment("production");
    server.use(
      http.post("/invoices/issue", ({ response }) => response(503).json(errorBody(code, message))),
    );
    const onCheckNotes = vi.fn();
    renderInCompany(<Host onCheckNotes={onCheckNotes} />);

    const dialog = await open();
    await userEvent.click(within(dialog).getByRole("button", { name: "Emitir nota" }));

    const alert = await within(dialog).findByRole("alert");
    expect(alert).toHaveTextContent(
      "Não sabemos se a nota foi enviada. Confira as notas desta venda antes de tentar de novo.",
    );
    expect(alert).not.toHaveTextContent(message);
    await userEvent.click(within(alert).getByRole("button", { name: "Conferir as notas" }));
    expect(onCheckNotes).toHaveBeenCalledOnce();
  });

  it("toasts a 403, closes, and reads the member's permissions again", async () => {
    environment("production");
    server.use(
      http.post("/invoices/issue", ({ response }) =>
        response(403).json(errorBody("forbidden", "Você não tem permissão para esta ação.")),
      ),
    );
    const error = vi.spyOn(notify, "error");
    const { queryClient } = renderInCompany(<Host />);
    const invalidate = vi.spyOn(queryClient, "invalidateQueries");

    const dialog = await open();
    await userEvent.click(within(dialog).getByRole("button", { name: "Emitir nota" }));

    await waitFor(() => expect(error).toHaveBeenCalledWith("Você não tem permissão para esta ação."));
    expect(invalidate).toHaveBeenCalledWith({ queryKey: companyKeys.all });
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  });

  it("cannot be closed while it sends", async () => {
    environment("production");
    let release: () => void = () => undefined;
    server.use(
      http.post("/invoices/issue", async ({ response }) => {
        await new Promise<void>((resolve) => {
          release = resolve;
        });
        return response(201).json({ data: anInvoice() });
      }),
    );
    renderInCompany(<Host />);

    const dialog = await open();
    await userEvent.click(within(dialog).getByRole("button", { name: "Emitir nota" }));

    expect(await within(dialog).findByRole("button", { name: "Enviando para a SEFAZ…" })).toBeDisabled();
    expect(within(dialog).queryByRole("button", { name: "Fechar" })).not.toBeInTheDocument();
    expect(within(dialog).getByRole("button", { name: "Cancelar" })).toBeDisabled();
    expect(dialog).toHaveTextContent("Enviando a nota para a SEFAZ.");
    await userEvent.keyboard("{Escape}");
    expect(screen.getByRole("dialog")).toBeInTheDocument();
    release();
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  });
});

describe("IssueInvoiceDialog with a buyer's CNPJs", () => {
  it.each([
    ["from the stock", sale],
    ["from a ticket", ticketSale],
  ])("asks and reads nothing more for a buyer with one CNPJ: %s", async (_origin, value) => {
    environment("production");
    answerPreview([]);
    const asked = serveRecipients(() => [unnamed]);
    const sent = answerIssue(201, { data: anInvoice() });
    renderInCompany(<Host value={value} />);

    const dialog = await open();
    await waitFor(() => expect(within(dialog).getByRole("button", { name: "Emitir nota" })).toBeEnabled());
    expect(within(dialog).queryByText("CNPJ do comprador")).not.toBeInTheDocument();
    await userEvent.click(within(dialog).getByRole("button", { name: "Emitir nota" }));
    await waitFor(() => expect(sent).toEqual([{ sale_id: "s1", additional_info: null }]));
    expect(asked).toEqual([]);
  });

  it("offers every CNPJ with nothing marked, refuses without a choice, and sends the chosen one", async () => {
    environment("production");
    const previews = previewByRecipient();
    const asked = serveRecipients(() => [north, south, unnamed]);
    const sent = answerIssue(201, { data: anInvoice() });
    renderInCompany(<Host value={ticketSale} />);

    const dialog = await open();
    const first = await within(dialog).findByRole("radio", { name: "Filial Norte" });
    expect(first).toHaveAccessibleDescription("11.222.333/0002-62");
    expect(within(dialog).getByRole("radio", { name: "Filial Sul" })).toHaveAccessibleDescription(
      "11.222.333/0003-43 · Falta endereço",
    );
    expect(within(dialog).getByRole("radio", { name: "Sem nome" })).toHaveAccessibleDescription("11.222.333/0001-81");
    for (const radio of within(dialog).getAllByRole("radio")) expect(radio).not.toBeChecked();
    expect(within(dialog).queryByRole("alert")).not.toBeInTheDocument();
    expect(asked).toEqual(["s1"]);

    await userEvent.click(within(dialog).getByRole("button", { name: "Emitir nota" }));
    await waitFor(() => expect(first).toHaveFocus());
    expect(first).toHaveAccessibleDescription(`11.222.333/0002-62 ${CHOOSE}`);
    expect(sent).toEqual([]);

    await userEvent.click(first);
    expect(first).toHaveAccessibleDescription("11.222.333/0002-62");
    expect(await within(dialog).findByRole("combobox", { name: "UF da placa ABC1D23" })).toBeInTheDocument();
    expect(previews).toEqual([{ sale_id: "s1" }, { sale_id: "s1", recipient_document_id: "n" }]);
    await userEvent.click(within(dialog).getByRole("button", { name: "Emitir nota" }));
    await waitFor(() =>
      expect(sent).toEqual([
        {
          sale_id: "s1",
          recipient_document_id: "n",
          additional_info: null,
          vehicles: [{ plate: "ABC1D23", uf: "SP" }],
        },
      ]),
    );
  });

  it("asks when the issue is refused for the choice, on a sale without a preview, and keeps the text", async () => {
    environment("production");
    serveRecipients(() => [north, unnamed]);
    const sent = answerIssue(422, errorBody("recipient_document_required", CHOOSE, "recipient_document_id"));
    renderInCompany(<Host />);

    const dialog = await open();
    await userEvent.type(within(dialog).getByRole("textbox"), "Pedido 7");
    await userEvent.click(within(dialog).getByRole("button", { name: "Emitir nota" }));
    expect(await within(dialog).findByRole("alert")).toHaveTextContent(CHOOSE);

    const first = await within(dialog).findByRole("radio", { name: "Filial Norte" });
    await waitFor(() => expect(first).toHaveFocus());
    await userEvent.click(first);
    expect(within(dialog).queryByRole("alert")).not.toBeInTheDocument();
    await userEvent.click(within(dialog).getByRole("button", { name: "Emitir nota" }));
    await waitFor(() => expect(sent).toHaveLength(2));
    expect(sent[1]).toEqual({ sale_id: "s1", recipient_document_id: "n", additional_info: "Pedido 7" });
  });

  it("shows the refusal of an incomplete branch, and goes on with another one", async () => {
    const message =
      "O cadastro da unidade Filial Sul está incompleto: falta o endereço. Complete-o antes de emitir a nota.";
    environment("production");
    previewByRecipient({ s: { status: 422, body: errorBody("recipient_incomplete", message) } });
    serveRecipients(() => [north, south]);
    renderInCompany(<Host value={ticketSale} />);

    const dialog = await open();
    await userEvent.click(await within(dialog).findByRole("radio", { name: "Filial Sul" }));
    const alert = await within(dialog).findByRole("alert");
    expect(alert).toHaveTextContent(message);
    expect(within(alert).getByRole("link", { name: "Completar o cadastro de Empresa B" })).toHaveAttribute(
      "href",
      "/parceiros/b1",
    );
    expect(within(dialog).getByRole("button", { name: "Emitir nota" })).toBeDisabled();

    await userEvent.click(within(dialog).getByRole("radio", { name: "Filial Norte" }));
    await waitFor(() => expect(within(dialog).getByRole("button", { name: "Emitir nota" })).toBeEnabled());
    expect(within(dialog).queryByRole("alert")).not.toBeInTheDocument();
  });

  it("reads the list again when the chosen CNPJ left the registration before the preview", async () => {
    environment("production");
    let documents = [north, south, unnamed];
    previewByRecipient({ s: { status: 404, body: errorBody("not_found", GONE, "recipient_document_id") } });
    serveRecipients(() => documents);
    renderInCompany(<Host value={ticketSale} />);

    const dialog = await open();
    const removed = await within(dialog).findByRole("radio", { name: "Filial Sul" });
    documents = [north, unnamed];
    await userEvent.click(removed);
    expect(await within(dialog).findByText(GONE)).toBeInTheDocument();
    await waitFor(() => expect(within(dialog).queryByRole("radio", { name: "Filial Sul" })).not.toBeInTheDocument());
    expect(within(dialog).getByRole("radio", { name: "Filial Norte" })).not.toBeChecked();
    await waitFor(() => expect(within(dialog).getByRole("radio", { name: "Filial Norte" })).toHaveFocus());
    expect(within(dialog).queryByRole("button", { name: "Conferir as notas" })).not.toBeInTheDocument();
  });

  it("reads the list again when the chosen CNPJ left the registration before the issue", async () => {
    environment("production");
    let documents = [north, unnamed];
    previewByRecipient();
    serveRecipients(() => documents);
    server.use(
      http.post("/invoices/issue", ({ response }) =>
        response(404).json(errorBody("not_found", GONE, "recipient_document_id")),
      ),
    );
    renderInCompany(<Host value={ticketSale} />);

    const dialog = await open();
    await userEvent.click(await within(dialog).findByRole("radio", { name: "Filial Norte" }));
    await within(dialog).findByRole("combobox", { name: "UF da placa ABC1D23" });
    documents = [unnamed];
    await userEvent.click(within(dialog).getByRole("button", { name: "Emitir nota" }));
    expect(await within(dialog).findByText(GONE)).toBeInTheDocument();
    await waitFor(() => expect(within(dialog).getAllByRole("radio")).toHaveLength(1));
    await waitFor(() => expect(within(dialog).getByRole("radio", { name: "Sem nome" })).toHaveFocus());
    expect(within(dialog).queryByRole("button", { name: "Conferir as notas" })).not.toBeInTheDocument();
  });

  it("says that the buyer has no CNPJ left, with the way to fix it", async () => {
    environment("production");
    previewByRecipient();
    serveRecipients(() => []);
    renderInCompany(<Host value={ticketSale} />);

    const dialog = await open();
    const alert = await within(dialog).findByRole("alert");
    expect(alert).toHaveTextContent("Não é possível emitir NF-e: o destinatário Empresa B está sem CPF/CNPJ.");
    expect(alert).not.toHaveTextContent("Não foi possível carregar");
    expect(within(alert).getByRole("link", { name: "Completar o cadastro de Empresa B" })).toHaveAttribute(
      "href",
      "/parceiros/b1",
    );
    expect(within(dialog).getByRole("button", { name: "Emitir nota" })).toBeDisabled();
  });

  it("holds the issue while the CNPJs cannot be read, and reads them again", async () => {
    environment("production");
    previewByRecipient();
    server.use(
      http.get("/invoices/issue/recipients", ({ response }) => response(502).json(errorBody("gateway_error", "Falhou."))),
    );
    renderInCompany(<Host value={ticketSale} />);

    const dialog = await open();
    const alert = await within(dialog).findByRole("alert");
    expect(alert).toHaveTextContent("Não foi possível carregar os CNPJs do comprador.");
    expect(within(dialog).getByRole("button", { name: "Emitir nota" })).toBeDisabled();
    serveRecipients(() => [north, unnamed]);
    await userEvent.click(within(alert).getByRole("button", { name: "Tentar de novo" }));
    expect(await within(dialog).findByRole("radio", { name: "Filial Norte" })).toBeInTheDocument();
    expect(within(dialog).getByRole("button", { name: "Emitir nota" })).toBeEnabled();
  });

  it("does not send a carrier with several CNPJs to complete the registration", async () => {
    const message = "O transportador Transportes Exemplo tem mais de um CNPJ, e a nota leva um só.";
    environment("production");
    answerIssue(422, errorBody("carrier_incomplete", message));
    renderInCompany(<Host />, { membership: restrictedTo("invoice:create", "sale:read") });

    const dialog = await open();
    await userEvent.click(within(dialog).getByRole("button", { name: "Emitir nota" }));
    const alert = await within(dialog).findByRole("alert");
    expect(alert).toHaveTextContent(message);
    expect(alert).not.toHaveTextContent("completar o CPF/CNPJ do transportador");
  });
});
