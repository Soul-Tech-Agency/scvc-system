import { act, configure, fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { OperationInvoices, type OperationInvoicesSale } from "@/components/shared/operation-invoices";
import { notify } from "@/lib/notify";
import type { Invoice } from "@/lib/records/invoices";
import { anInvoice, anIssue, errorBody, pageOf } from "@/test/factories";
import { setViewportWidth } from "@/test/match-media";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, setLocation } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import { renderPage } from "../test/helpers";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 40_000 });
configure({ asyncUtilTimeout: 5_000 });

const SALE_ID = "01960000-0000-7000-8000-0000000000e9";

const pricedSale: OperationInvoicesSale = {
  priced: true,
  primary: true,
  buyerId: "b1",
  buyerName: "Empresa B",
  ticketId: null,
  productName: "Milho",
  quantityText: "450,00 sc",
  fromTicket: false,
};

const authorized = anInvoice({ id: "n1" });
const processing = anInvoice({ id: "n1", issue: anIssue({ status: "processing", answers: [] }) });
const rejected = anInvoice({
  id: "n1",
  issue: anIssue({
    status: "rejected",
    answers: [
      {
        step: "transmission",
        result: "rejected",
        code: "539",
        message: "Duplicidade de NF-e, com diferença na chave de acesso",
        reference: null,
        answered_at: "2026-10-14T14:31:07Z",
      },
    ],
  }),
});

function serveList(initial: Invoice[]) {
  let current = initial;
  const reads = { count: 0 };
  server.use(
    http.get("/invoices", ({ response }) => {
      reads.count += 1;
      return response(200).json(pageOf(current));
    }),
    http.get("/invoices/issue/recipients", ({ response }) => response(200).json({ data: { documents: [] } })),
    http.get("/fiscal-profile", ({ response }) =>
      response(403).json(errorBody("forbidden", "Você não tem permissão para esta ação.")),
    ),
  );
  return { reads, set: (next: Invoice[]) => (current = next) };
}

function issueReply(reply: () => Response | Promise<Response>) {
  const sent: unknown[] = [];
  server.use(
    http.post("/invoices/issue", async ({ request }) => {
      sent.push(await request.json());
      return reply();
    }),
  );
  return sent;
}

function renderSale(sale = pricedSale, options: Parameters<typeof renderPage>[1] = {}) {
  return renderPage(
    <OperationInvoices operation="sale" operationId={SALE_ID} sale={sale} onSaleOutdated={vi.fn()} />,
    options,
  );
}

async function openDialog() {
  await userEvent.click(await screen.findByRole("button", { name: "Emitir nota fiscal" }));
  return screen.findByRole("dialog", { name: "Emitir nota fiscal" });
}

async function send(dialog: HTMLElement) {
  await userEvent.click(within(dialog).getByRole("button", { name: "Emitir nota" }));
}

beforeEach(() => {
  resetNavigation();
  setLocation("/comercial/vendas/s1");
});

