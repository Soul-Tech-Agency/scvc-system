import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import type { OnUrlUpdateFunction } from "nuqs/adapters/testing";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { anInvoice, anIssue, errorBody } from "@/test/factories";
import { setViewportWidth } from "@/test/match-media";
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
const processingNote = anInvoice({
  id: "i4",
  number: "13",
  issue: anIssue({ status: "processing", environment: "production" }),
});
const deniedNote = anInvoice({
  id: "i5",
  number: "14",
  issue: anIssue({ status: "denied", environment: "production" }),
});
const canceledNote = anInvoice({
  id: "i6",
  number: "15",
  issue: anIssue({ status: "canceled", environment: "production" }),
});
const receivedBoth = anInvoice({
  id: "i3",
  direction: "received",
  number: "4821",
  series: null,
  issuer_name: "Agro Insumos Ltda",
  issuer_document: "98765432000110",
  recipient_name: null,
  recipient_document: null,
  operation: "freight",
  operation_id: "f1",
  issue: null,
  files: [
    { kind: "received_xml", content_type: "application/xml", size: 12_000 },
    { kind: "received_pdf", content_type: "application/pdf", size: 310_000 },
  ],
});

function serveInvoices(
  pick: (query: URLSearchParams) => Invoice[],
  counts: { rejected?: number; processing?: number; hold?: Promise<void> } = {},
): Served {
  const record = served();
  server.use(
    http.get("/invoices", async ({ request, response }) => {
      const query = new URL(request.url).searchParams;
      if (query.get("per_page") === "1" && query.get("direction") === "issued" && query.get("status")) {
        await counts.hold;
        const total = query.get("status") === "rejected" ? (counts.rejected ?? 0) : (counts.processing ?? 0);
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

describe("InvoicesPage attention strip", () => {
  it("uses the singular for one rejected note and shows a single line", async () => {
    serveInvoices(() => [issued], { rejected: 1, processing: 0 });
    renderPage(<InvoicesPage />);

    const title = await screen.findByRole("heading", { name: "Notas que precisam de você" });
    const strip = title.closest("[data-slot=alert]") as HTMLElement;
    expect(strip).toHaveTextContent("1 nota foi rejeitada pela SEFAZ e espera correção.");
    expect(strip).not.toHaveTextContent("ainda espera");
    expect(strip).toHaveAttribute("role", "status");
  });

  it("uses the singular for one processing note and filters to it with the whole history", async () => {
    const onUrlUpdate = vi.fn<OnUrlUpdateFunction>();
    const record = serveInvoices(() => [processingNote], { rejected: 0, processing: 1 });
    renderPage(<InvoicesPage />, { onUrlUpdate });

    const title = await screen.findByRole("heading", { name: "Notas que precisam de você" });
    const strip = title.closest("[data-slot=alert]") as HTMLElement;
    expect(strip).toHaveTextContent("1 nota ainda espera a resposta da SEFAZ.");
    await userEvent.click(within(strip).getByRole("button", { name: "Ver notas" }));

    await waitFor(() => expect(lastQuery(record).get("status")).toBe("processing"));
    const url = new URLSearchParams(onUrlUpdate.mock.lastCall?.[0].queryString);
    expect(url.get("situacao")).toBe("processing");
    expect(url.get("sentido")).toBe("issued");
    expect(url.get("periodo")).toBe("todos");
    expect(lastQuery(record).get("from")).toBeNull();
  });

  it("hides only the line of the situation the list is already filtered to", async () => {
    serveInvoices(() => [processingNote], { rejected: 3, processing: 2 });
    renderPage(<InvoicesPage />, { searchParams: "?situacao=rejected&sentido=issued&periodo=todos" });

    const title = await screen.findByRole("heading", { name: "Notas que precisam de você" });
    const strip = title.closest("[data-slot=alert]") as HTMLElement;
    expect(strip).toHaveTextContent("2 notas ainda esperam a resposta da SEFAZ.");
    expect(strip).not.toHaveTextContent("rejeitadas");
  });

  it("draws no strip when the list is already filtered to the only case", async () => {
    serveInvoices(() => [processingNote], { rejected: 2, processing: 0 });
    renderPage(<InvoicesPage />, { searchParams: "?situacao=rejected&sentido=issued&periodo=todos" });

    await screen.findByRole("table");
    expect(screen.queryByRole("heading", { name: "Notas que precisam de você" })).toBeNull();
  });

  it("keeps the table in its skeleton until the counts arrive", async () => {
    let release: () => void = () => undefined;
    const hold = new Promise<void>((resolve) => {
      release = resolve;
    });
    serveInvoices(() => [issued], { rejected: 1, hold });
    renderPage(<InvoicesPage />);

    expect(screen.getByRole("heading", { level: 1, name: "Notas" })).toBeInTheDocument();
    await waitFor(() => expect(screen.getAllByRole("status").length).toBeGreaterThan(0));
    expect(screen.queryByRole("link", { name: "Nota 12, série 1" })).toBeNull();
    expect(screen.queryByRole("heading", { name: "Nada encontrado" })).toBeNull();
    release();

    expect(await screen.findByRole("link", { name: "Nota 12, série 1" })).toBeInTheDocument();
    expect(screen.getByRole("heading", { name: "Notas que precisam de você" })).toBeInTheDocument();
  });

  it("counts the whole company, not the filters of the list", async () => {
    const record = served();
    server.use(
      http.get("/invoices", ({ request, response }) => {
        const query = new URL(request.url).searchParams;
        record.queries.push(query);
        const attention = query.get("per_page") === "1";
        return response(200).json({
          data: [],
          meta: { page: 1, per_page: attention ? 1 : 20, total: attention ? 1 : 0 },
        });
      }),
    );
    renderPage(<InvoicesPage />, { searchParams: "?especie=cte&documento=52998224725" });

    await screen.findByRole("heading", { name: "Notas que precisam de você" });
    const counts = record.queries.filter((query) => query.get("per_page") === "1");
    expect(counts.length).toBeGreaterThanOrEqual(2);
    for (const query of counts) {
      expect(query.get("direction")).toBe("issued");
      expect(query.get("kind")).toBeNull();
      expect(query.get("document")).toBeNull();
      expect(query.get("from")).toBeNull();
      expect(query.get("to")).toBeNull();
    }
    expect(counts.map((query) => query.get("status")).sort()).toEqual(["processing", "rejected"]);
  });
});

describe("InvoicesPage filters", () => {
  it("shows the whole history when the period is Todo o período", async () => {
    const record = serveInvoices(() => [issued]);
    renderPage(<InvoicesPage />, { searchParams: "?periodo=todos" });

    await screen.findByRole("table");
    expect(lastQuery(record).get("from")).toBeNull();
    expect(lastQuery(record).get("to")).toBeNull();
  });

  it("labels the period trigger with the default preset", async () => {
    serveInvoices(() => [issued]);
    renderPage(<InvoicesPage />);

    await screen.findByRole("table");
    expect(screen.getByRole("button", { name: /Período: Últimos 30 dias/ })).toBeInTheDocument();
    expect(screen.getByRole("combobox", { name: "Sentido: Todas" })).toBeInTheDocument();
    expect(screen.getByRole("combobox", { name: "Situação: Todas" })).toBeInTheDocument();
    expect(screen.queryByRole("combobox", { name: "Espécie: Todas" })).not.toBeInTheDocument();
    await userEvent.click(await screen.findByRole("button", { name: /^Mais filtros/ }));
    expect(screen.getByRole("combobox", { name: "Espécie: Todas" })).toBeInTheDocument();
  });

  it("goes back to page 1 when a filter changes", async () => {
    const onUrlUpdate = vi.fn<OnUrlUpdateFunction>();
    serveInvoices(() => [issued]);
    renderPage(<InvoicesPage />, { searchParams: "?pagina=3", onUrlUpdate });

    await userEvent.click(await screen.findByRole("button", { name: /^Mais filtros/ }));
    await userEvent.click(await screen.findByRole("combobox", { name: "Espécie: Todas" }));
    await userEvent.click(await screen.findByRole("option", { name: "CT-e" }));

    await waitFor(() => expect(onUrlUpdate).toHaveBeenCalled());
    const url = new URLSearchParams(onUrlUpdate.mock.lastCall?.[0].queryString);
    expect(url.get("especie")).toBe("cte");
    expect(url.get("pagina")).toBeNull();
  });

  it("names the chip of each kind of link", async () => {
    for (const [operation, label] of [
      ["purchase", "Só desta compra"],
      ["input_purchase", "Só desta compra de insumos"],
      ["freight", "Só deste frete"],
    ] as const) {
      serveInvoices(() => [receivedBoth]);
      const view = renderPage(<InvoicesPage />, { searchParams: `?operacao=${operation}&operacao_id=x1` });
      expect(await screen.findByRole("button", { name: `${label} (remover filtro)` })).toBeInTheDocument();
      view.unmount();
    }
  });

  it("ignores a link filter that lacks the id", async () => {
    const record = serveInvoices(() => [issued]);
    renderPage(<InvoicesPage />, { searchParams: "?operacao=sale" });

    await screen.findByRole("table");
    expect(lastQuery(record).get("operation")).toBeNull();
    expect(lastQuery(record).get("operation_id")).toBeNull();
    expect(screen.queryByRole("button", { name: /remover filtro/ })).toBeNull();
  });

  it("accepts an alphanumeric CNPJ in the document filter", async () => {
    const record = serveInvoices(() => [issued]);
    renderPage(<InvoicesPage />);

    await screen.findByRole("table");
    await userEvent.click(await screen.findByRole("button", { name: /^Mais filtros/ }));
    const document = await screen.findByRole("textbox", { name: "CPF ou CNPJ do cliente ou fornecedor" });
    await userEvent.type(document, "12abc34501de35");

    await waitFor(() => expect(lastQuery(record).get("document")).toBe("12ABC34501DE35"));
    expect(document).toHaveValue("12.ABC.345/01DE-35");
  });

  it("clears the document and the message when the field is emptied", async () => {
    const record = serveInvoices(() => [issued]);
    renderPage(<InvoicesPage />, { searchParams: "?documento=52998224725" });

    await screen.findByRole("table");
    await userEvent.click(await screen.findByRole("button", { name: /^Mais filtros/ }));
    const document = await screen.findByRole("textbox", { name: "CPF ou CNPJ do cliente ou fornecedor" });
    expect(document).toHaveValue("529.982.247-25");
    await userEvent.clear(document);

    await waitFor(() => expect(lastQuery(record).get("document")).toBeNull());
    expect(screen.queryByText(/Documento incompleto/)).toBeNull();
  });

  it("restores the default period when every filter is cleared", async () => {
    const record = serveInvoices(() => [issued]);
    renderPage(<InvoicesPage />, { searchParams: "?periodo=todos&sentido=issued" });

    await screen.findByRole("table");
    expect(lastQuery(record).get("from")).toBeNull();
    await userEvent.click(screen.getAllByRole("button", { name: "Limpar filtros" })[0]);

    await waitFor(() => expect(lastQuery(record).get("from")).toBe("2026-09-17"));
    expect(lastQuery(record).get("direction")).toBeNull();
  });
});

describe("InvoicesPage rows", () => {
  it("offers no download for a note still processing, denied, or with no files", async () => {
    serveInvoices(() => [processingNote, deniedNote]);
    renderPage(<InvoicesPage />);

    await userEvent.click(await screen.findByRole("button", { name: "Ações da nota 13" }));
    let menu = await screen.findByRole("menu");
    expect(within(menu).getByRole("menuitem", { name: "Ver nota" })).toBeInTheDocument();
    expect(within(menu).queryByRole("menuitem", { name: /Baixar/ })).toBeNull();
    await userEvent.keyboard("{Escape}");

    await userEvent.click(screen.getByRole("button", { name: "Ações da nota 14" }));
    menu = await screen.findByRole("menu");
    expect(within(menu).queryByRole("menuitem", { name: /Baixar/ })).toBeNull();
  });

  it("offers the XML and the DANFE of a canceled note too", async () => {
    serveInvoices(() => [canceledNote]);
    renderPage(<InvoicesPage />);

    await userEvent.click(await screen.findByRole("button", { name: "Ações da nota 15" }));
    const menu = await screen.findByRole("menu");
    expect(within(menu).getByRole("menuitem", { name: "Baixar XML" })).toBeInTheDocument();
    expect(within(menu).getByRole("menuitem", { name: "Baixar DANFE (PDF)" })).toBeInTheDocument();
  });

  it("offers both files of a received note and the link of its operation", async () => {
    serveInvoices(() => [receivedBoth]);
    renderPage(<InvoicesPage />);

    await userEvent.click(await screen.findByRole("button", { name: "Ações da nota 4821" }));
    const menu = await screen.findByRole("menu");
    expect(within(menu).getByRole("menuitem", { name: "Baixar XML" })).toBeInTheDocument();
    expect(within(menu).getByRole("menuitem", { name: "Baixar PDF" })).toBeInTheDocument();
    expect(within(menu).getByRole("menuitem", { name: "Ver o frete" })).toHaveAttribute("href", "/financeiro/fretes/f1");
    expect(within(menu).queryByRole("menuitem", { name: "Baixar DANFE (PDF)" })).toBeNull();
  });

  it("shows the operation as plain text when the member may not open it", async () => {
    serveInvoices(() => [issued]);
    renderPage(<InvoicesPage />, { membership: restrictedTo("invoice:read") });

    const table = await screen.findByRole("table", { name: "Lista de notas fiscais" });
    const row = within(table).getAllByRole("row")[1];
    expect(row).toHaveTextContent("Venda");
    expect(within(row).queryByRole("link", { name: "Venda" })).toBeNull();
    await userEvent.click(within(row).getByRole("button", { name: "Ações da nota 12" }));
    expect(within(await screen.findByRole("menu")).queryByRole("menuitem", { name: "Ver a venda" })).toBeNull();
  });

  it("shows a dash in the situation of a received note and the Sem operação badge for a loose one", async () => {
    serveInvoices(() => [{ ...receivedBoth, operation: null, operation_id: null }]);
    renderPage(<InvoicesPage />);

    const table = await screen.findByRole("table", { name: "Lista de notas fiscais" });
    const cells = within(within(table).getAllByRole("row")[1]).getAllByRole("cell");
    expect(cells.filter((cell) => cell.textContent?.startsWith("—")).length).toBeGreaterThanOrEqual(1);
    expect(cells.some((cell) => cell.textContent === "Sem operação")).toBe(true);
  });

  it("shows the production situation without the homologation mark", async () => {
    serveInvoices(() => [processingNote]);
    renderPage(<InvoicesPage />);

    const table = await screen.findByRole("table", { name: "Lista de notas fiscais" });
    const row = within(table).getAllByRole("row")[1];
    expect(row).toHaveTextContent("Processando");
    expect(row).not.toHaveTextContent("Homologação");
  });

  it("shows the marks and Sem operação on a phone row (design import.md 10)", async () => {
    setViewportWidth(360);
    serveInvoices(() => [
      { ...receivedBoth, operation: null, operation_id: null, source: "xml", signature: "invalid" } as typeof receivedBoth,
    ]);
    renderPage(<InvoicesPage />);

    const list = await screen.findByRole("list", { name: "Lista de notas fiscais" });
    const item = within(list).getAllByRole("listitem")[0];
    expect(item).toHaveTextContent("Assinatura não verificada");
    expect(item).toHaveTextContent("Sem operação");
  });

  it("shows a received note on a phone with its direction and no situation", async () => {
    setViewportWidth(360);
    serveInvoices(() => [receivedBoth]);
    renderPage(<InvoicesPage />);

    const list = await screen.findByRole("list", { name: "Lista de notas fiscais" });
    const item = within(list).getAllByRole("listitem")[0];
    expect(item).toHaveTextContent("Nota 4821");
    expect(item).toHaveTextContent("Recebida");
    expect(item).toHaveTextContent("Agro Insumos Ltda");
    expect(item).not.toHaveTextContent("Autorizada");
  });
});

describe("InvoicesPage states", () => {
  it("does not offer the attach in the empty state to a member without invoice:create", async () => {
    serveInvoices(() => []);
    renderPage(<InvoicesPage />, { membership: restrictedTo("invoice:read") });

    expect(await screen.findByRole("heading", { name: "Nenhuma nota ainda" })).toBeInTheDocument();
    expect(screen.getByText("As notas que você emitir pelas vendas e as que anexar aparecem aqui.")).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Anexar nota recebida" })).toBeNull();
  });

  it("shows ForbiddenState when the API refuses the list with 403", async () => {
    server.use(
      http.get("/invoices", ({ response }) =>
        response(403).json(errorBody("forbidden", "Você não tem permissão para esta ação.")),
      ),
    );
    renderPage(<InvoicesPage />);

    expect(await screen.findByRole("heading", { name: "Sem permissão para ver esta página" })).toBeInTheDocument();
  });

  it("describes the page and counts the notes", async () => {
    serveInvoices(() => [issued, processingNote]);
    renderPage(<InvoicesPage />);

    await screen.findByRole("table");
    expect(
      screen.getByText(
        "As notas que você emite pelas vendas e as que recebe e anexa. Para emitir uma nota, abra a venda e use Emitir nota fiscal.",
      ),
    ).toBeInTheDocument();
    expect(screen.getByText("2 notas")).toBeInTheDocument();
  });

  it("keeps the removal open with an Atualizar when the note changed meanwhile", async () => {
    serveInvoices(() => [receivedBoth]);
    server.use(
      http.delete("/invoices/{id}", ({ response }) =>
        response(409).json(errorBody("conflict", "A nota mudou ao mesmo tempo. Atualize e tente de novo.")),
      ),
    );
    renderPage(<InvoicesPage />);

    await userEvent.click(await screen.findByRole("button", { name: "Ações da nota 4821" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Remover" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Remover a nota 4821?" });
    await userEvent.click(within(dialog).getByRole("button", { name: "Remover" }));

    const alert = await within(dialog).findByRole("alert");
    expect(alert).toHaveTextContent("A nota mudou ao mesmo tempo. Atualize e tente de novo.");
    expect(within(alert).getByRole("button", { name: "Atualizar" })).toBeInTheDocument();
  });

  it("cancels the removal with no request and gives the focus back to the menu button", async () => {
    serveInvoices(() => [receivedBoth]);
    let called = false;
    server.use(
      http.delete("/invoices/{id}", ({ response }) => {
        called = true;
        return response(200).json({ data: receivedBoth });
      }),
    );
    renderPage(<InvoicesPage />);

    const trigger = await screen.findByRole("button", { name: "Ações da nota 4821" });
    await userEvent.click(trigger);
    await userEvent.click(await screen.findByRole("menuitem", { name: "Remover" }));
    const dialog = await screen.findByRole("alertdialog");
    await userEvent.click(within(dialog).getByRole("button", { name: "Cancelar" }));

    await waitFor(() => expect(screen.queryByRole("alertdialog")).toBeNull());
    expect(called).toBe(false);
    await waitFor(() => expect(trigger).toHaveFocus());
  });
});
