import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import type { OnUrlUpdateFunction } from "nuqs/adapters/testing";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { anInvoice, anIssue, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { restrictedTo } from "@/test/render";

import { lastQuery, renderPage, served, type Served } from "../test/helpers";
import { InvoicesPage } from "./invoices-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

type Invoice = ReturnType<typeof anInvoice>;

const issued = anInvoice({ id: "i1", number: "12", series: "1" });
const rejected = anInvoice({
  id: "i2",
  number: "11",
  recipient_name: null,
  issue: anIssue({ status: "rejected", environment: "production" }),
});
const receivedNote = anInvoice({
  id: "i3",
  direction: "received",
  number: "4821",
  series: null,
  issuer_name: "Agro Insumos Ltda",
  issuer_document: "98765432000110",
  recipient_name: null,
  recipient_document: null,
  operation: "input_purchase",
  operation_id: "ip1",
  issue: null,
  files: [{ kind: "received_pdf", content_type: "application/pdf", size: 310_000 }],
});
const linkedByHand = { id: "ip1", purchased_on: "2026-10-12", status: "registered", opened_from_note: false } as const;

function serveInvoices(
  pick: (query: URLSearchParams) => Invoice[],
  { rejectedCount = 0, processingCount = 0 }: { rejectedCount?: number; processingCount?: number } = {},
): Served {
  const record = served();
  server.use(
    http.get("/invoices", ({ request, response }) => {
      const query = new URL(request.url).searchParams;
      if (query.get("per_page") === "1" && query.get("direction") === "issued" && query.get("status")) {
        const total = query.get("status") === "rejected" ? rejectedCount : processingCount;
        return response(200).json({ data: [], meta: { page: 1, per_page: 1, total } });
      }
      record.queries.push(query);
      const rows = pick(query);
      return response(200).json({ data: rows, meta: { page: 1, per_page: 20, total: rows.length } });
    }),
  );
  return record;
}

beforeEach(() => {
  vi.useFakeTimers({ toFake: ["Date"] });
  vi.setSystemTime(new Date("2026-10-16T15:00:00Z"));
});

afterEach(() => vi.useRealTimers());

describe("InvoicesPage", () => {
  it("shows the remark of a note recorded after its month was closed", async () => {
    const remark = "Nota de 09/2026 lançada depois do fechamento.";
    serveInvoices(() => [anInvoice({ id: "late", direction: "received", issue: null, late_remark: remark })]);
    renderPage(<InvoicesPage />);

    expect((await screen.findAllByText(remark)).length).toBeGreaterThan(0);
  });

  it("shows ForbiddenState without invoice:read", () => {
    renderPage(<InvoicesPage />, { membership: restrictedTo("tax_rule:read") });

    expect(screen.getByRole("heading", { name: "Sem permissão para ver esta página" })).toBeInTheDocument();
  });

  it("lists issued and received notes for the last 30 days", async () => {
    const record = serveInvoices(() => [issued, rejected, receivedNote]);
    renderPage(<InvoicesPage />, { membership: restrictedTo("invoice:read", "sale:read") });

    const table = await screen.findByRole("table", { name: "Lista de notas fiscais" });
    const rows = within(table).getAllByRole("row");
    expect(within(rows[1]).getByRole("link", { name: "Nota 12, série 1" })).toHaveAttribute("href", "/fiscal/notas/i1");
    expect(rows[1]).toHaveTextContent("Série 1");
    expect(rows[1]).toHaveTextContent("NF-e");
    expect(rows[1]).toHaveTextContent("Emitida");
    expect(rows[1]).toHaveTextContent("Empresa B");
    expect(rows[1]).toHaveTextContent("529.982.247-25");
    expect(rows[1]).toHaveTextContent("14/10/2026");
    expect(rows[1]).toHaveTextContent("R$ 78.000,00");
    expect(rows[1]).toHaveTextContent("Autorizada");
    expect(rows[1]).toHaveTextContent("Homologação");
    expect(within(rows[1]).getByRole("link", { name: "Venda" })).toHaveAttribute(
      "href",
      "/comercial/vendas/01960000-0000-7000-8000-0000000000e9",
    );
    expect(rows[2]).toHaveTextContent("Cliente removido");
    expect(rows[2]).toHaveTextContent("Rejeitada");
    expect(rows[3]).toHaveTextContent("Recebida");
    expect(rows[3]).toHaveTextContent("Agro Insumos Ltda");
    expect(rows[3]).toHaveTextContent("98.765.432/0001-10");
    expect(within(rows[3]).queryByRole("link", { name: "Compra de insumos" })).toBeNull();
    expect(rows[3]).toHaveTextContent("Compra de insumos");
    expect(screen.getByText("3 notas")).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Anexar nota recebida" })).toBeNull();

    const query = lastQuery(record);
    expect(query.get("from")).toBe("2026-09-17");
    expect(query.get("to")).toBe("2026-10-16");
    expect(query.get("per_page")).toBe("20");
  });

  it("offers the attach to who may create notes", async () => {
    serveInvoices(() => []);
    renderPage(<InvoicesPage />);

    expect(await screen.findByRole("heading", { name: "Nenhuma nota ainda" })).toBeInTheDocument();
    expect(screen.getAllByRole("link", { name: "Anexar nota recebida" })[0]).toHaveAttribute(
      "href",
      "/fiscal/notas/anexar",
    );
  });

  it("shows the attention strip and filters to its cases", async () => {
    const onUrlUpdate = vi.fn<OnUrlUpdateFunction>();
    const record = serveInvoices(() => [rejected], { rejectedCount: 2, processingCount: 1 });
    renderPage(<InvoicesPage />, { onUrlUpdate });

    const title = await screen.findByRole("heading", { name: "Notas que precisam de você" });
    const alert = title.closest("[data-slot=alert]") as HTMLElement;
    expect(alert).toHaveTextContent("2 notas foram rejeitadas e esperam correção.");
    expect(alert).toHaveTextContent("1 nota ainda espera a resposta da SEFAZ.");

    await userEvent.click(within(alert).getAllByRole("button", { name: "Ver notas" })[0]);

    await waitFor(() => expect(lastQuery(record).get("status")).toBe("rejected"));
    expect(lastQuery(record).get("direction")).toBe("issued");
    expect(lastQuery(record).get("from")).toBeNull();
    const url = new URLSearchParams(onUrlUpdate.mock.lastCall?.[0].queryString);
    expect(url.get("situacao")).toBe("rejected");
    expect(url.get("sentido")).toBe("issued");
    expect(url.get("periodo")).toBe("todos");
    await waitFor(() =>
      expect(alert).not.toHaveTextContent("2 notas foram rejeitadas e esperam correção."),
    );
  });

  it("draws no strip when nothing needs attention", async () => {
    serveInvoices(() => [issued]);
    renderPage(<InvoicesPage />);

    await screen.findByRole("table");
    expect(screen.queryByRole("heading", { name: "Notas que precisam de você" })).toBeNull();
  });

  it("disables the situation for received notes and filters by direction", async () => {
    const record = serveInvoices(() => [receivedNote]);
    renderPage(<InvoicesPage />, { searchParams: "?situacao=rejected" });

    await screen.findByRole("table");
    expect(lastQuery(record).get("status")).toBe("rejected");
    await userEvent.click(screen.getByRole("combobox", { name: "Sentido: Todas" }));
    await userEvent.click(await screen.findByRole("option", { name: "Recebidas" }));

    await waitFor(() => expect(lastQuery(record).get("direction")).toBe("received"));
    expect(lastQuery(record).get("status")).toBeNull();
    const situation = screen.getByRole("combobox", { name: "Situação: Todas" });
    expect(situation).toBeDisabled();
    expect(situation).toHaveAccessibleDescription("Só as notas emitidas têm situação.");
  });

  it("applies the document only when it is complete", async () => {
    const record = serveInvoices(() => [issued]);
    renderPage(<InvoicesPage />);

    await screen.findByRole("table");
    await userEvent.click(await screen.findByRole("button", { name: /^Mais filtros/ }));
    const document = await screen.findByRole("textbox", { name: "CPF ou CNPJ do cliente ou fornecedor" });
    await userEvent.type(document, "529982");
    await userEvent.tab();
    expect(screen.getByText("Documento incompleto. Um CPF tem 11 caracteres e um CNPJ tem 14.")).toBeInTheDocument();
    expect(lastQuery(record).get("document")).toBeNull();

    await userEvent.type(document, "24725");
    await waitFor(() => expect(lastQuery(record).get("document")).toBe("52998224725"));
    expect(document).toHaveValue("529.982.247-25");
    expect(screen.queryByText("Documento incompleto. Um CPF tem 11 caracteres e um CNPJ tem 14.")).toBeNull();
  });

  it("keeps the operation chip from the URL and removes it", async () => {
    const record = serveInvoices(() => [issued]);
    renderPage(<InvoicesPage />, { searchParams: "?operacao=sale&operacao_id=s1" });

    await screen.findByRole("table");
    expect(lastQuery(record).get("operation")).toBe("sale");
    expect(lastQuery(record).get("operation_id")).toBe("s1");
    await userEvent.click(screen.getByRole("button", { name: "Só desta venda (remover filtro)" }));

    await waitFor(() => expect(lastQuery(record).get("operation")).toBeNull());
  });

  it("shows the filtered empty state and clears every filter", async () => {
    const record = serveInvoices((query) => (query.get("kind") === "cte" ? [] : [issued]));
    renderPage(<InvoicesPage />, { searchParams: "?especie=cte&periodo=todos" });

    expect(await screen.findByRole("heading", { name: "Nada encontrado" })).toBeInTheDocument();
    expect(screen.getByText("Nenhuma nota corresponde aos filtros.")).toBeInTheDocument();
    await userEvent.click(screen.getAllByRole("button", { name: "Limpar filtros" })[0]);

    await waitFor(() => expect(lastQuery(record).get("kind")).toBeNull());
    expect(lastQuery(record).get("from")).toBe("2026-09-17");
  });

  it("shows the API's message with a retry when the list fails", async () => {
    server.use(
      http.get("/invoices", ({ response }) =>
        response(502).json(errorBody("gateway_error", "Não foi possível ler o financeiro.")),
      ),
    );
    renderPage(<InvoicesPage />);

    expect(await screen.findByText("Não foi possível ler o financeiro.", {}, { timeout: 10_000 })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Tentar de novo" })).toBeInTheDocument();
  });

  it("offers the actions each note allows", async () => {
    serveInvoices(() => [issued, receivedNote]);
    renderPage(<InvoicesPage />);

    await userEvent.click(await screen.findByRole("button", { name: "Ações da nota 12" }));
    let menu = await screen.findByRole("menu");
    expect(within(menu).getByRole("menuitem", { name: "Ver nota" })).toBeInTheDocument();
    expect(within(menu).getByRole("menuitem", { name: "Baixar XML" })).toBeInTheDocument();
    expect(within(menu).getByRole("menuitem", { name: "Baixar DANFE (PDF)" })).toBeInTheDocument();
    expect(within(menu).getByRole("menuitem", { name: "Ver a venda" })).toBeInTheDocument();
    expect(within(menu).queryByRole("menuitem", { name: "Remover" })).toBeNull();
    expect(within(menu).queryByRole("menuitem", { name: "Editar" })).toBeNull();
    await userEvent.keyboard("{Escape}");

    await userEvent.click(screen.getByRole("button", { name: "Ações da nota 4821" }));
    menu = await screen.findByRole("menu");
    expect(within(menu).getByRole("menuitem", { name: "Baixar PDF" })).toBeInTheDocument();
    expect(within(menu).queryByRole("menuitem", { name: "Baixar XML" })).toBeNull();
    expect(within(menu).getByRole("menuitem", { name: "Editar" })).toHaveAttribute("href", "/fiscal/notas/i3/editar");
    expect(within(menu).getByRole("menuitem", { name: "Ver histórico" })).toHaveAttribute(
      "href",
      "/auditoria/alteracoes?entidade=invoice&registro=i3",
    );
    expect(within(menu).getByRole("menuitem", { name: "Remover" })).toBeInTheDocument();
  });

  it("removes a received note after the confirmation", async () => {
    const success = vi.spyOn(notify, "success");
    const row = { ...receivedNote, retained_until: "2031-12-31", retention_ended: false };
    let rows = [issued, row];
    serveInvoices(() => rows);
    server.use(
      http.get("/invoices/{id}", ({ response }) =>
        response(200).json({ data: { ...row, input_purchase: linkedByHand } }),
      ),
      http.delete("/invoices/{id}", ({ response }) => {
        rows = [issued];
        return response(200).json({ data: { ...receivedNote, deleted_at: "2026-10-16T15:00:00Z" } });
      }),
    );
    renderPage(<InvoicesPage />);

    await userEvent.click(await screen.findByRole("button", { name: "Ações da nota 4821" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Remover" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Remover a nota 4821?" });
    await waitFor(() =>
      expect(dialog).toHaveTextContent(
        "Ela sai da lista e fica sem vínculo. Os arquivos ficam guardados até 31/12/2031. Até lá, importar ou anexar a nota de novo a traz de volta com os arquivos que já tinha, sem vínculo.",
      ),
    );
    await userEvent.click(within(dialog).getByRole("button", { name: "Remover" }));

    await waitFor(() => expect(success).toHaveBeenCalledWith("Nota removida."));
    await waitFor(() => expect(screen.queryByRole("button", { name: "Ações da nota 4821" })).toBeNull());
  });

  it.each<[string, Partial<Invoice>]>([
    ["linked to it", { operation: "purchase", operation_id: "p1" }],
    ["with the link on its way", { operation: null, operation_id: null }],
  ])("says that the purchase of a note %s stays, reading the note only when it is to be removed", async (_case, link) => {
    const row = { ...receivedNote, ...link };
    const purchase = { id: "p1", purchased_on: "2026-10-12", status: "priced", opened_from_note: true };
    const detail = { ...row, purchase };
    let reads = 0;
    let release = () => {};
    const held = new Promise<void>((resolve) => {
      release = resolve;
    });
    serveInvoices(() => [row]);
    server.use(
      http.get("/invoices/{id}", async ({ response }) => {
        reads += 1;
        await held;
        return response(200).json({ data: detail });
      }),
    );
    renderPage(<InvoicesPage />);

    await userEvent.click(await screen.findByRole("button", { name: "Ações da nota 4821" }));
    expect(reads).toBe(0);
    await userEvent.click(await screen.findByRole("menuitem", { name: "Remover" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Remover a nota 4821?" });
    const remove = within(dialog).getByRole("button", { name: "Remover" });
    expect(within(dialog).getByRole("status")).toHaveTextContent("Conferindo se esta nota tem uma compra…");
    expect(remove).toBeDisabled();
    release();

    expect(await within(dialog).findByText(/^A compra desta nota continua valendo: o grão e a conta não mudam/)).toBeInTheDocument();
    expect(within(dialog).getByRole("link", { name: "Ver a compra" })).toHaveAttribute("href", "/comercial/compras/p1");
    expect(remove).toBeEnabled();
  });

  it("still removes a note that couldn't be read again", async () => {
    const success = vi.spyOn(notify, "success");
    const free = { ...receivedNote, operation: null, operation_id: null };
    serveInvoices(() => [free]);
    server.use(
      http.get("/invoices/{id}", ({ response }) =>
        response(500).json(errorBody("internal", "Erro interno. Tente novamente.")),
      ),
      http.delete("/invoices/{id}", ({ response }) => response(200).json({ data: free })),
    );
    renderPage(<InvoicesPage />);

    await userEvent.click(await screen.findByRole("button", { name: "Ações da nota 4821" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Remover" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Remover a nota 4821?" });
    const remove = within(dialog).getByRole("button", { name: "Remover" });
    await waitFor(() => expect(remove).toBeEnabled());
    await userEvent.click(remove);

    await waitFor(() => expect(success).toHaveBeenCalledWith("Nota removida."));
  });

  it("keeps the confirmation open with invoice_issued", async () => {
    serveInvoices(() => [receivedNote]);
    server.use(
      http.get("/invoices/{id}", ({ response }) =>
        response(200).json({ data: { ...receivedNote, input_purchase: linkedByHand } }),
      ),
      http.delete("/invoices/{id}", ({ response }) =>
        response(422).json(
          errorBody("invoice_issued", "Uma nota emitida não muda nem é removida. Para desfazê-la, cancele-a."),
        ),
      ),
    );
    renderPage(<InvoicesPage />);

    await userEvent.click(await screen.findByRole("button", { name: "Ações da nota 4821" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Remover" }));
    const dialog = await screen.findByRole("alertdialog");
    await waitFor(() => expect(within(dialog).getByRole("button", { name: "Remover" })).toBeEnabled());
    await userEvent.click(within(dialog).getByRole("button", { name: "Remover" }));

    expect(await within(dialog).findByRole("alert")).toHaveTextContent(
      "Uma nota emitida não muda nem é removida. Para desfazê-la, cancele-a.",
    );
  });

  it("downloads the XML through the API", async () => {
    const createObjectURL = vi.fn(() => "blob:nota");
    vi.stubGlobal("URL", Object.assign(URL, { createObjectURL, revokeObjectURL: vi.fn() }));
    serveInvoices(() => [issued]);
    let asked = false;
    server.use(
      http.get("/invoices/{id}/xml", () => {
        asked = true;
        return new Response("<xml/>", {
          headers: { "Content-Type": "application/xml", "Content-Disposition": 'attachment; filename="nota.xml"' },
        });
      }),
    );
    renderPage(<InvoicesPage />);

    await userEvent.click(await screen.findByRole("button", { name: "Ações da nota 12" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Baixar XML" }));

    await waitFor(() => expect(asked).toBe(true));
    expect(await screen.findByText("Arquivo baixado.")).toBeInTheDocument();
  });

  it("shows each note as a list item on a phone", async () => {
    const { setViewportWidth } = await import("@/test/match-media");
    setViewportWidth(360);
    serveInvoices(() => [issued]);
    renderPage(<InvoicesPage />);

    const list = await screen.findByRole("list", { name: "Lista de notas fiscais" });
    expect(within(list).getByRole("link", { name: "Nota 12 · série 1" })).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Filtros" }));
    const sheet = await screen.findByRole("dialog", { name: "Filtros" });
    expect(within(sheet).getByRole("textbox", { name: "CPF ou CNPJ do cliente ou fornecedor" })).toBeInTheDocument();
  });
});