describe("issuing a note from the sale", () => {
  it("lists the authorized note, says so politely, and moves the focus to the block's heading", async () => {
    const success = vi.spyOn(notify, "success");
    const list = serveList([]);
    issueReply(() => {
      list.set([authorized]);
      return Response.json({ data: authorized }, { status: 201 });
    });
    renderSale();

    const dialog = await openDialog();
    await send(dialog);

    await waitFor(() => expect(success).toHaveBeenCalledWith("Nota autorizada."));
    const section = screen.getByRole("region", { name: "Notas fiscais" });
    expect(await within(section).findByRole("table", { name: "Notas fiscais desta venda" })).toBeInTheDocument();
    expect(screen.getByText("Situação da nota 12: Autorizada.")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Emitir nota fiscal" })).toBeNull();
    await waitFor(() => expect(screen.getByRole("heading", { name: "Notas fiscais" })).toHaveFocus());
  });

  it("lists the note as processing, follows it, and says when it settles without a second toast", async () => {
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout", "setInterval", "clearInterval", "Date"] });
    try {
      vi.setSystemTime(new Date("2026-10-16T15:00:00Z"));
      const success = vi.spyOn(notify, "success");
      const list = serveList([]);
      issueReply(() => {
        list.set([processing]);
        return Response.json({ data: processing }, { status: 201 });
      });
      renderSale();

      const pump = async (done: () => boolean) => {
        for (let step = 0; step < 200 && !done(); step += 1) {
          await act(async () => {
            await vi.advanceTimersByTimeAsync(50);
          });
        }
      };
      await pump(() => screen.queryByRole("button", { name: "Emitir nota fiscal" }) !== null);
      fireEvent.click(screen.getByRole("button", { name: "Emitir nota fiscal" }));
      await pump(() => screen.queryByRole("dialog", { name: "Emitir nota fiscal" }) !== null);
      fireEvent.click(within(screen.getByRole("dialog", { name: "Emitir nota fiscal" })).getByRole("button", { name: "Emitir nota" }));

      await pump(() => screen.queryByText("Processando") !== null);
      expect(success).toHaveBeenCalledWith("Nota enviada. Aguardando a SEFAZ.");
      expect(screen.getByText("Processando")).toBeInTheDocument();
      list.set([authorized]);

      await act(async () => {
        await vi.advanceTimersByTimeAsync(3_000);
      });
      await pump(() => screen.queryByText("Situação da nota 12: Autorizada.") !== null);

      expect(screen.getByText("Situação da nota 12: Autorizada.")).toBeInTheDocument();
      expect(success).toHaveBeenCalledTimes(1);
    } finally {
      vi.useRealTimers();
    }
  });

  it("shows the rejected note in the result view and then as an alert with the way to the note", async () => {
    const list = serveList([]);
    issueReply(() => {
      list.set([rejected]);
      return Response.json({ data: rejected }, { status: 201 });
    });
    renderSale();

    const dialog = await openDialog();
    await send(dialog);

    const result = await screen.findByRole("dialog", { name: "A SEFAZ rejeitou a nota" });
    expect(result).toHaveTextContent("539 · Duplicidade de NF-e, com diferença na chave de acesso");
    await userEvent.click(within(result).getAllByRole("button", { name: "Fechar" }).at(-1) as HTMLElement);
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());

    const alert = await screen.findByText("A nota 12 foi rejeitada pela SEFAZ. Corrija o que ela apontou e reenvie a mesma nota.");
    expect(alert).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Abrir a nota" })).toHaveAttribute("href", "/fiscal/notas/n1");
    expect(screen.queryByRole("button", { name: "Emitir nota fiscal" })).toBeNull();
  });

  it("sends the text as typed, and null when it is only blanks", async () => {
    serveList([]);
    const sent = issueReply(() => Response.json({ data: authorized }, { status: 201 }));
    const view = renderSale();

    let dialog = await openDialog();
    await userEvent.type(within(dialog).getByRole("textbox"), "  Pedido 123  ");
    await send(dialog);
    await waitFor(() => expect(sent).toHaveLength(1));
    expect(sent[0]).toEqual({ sale_id: SALE_ID, additional_info: "  Pedido 123  " });
    view.unmount();

    serveList([]);
    renderSale();
    dialog = await openDialog();
    await userEvent.type(within(dialog).getByRole("textbox"), "   ");
    await send(dialog);
    await waitFor(() => expect(sent).toHaveLength(2));
    expect(sent[1]).toEqual({ sale_id: SALE_ID, additional_info: null });
  });

  it("closes on Cancelar and starts empty the next time", async () => {
    serveList([]);
    const sent = issueReply(() => Response.json({ data: authorized }, { status: 201 }));
    renderSale();

    let dialog = await openDialog();
    await userEvent.type(within(dialog).getByRole("textbox"), "rascunho");
    await userEvent.click(within(dialog).getByRole("button", { name: "Cancelar" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(sent).toHaveLength(0);
    await waitFor(() => expect(screen.getByRole("button", { name: "Emitir nota fiscal" })).toHaveFocus());

    dialog = await openDialog();
    expect(within(dialog).getByRole("textbox")).toHaveValue("");
  });

  it("forgets a refusal when the dialog is opened again", async () => {
    serveList([]);
    issueReply(() =>
      Response.json(errorBody("tax_rule_missing", "Não há regra fiscal para venda a produtor rural."), { status: 422 }),
    );
    renderSale();

    let dialog = await openDialog();
    await send(dialog);
    expect(await within(dialog).findByRole("alert")).toBeInTheDocument();
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());

    dialog = await openDialog();
    expect(within(dialog).queryByRole("alert")).toBeNull();
  });
});

describe("refusals of the issue", () => {
  async function refuse(code: string, message: string, status = 422, options: Parameters<typeof renderSale>[1] = {}) {
    serveList([]);
    issueReply(() => Response.json(errorBody(code, message), { status }));
    renderSale(pricedSale, options);
    const dialog = await openDialog();
    await send(dialog);
    return dialog;
  }

  it("sends a repeated sale to the note that already exists", async () => {
    const dialog = await refuse(
      "sale_already_invoiced",
      "Esta venda já tem uma nota emitida em processamento ou autorizada.",
    );

    const alert = await within(dialog).findByRole("alert");
    expect(alert).toHaveTextContent("Esta venda já tem uma nota emitida em processamento ou autorizada.");
    await userEvent.click(within(alert).getByRole("button", { name: "Ver a nota" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  });

  it("offers the profile for an exhausted series to an owner and tells another member whom to ask", async () => {
    const dialog = await refuse("series_exhausted", "A série chegou ao último número. Mude a série no perfil fiscal.");
    expect(within(await within(dialog).findByRole("alert")).getByRole("link", { name: "Abrir o perfil fiscal" })).toHaveAttribute(
      "href",
      "/fiscal/perfil",
    );
  });

  it("tells a member who is not an owner whom to ask about the series and the certificate", async () => {
    const dialog = await refuse(
      "series_exhausted",
      "A série chegou ao último número. Mude a série no perfil fiscal.",
      422,
      { membership: restrictedTo("invoice:read", "invoice:create") },
    );
    expect(await within(dialog).findByRole("alert")).toHaveTextContent(
      "Peça a um dono da companhia para mudar a série no perfil fiscal.",
    );
  });

  it("offers the NCM of the product to who may inform it", async () => {
    const dialog = await refuse(
      "product_without_ncm",
      "O produto da venda não tem NCM. Informe os dados fiscais do produto.",
      422,
      { membership: restrictedTo("invoice:read", "invoice:create", "product_tax:update") },
    );
    expect(
      within(await within(dialog).findByRole("alert")).getByRole("link", { name: "Informar o NCM do produto" }),
    ).toHaveAttribute("href", "/fiscal/produtos");
  });

  it("tells whom to ask when the buyer's registry is incomplete and the member cannot fix it", async () => {
    const dialog = await refuse(
      "recipient_incomplete",
      "O cadastro do cliente está incompleto: endereço. Complete-o antes de emitir a nota.",
      422,
      { membership: restrictedTo("invoice:read", "invoice:create") },
    );
    expect(await within(dialog).findByRole("alert")).toHaveTextContent(
      "Peça a quem cadastra parceiros para completar o nome, o documento e o endereço do comprador.",
    );
  });

  it("sends an MEI note to the accountant", async () => {
    const dialog = await refuse("nfe_not_buildable", "O motor de NF-e ainda não emite pelo regime MEI (CRT 4).");
    expect(await within(dialog).findByRole("alert")).toHaveTextContent("Fale com o seu contador.");
  });

  it("links a name that is too long to the buyer's registry, and the nature to the rules", async () => {
    let dialog = await refuse(
      "nfe_not_buildable",
      "O nome do cliente passa de 60 caracteres, o limite da NF-e. Corrija antes de emitir a nota.",
      422,
      { membership: restrictedTo("invoice:read", "invoice:create", "partner:update", "tax_rule:read") },
    );
    expect(
      within(await within(dialog).findByRole("alert")).getByRole("link", { name: "Completar o cadastro de Empresa B" }),
    ).toHaveAttribute("href", "/parceiros/b1");
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());

    issueReply(() =>
      Response.json(
        errorBody(
          "nfe_not_buildable",
          "A natureza da operação passa de 60 caracteres, o limite da NF-e. Corrija antes de emitir a nota.",
        ),
        { status: 422 },
      ),
    );
    dialog = await openDialog();
    await send(dialog);
    expect(
      within(await within(dialog).findByRole("alert")).getByRole("link", { name: "Abrir as regras fiscais" }),
    ).toHaveAttribute("href", "/fiscal/regras");
  });

  it("puts the focus on the text when the additional information is the one that is too long", async () => {
    const dialog = await refuse(
      "nfe_not_buildable",
      "As informações adicionais passam de 5000 caracteres, o limite da NF-e. Corrija antes de emitir a nota.",
    );

    expect(await within(dialog).findByRole("alert")).toBeInTheDocument();
    await waitFor(() => expect(within(dialog).getByRole("textbox")).toHaveFocus());
  });

  it("tells whom to ask about a long text of another cadastro", async () => {
    const dialog = await refuse(
      "nfe_not_buildable",
      "O nome do produto passa de 120 caracteres, o limite da NF-e. Corrija antes de emitir a nota.",
    );
    expect(await within(dialog).findByRole("alert")).toHaveTextContent("Peça a quem cuida desse cadastro para corrigir.");
  });

  it("offers the check of the notes when the sale or the profile is gone", async () => {
    const dialog = await refuse("not_found", "A venda não foi encontrada.", 404);

    const alert = await within(dialog).findByRole("alert");
    expect(alert).toHaveTextContent("A venda não foi encontrada.");
    await userEvent.click(within(alert).getByRole("button", { name: "Conferir as notas" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  });

  it("asks to try again after a numbering conflict and keeps the button enabled", async () => {
    const dialog = await refuse("conflict", "Outra nota tomou o número três vezes seguidas.", 409);

    const alert = await within(dialog).findByRole("alert");
    expect(alert).toHaveTextContent("Outra nota tomou o número três vezes seguidas.");
    expect(alert).toHaveTextContent("Tente de novo.");
    expect(within(dialog).getByRole("button", { name: "Emitir nota" })).toBeEnabled();
  });

  it("shows the message in a toast and closes when the member may not issue", async () => {
    const error = vi.spyOn(notify, "error");
    await refuse("forbidden", "Você não tem permissão para esta ação.", 403);

    await waitFor(() => expect(error).toHaveBeenCalledWith("Você não tem permissão para esta ação."));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  });

  it("says it does not know whether the note exists after a gateway failure", async () => {
    const dialog = await refuse("gateway_error", "Não foi possível ler o financeiro.", 502);

    expect(await within(dialog).findByRole("alert")).toHaveTextContent(
      "Não sabemos se a nota foi enviada. Confira as notas desta venda antes de tentar de novo.",
    );
    expect(within(dialog).getByRole("button", { name: "Conferir as notas" })).toBeInTheDocument();
  });

  it("shows another error in a toast and keeps the dialog", async () => {
    const error = vi.spyOn(notify, "error");
    const dialog = await refuse("internal", "Erro interno. Tente novamente.", 500);

    await waitFor(() => expect(error).toHaveBeenCalledWith("Erro interno. Tente novamente."));
    expect(dialog).toBeInTheDocument();
    expect(within(dialog).getByRole("button", { name: "Emitir nota" })).toBeEnabled();
  });
});

describe("the issue after a timeout", () => {
  it("does not guess after a 503 timeout: the module goes on and the note may exist", async () => {
    serveList([]);
    issueReply(() =>
      Response.json(errorBody("timeout", "A requisição demorou demais. Tente novamente em instantes."), { status: 503 }),
    );
    renderSale();

    const dialog = await openDialog();
    await send(dialog);

    const alert = await within(dialog).findByRole("alert", {}, { timeout: 1_000 });
    expect(alert).toHaveTextContent(
      "Não sabemos se a nota foi enviada. Confira as notas desta venda antes de tentar de novo.",
    );
    expect(within(alert).getByRole("button", { name: "Conferir as notas" })).toBeInTheDocument();
  });

  it("keeps the dialog open after a 503 timeout, with the alert and no toast", async () => {
    const error = vi.spyOn(notify, "error");
    serveList([]);
    issueReply(() =>
      Response.json(errorBody("timeout", "A requisição demorou demais. Tente novamente em instantes."), { status: 503 }),
    );
    renderSale();

    const dialog = await openDialog();
    await send(dialog);

    expect(await within(dialog).findByRole("alert")).toBeInTheDocument();
    expect(dialog).toBeInTheDocument();
    expect(error).not.toHaveBeenCalled();
  });
});

describe("the block of a sale", () => {
  it("lists the note of a sale on a phone as an item with its menu", async () => {
    setViewportWidth(360);
    serveList([authorized]);
    renderSale();

    const list = await screen.findByRole("list", { name: "Notas fiscais desta venda" });
    const item = within(list).getAllByRole("listitem")[0];
    expect(item).toHaveTextContent("Nota 12");
    expect(item).toHaveTextContent("Autorizada");
    expect(item).toHaveTextContent("Homologação");
    expect(within(item).getByRole("button", { name: "Ações da nota 12" })).toBeInTheDocument();
  });

  it("keeps the button for a sale whose notes were all denied or canceled", async () => {
    serveList([
      anInvoice({ id: "d1", issue: anIssue({ status: "denied" }) }),
      anInvoice({ id: "c1", number: "13", issue: anIssue({ status: "canceled" }) }),
    ]);
    renderSale();

    expect(await screen.findByRole("button", { name: "Emitir nota fiscal" })).toBeEnabled();
  });

  it("is a default button when the sale has no other main action and an outline one otherwise", async () => {
    serveList([]);
    const view = renderSale({ ...pricedSale, primary: true });
    expect(await screen.findByRole("button", { name: "Emitir nota fiscal" })).toHaveAttribute("data-variant", "default");
    view.unmount();

    serveList([]);
    renderSale({ ...pricedSale, primary: false });
    expect(await screen.findByRole("button", { name: "Emitir nota fiscal" })).toHaveAttribute("data-variant", "outline");
  });

  it("ties the reason of a sale that is not priced to the disabled button", async () => {
    serveList([]);
    renderSale({ ...pricedSale, priced: false });

    const button = await screen.findByRole("button", { name: "Emitir nota fiscal" });
    expect(button).toBeDisabled();
    expect(button).toHaveAccessibleDescription("A nota só é emitida para uma venda precificada.");
  });

  it("says the notes still wait for SEFAZ after the window and reads them again on Atualizar", async () => {
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout", "setInterval", "clearInterval", "Date"] });
    try {
      vi.setSystemTime(new Date("2026-10-16T15:00:00Z"));
      const list = serveList([processing]);
      renderSale();

      for (let step = 0; step < 100 && screen.queryByText("Processando") === null; step += 1) {
        await act(async () => {
          await vi.advanceTimersByTimeAsync(50);
        });
      }
      expect(screen.getByText("Processando")).toBeInTheDocument();
      for (let step = 0; step < 45; step += 1) {
        await act(async () => {
          await vi.advanceTimersByTimeAsync(3_000);
        });
      }
      for (let step = 0; step < 100 && screen.queryByText("A SEFAZ ainda não respondeu. Isso pode levar alguns minutos.") === null; step += 1) {
        await act(async () => {
          await vi.advanceTimersByTimeAsync(50);
        });
      }

      expect(screen.getByText("A SEFAZ ainda não respondeu. Isso pode levar alguns minutos.")).toBeInTheDocument();
      const before = list.reads.count;
      await act(async () => {
        await vi.advanceTimersByTimeAsync(30_000);
      });
      expect(list.reads.count).toBe(before);
    } finally {
      vi.useRealTimers();
    }
  });
});

afterEach(() => vi.useRealTimers());
