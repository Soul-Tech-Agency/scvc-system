import { act, configure, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse, delay, http } from "msw";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { FINANCE_SCOPE } from "@/lib/records/finance-keys";
import { invoiceKeys } from "@/lib/records/invoices";
import { anInvoice } from "@/test/factories";
import { setViewportWidth } from "@/test/match-media";
import { API_URL } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router, setLocation } from "@/test/navigation";
import { createTestQueryClient, renderInCompany, restrictedTo } from "@/test/render";
import { gate } from "@/test/uploads";

import { renderPage } from "../test/helpers";
import type { ImportLinkSuggestion, ImportRowData } from "./api-types";
import { ImportBatchPage } from "./import-batch-page";
import { importKeys } from "./import-queries";
import { ImportStartPage } from "./import-start-page";
import { BATCH_ID, KEY, aBatch, aCounts, aRow } from "./test-fixtures";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);
vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const base = `${API_URL}/invoice-imports`;
const page = (data: unknown) => {
  const total = typeof data === "object" && data !== null && "files" in data ? (data as { files: unknown[] }).files.length : Array.isArray(data) ? data.length : 0;
  return HttpResponse.json({ data, meta: { page: 1, per_page: 100, total } });
};

const cors = {
  "Access-Control-Allow-Origin": window.location.origin,
  "Access-Control-Allow-Credentials": "true",
  "Access-Control-Allow-Headers": "*",
  "Access-Control-Allow-Methods": "POST, OPTIONS",
};

beforeEach(() => {
  resetNavigation();
});

async function pressImport(name = "Importar 1 nota") {
  await waitFor(() => expect(screen.getByRole("button", { name })).toBeEnabled(), { timeout: 15_000 });
  await userEvent.click(screen.getByRole("button", { name }));
}

describe("ImportStartPage", () => {
  it("creates the batch on the first file and opens it", async () => {
    let created = 0;
    server.use(
      http.get(base, () => page([])),
      http.post(base, () => {
        created += 1;
        return HttpResponse.json({ data: aBatch({ files: [] }) }, { status: 201 });
      }),
      http.post(`${base}/${BATCH_ID}/files`, () => HttpResponse.json({ data: aRow() }, { status: 201 })),
    );
    renderPage(<ImportStartPage />);
    expect(created).toBe(0);
    const input = await screen.findByLabelText(/Escolher arquivos/i, { selector: "input" }).catch(() => null);
    const field = input ?? document.querySelector<HTMLInputElement>('input[type="file"]');
    if (!field) throw new Error("file input not found");
    await userEvent.upload(field, new File(["<nfe/>"], "nf.xml", { type: "text/xml" }));
    await waitFor(() => expect(router.replace).toHaveBeenCalledWith(`/fiscal/importar/${BATCH_ID}`));
    expect(created).toBe(1);
  });

  it("lists the member's open batches", async () => {
    server.use(http.get(base, () => page([aBatch({ files: [] })])));
    renderPage(<ImportStartPage />);
    expect(await screen.findByRole("heading", { name: "Lotes em aberto" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /Descartar o lote/ })).toBeInTheDocument();
  });

  it("asks before discarding an open batch and discards only after confirming", async () => {
    let deleted = 0;
    server.use(
      http.get(base, () => page([aBatch({ files: [] })])),
      http.delete(`${base}/${BATCH_ID}`, () => {
        deleted += 1;
        return new HttpResponse(null, { status: 204 });
      }),
    );
    renderPage(<ImportStartPage />);
    await userEvent.click(await screen.findByRole("button", { name: /Descartar o lote/ }));
    expect(await screen.findByRole("heading", { name: "Descartar este lote?" })).toBeInTheDocument();
    expect(deleted).toBe(0);
    await userEvent.click(screen.getByRole("button", { name: "Voltar" }));
    expect(screen.queryByRole("heading", { name: "Descartar este lote?" })).not.toBeInTheDocument();
    expect(deleted).toBe(0);
    await userEvent.click(screen.getByRole("button", { name: /Descartar o lote/ }));
    await userEvent.click(await screen.findByRole("button", { name: "Descartar lote" }));
    await waitFor(() => expect(deleted).toBe(1));
  });

  it("moves the focus to the next batch's Abrir after discarding, then to Escolher arquivos when none is left", async () => {
    const first = aBatch({ id: "01960000-0000-7000-8000-00000000b001", files: [] });
    const second = aBatch({ id: "01960000-0000-7000-8000-00000000b002", files: [] });
    let remaining = [first, second];
    server.use(
      http.get(base, () => page(remaining)),
      http.delete(`${base}/:id`, ({ params }) => {
        remaining = remaining.filter((batch) => batch.id !== params.id);
        return new HttpResponse(null, { status: 204 });
      }),
    );
    renderPage(<ImportStartPage />);
    const discardButtons = await screen.findAllByRole("button", { name: /Descartar o lote/ });
    await userEvent.click(discardButtons[0] as HTMLElement);
    await userEvent.click(await screen.findByRole("button", { name: "Descartar lote" }));
    await waitFor(() => expect(screen.getAllByRole("button", { name: /Abrir o lote/ })).toHaveLength(1));
    await waitFor(() => expect(screen.getByRole("button", { name: /Abrir o lote/ })).toHaveFocus());
    await userEvent.click(screen.getByRole("button", { name: /Descartar o lote/ }));
    await userEvent.click(await screen.findByRole("button", { name: "Descartar lote" }));
    await waitFor(() => expect(screen.queryByRole("button", { name: /Abrir o lote/ })).not.toBeInTheDocument());
    await waitFor(() => expect(screen.getByLabelText("Escolher arquivos")).toHaveFocus());
  });

  it("explains the own-batch limit", async () => {
    server.use(
      http.get(base, () => page([aBatch({ files: [] })])),
      http.post(base, () =>
        HttpResponse.json(
          { error: { code: "invoice_import_limit", message: "Você já tem 3 lotes abertos.", field: null } },
          { status: 422 },
        ),
      ),
    );
    renderPage(<ImportStartPage />);
    await screen.findByRole("heading", { name: "Lotes em aberto" });
    const field = document.querySelector<HTMLInputElement>('input[type="file"]');
    if (!field) throw new Error("file input not found");
    await userEvent.upload(field, new File(["<nfe/>"], "nf.xml"));
    expect(await screen.findByText("Você já tem 3 lotes abertos.")).toBeInTheDocument();
    expect(screen.getByText("Abra ou descarte um dos lotes em aberto.")).toBeInTheDocument();
  });
});

describe("ImportBatchPage", () => {
  it("shows the not-found state for a batch that is not the caller's", async () => {
    server.use(
      http.get(`${base}/${BATCH_ID}`, () =>
        HttpResponse.json({ error: { code: "not_found", message: "Não encontrado.", field: null } }, { status: 404 }),
      ),
    );
    renderPage(<ImportBatchPage batchId={BATCH_ID} />);
    expect(await screen.findByText("Lote não encontrado")).toBeInTheDocument();
  });

  it("confirms a ready batch and shows the result", async () => {
    let body: unknown = null;
    server.use(
      http.get(`${base}/${BATCH_ID}`, () => page(aBatch())),
      http.post(`${base}/${BATCH_ID}/confirm`, async ({ request }) => {
        body = await request.json();
        return HttpResponse.json({ data: { summary: [aRow({ status: "imported", result_code: "imported", invoice_id: "inv-1" })] } });
      }),
    );
    renderPage(<ImportBatchPage batchId={BATCH_ID} />);
    await pressImport();
    expect(await screen.findByRole("heading", { name: /Importação concluída/ })).toBeInTheDocument();
    expect(body).toEqual({
      analysis_sha256: "a".repeat(64),
      items: [{ file_id: aRow().id, action: "import" }],
    });
  });

  it("asks before leaving a row pending out of the import", async () => {
    const pdf = aRow({ id: "pdf-1", media: "pdf", original_name: "danfe.pdf", result_code: "pdf_pending", note: null, signature: null });
    server.use(
      http.get(`${base}/${BATCH_ID}`, () =>
        page(aBatch({ files: [aRow(), pdf], counts: aCounts({ total: 2, pdf_pending: 1, needs_decision: 1 }) })),
      ),
      http.get(`${base}/${BATCH_ID}/files/pdf-1/content`, () => new HttpResponse(new Blob(["%PDF-"]), { status: 200 })),
    );
    renderPage(<ImportBatchPage batchId={BATCH_ID} />);
    await pressImport();
    expect(await screen.findByText(/ainda espera sua decisão/)).toBeInTheDocument();
  });

  it("tells the member when the batch changed since the last reading", async () => {
    server.use(
      http.get(`${base}/${BATCH_ID}`, () => page(aBatch())),
      http.post(`${base}/${BATCH_ID}/confirm`, () =>
        HttpResponse.json(
          { error: { code: "invoice_import_changed", message: "Mudou.", field: null } },
          { status: 409 },
        ),
      ),
    );
    renderPage(<ImportBatchPage batchId={BATCH_ID} />);
    await pressImport();
    expect(await screen.findByText("O lote mudou desde a última leitura. Confira as linhas e importe de novo.")).toBeInTheDocument();
  });

  it("reads the batch again after an upload so the first confirmation carries the new analysis", async () => {
    let uploaded = false;
    let body: { analysis_sha256?: string } = {};
    const second = aRow({ id: "f-2", original_name: "nf-2.xml" });
    server.use(
      http.get(`${base}/${BATCH_ID}`, () =>
        page(uploaded ? aBatch({ files: [aRow(), second], analysis_sha256: "b".repeat(64) }) : aBatch()),
      ),
      http.options(`${base}/${BATCH_ID}/files`, () => new HttpResponse(null, { status: 204, headers: cors })),
      http.post(`${base}/${BATCH_ID}/files`, () => {
        uploaded = true;
        return HttpResponse.json({ data: second }, { status: 201, headers: cors });
      }),
      http.post(`${base}/${BATCH_ID}/confirm`, async ({ request }) => {
        body = (await request.json()) as { analysis_sha256?: string };
        return HttpResponse.json({ data: { summary: [aRow({ status: "imported", result_code: "imported", invoice_id: "inv-1" })] } });
      }),
    );
    renderPage(<ImportBatchPage batchId={BATCH_ID} />);
    await screen.findByRole("button", { name: "Importar 1 nota" });
    const field = document.querySelector<HTMLInputElement>('input[type="file"]');
    if (!field) throw new Error("file input not found");
    await userEvent.upload(field, new File(["<nfe/>"], "nf-2.xml", { type: "text/xml" }));
    await pressImport("Importar 2 notas");
    await screen.findByRole("heading", { name: /Importação concluída/ });
    expect(body.analysis_sha256).toBe("b".repeat(64));
  });

  describe("one file or many", () => {
    const imported = { status: "imported", result_code: "imported", invoice_id: "inv-1" } as const;
    const second = aRow({ id: "f-2", original_name: "nf-2.xml" });
    const refused = aRow({ ...second, status: "refused", result_code: "homologation" });
    const rowsOf = (count: number) =>
      Array.from({ length: count }, (_, index) => aRow({ id: `f-${index}`, original_name: `nf-${index}.xml` }));
    const xmls = (count: number) =>
      Array.from({ length: count }, (_, index) => new File(["<nfe/>"], `more-${index}.xml`, { type: "text/xml" }));

    it.each([
      ["Importação concluída: 1 importada, 1 recusada.", "Importar 1 nota", refused, refused],
      ["Importação concluída: 2 importadas, 0 recusadas.", "Importar 2 notas", second, aRow({ ...second, ...imported })],
    ])("announces %s", async (announced, button, file, result) => {
      server.use(
        http.get(`${base}/${BATCH_ID}`, () => page(aBatch({ files: [aRow(), file] }))),
        http.post(`${base}/${BATCH_ID}/confirm`, () =>
          HttpResponse.json({ data: { summary: [aRow(imported), result] } }),
        ),
      );
      renderPage(<ImportBatchPage batchId={BATCH_ID} />);
      await pressImport(button);
      expect(await screen.findByText(announced)).toBeInTheDocument();
    });

    it.each([
      [0, 1, "0 de 1 arquivo analisado · Enviando 1 arquivo…", "0 de 1"],
      [2, 2, "2 de 4 arquivos analisados · Enviando 2 arquivos…", "2 de 4"],
    ])("shows the progress with %i read and %i being sent", async (read, count, progress, spoken) => {
      const id = `01960000-0000-7000-8000-00000000b10${count}`;
      server.use(
        http.get(`${base}/${id}`, () => page(aBatch({ id, files: rowsOf(read) }))),
        http.all(`${base}/${id}/files`, async () => {
          await delay("infinite");
          return new HttpResponse(null);
        }),
      );
      renderPage(<ImportBatchPage batchId={id} />);
      await userEvent.upload(await screen.findByLabelText("Escolher arquivos"), xmls(count));
      expect(await screen.findByText(progress)).toBeInTheDocument();
      const bar = screen.getByRole("progressbar", { name: "Arquivos analisados" });
      expect(bar).toHaveAttribute("aria-valuetext", spoken);
      expect(bar).toHaveAttribute("aria-valuenow", String((100 * read) / (read + count)));
    });

    it("says how many didn't fit in the batch", async () => {
      const id = "01960000-0000-7000-8000-00000000b100";
      server.use(http.get(`${base}/${id}`, () => page(aBatch({ id, files: rowsOf(100) }))));
      renderPage(<ImportBatchPage batchId={id} />);
      const input = await screen.findByLabelText("Escolher arquivos");
      await userEvent.upload(input, xmls(1));
      expect(
        await screen.findByText("Só cabem 100 arquivos em um lote. 1 ficou de fora: envie em outro lote."),
      ).toBeInTheDocument();
      await userEvent.upload(input, xmls(2));
      expect(
        await screen.findByText("Só cabem 100 arquivos em um lote. 2 ficaram de fora: envie em outro lote."),
      ).toBeInTheDocument();
    });

    it("speaks at each quarter of the files, never at each file, and at the end", async () => {
      const id = "01960000-0000-7000-8000-00000000b108";
      const gates = Array.from({ length: 8 }, gate);
      const stored: ImportRowData[] = [];
      let sent = 0;
      server.use(
        http.get(`${base}/${id}`, () => page(aBatch({ id, files: [...stored] }))),
        http.options(`${base}/${id}/files`, () => new HttpResponse(null, { status: 204, headers: cors })),
        http.post(`${base}/${id}/files`, async () => {
          const index = sent;
          sent += 1;
          await gates[index].wait;
          const row = index === 7 ? aRow({ ...refused, id: "f-7" }) : aRow({ id: `f-${index}`, original_name: `nf-${index}.xml` });
          stored.push(row);
          return HttpResponse.json({ data: row }, { status: 201, headers: cors });
        }),
      );
      renderPage(<ImportBatchPage batchId={id} />);
      await userEvent.upload(await screen.findByLabelText("Escolher arquivos"), xmls(8));

      gates[0].open();
      expect(await screen.findByText(/^1 de 8 arquivos analisados · /)).toBeInTheDocument();
      expect(screen.queryByText("1 de 8 arquivos analisados.")).not.toBeInTheDocument();
      gates[1].open();
      expect(await screen.findByText("2 de 8 arquivos analisados.")).toBeInTheDocument();
      gates[2].open();
      expect(await screen.findByText(/^3 de 8 arquivos analisados · /)).toBeInTheDocument();
      expect(screen.getByText("2 de 8 arquivos analisados.")).toBeInTheDocument();
      expect(screen.queryByText(/Análise concluída/)).not.toBeInTheDocument();

      gates.forEach((each) => each.open());
      expect(
        await screen.findByText("Análise concluída: 7 novas, 0 precisam de você, 1 recusado."),
      ).toBeInTheDocument();
    });

    it("says that a .zip was read, but nothing about a batch that opens already read", async () => {
      const zip = aRow({ id: "z", media: "zip", original_name: "notas.zip", status: "expanding", result_code: null, note: null });
      let files = [aRow()];
      server.use(http.get(`${base}/${BATCH_ID}`, () => page(aBatch({ files }))));
      const queryClient = createTestQueryClient();
      renderPage(<ImportBatchPage batchId={BATCH_ID} />, { queryClient });
      await waitFor(() => expect(screen.getByRole("button", { name: "Importar 1 nota" })).toBeEnabled());
      expect(screen.queryByText(/Análise concluída/)).not.toBeInTheDocument();

      files = [zip];
      await act(() => queryClient.invalidateQueries());
      expect(await screen.findByText("0 de 1 arquivo analisado")).toBeInTheDocument();
      files = [
        { ...zip, status: "expanded" },
        aRow({ id: "z-1", parent_file_id: "z" }),
        aRow({ id: "z-2", parent_file_id: "z", result_code: "removed" }),
      ];
      await act(() => queryClient.invalidateQueries());
      expect(
        await screen.findByText("Análise concluída: 1 nova, 1 precisa de você, 0 recusados."),
      ).toBeInTheDocument();
    });

    it("says nothing when it only looks for the key of a PDF that was already read", async () => {
      const search = gate();
      const pdf = aRow({ id: "pdf-1", media: "pdf", original_name: "danfe.pdf", result_code: "pdf_pending", note: null, signature: null });
      server.use(
        http.get(`${base}/${BATCH_ID}`, () => page(aBatch({ files: [pdf] }))),
        http.get(`${base}/${BATCH_ID}/files/pdf-1/content`, async () => {
          await search.wait;
          return new HttpResponse(null, { status: 404 });
        }),
      );
      renderPage(<ImportBatchPage batchId={BATCH_ID} />);
      expect(await screen.findByText("Procurando a chave…")).toBeInTheDocument();
      search.open();
      expect(await screen.findByText("PDF: confira os dados.")).toBeInTheDocument();
      await act(async () => undefined);
      expect(screen.queryByText(/Análise concluída/)).not.toBeInTheDocument();
    });

    it("says that the notes are being imported", async () => {
      server.use(
        http.get(`${base}/${BATCH_ID}`, () => page(aBatch())),
        http.post(`${base}/${BATCH_ID}/confirm`, async () => {
          await delay("infinite");
          return new HttpResponse(null);
        }),
      );
      renderPage(<ImportBatchPage batchId={BATCH_ID} />);
      await pressImport();
      expect(await screen.findByText("Importando as notas…")).toBeInTheDocument();
    });

    it("says that a file left the batch", async () => {
      let files = [aRow()];
      server.use(
        http.get(`${base}/${BATCH_ID}`, () => page(aBatch({ files }))),
        http.delete(`${base}/${BATCH_ID}/files/${aRow().id}`, () => {
          files = [];
          return new HttpResponse(null, { status: 204 });
        }),
      );
      renderPage(<ImportBatchPage batchId={BATCH_ID} />);
      await userEvent.click(await screen.findByRole("button", { name: "Tirar nf-4821.xml do lote" }));
      expect(await screen.findByText("nf-4821.xml saiu do lote.")).toBeInTheDocument();
    });

    it.each([
      ["pdf_ready", 1],
      ["duplicate_in_batch", 0],
    ])("says that the PDF's data were saved only when they were (%s)", async (code, spoken) => {
      const pdf = aRow({
        id: "pdf-1",
        media: "pdf",
        original_name: "danfe-12.pdf",
        result_code: "pdf_ready",
        signature: null,
        fields: {
          access_key: KEY,
          number: "12",
          series: "1",
          issuer_document: "11222333000181",
          issuer_name: "Agro Insumos Ltda",
          issued_on: "2026-10-14",
          total: 2196000,
        },
      });
      server.use(
        http.get(`${base}/${BATCH_ID}`, () => page(aBatch({ files: [pdf] }))),
        http.patch(`${base}/${BATCH_ID}/files/pdf-1`, () => HttpResponse.json({ data: { ...pdf, result_code: code } })),
      );
      renderPage(<ImportBatchPage batchId={BATCH_ID} />);
      await userEvent.click(await screen.findByRole("button", { name: "Editar os dados de danfe-12.pdf" }));
      await userEvent.click(await screen.findByRole("button", { name: "Salvar os dados" }));
      await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
      await waitFor(() => expect(screen.queryAllByText("Dados do PDF salvos.")).toHaveLength(spoken));
    });
  });

  describe("the partner form and back", () => {
    const REGISTER = "Cadastrar parceiro da nota 4821";
    const unregistered = aRow({
      partner_draft: {
        name: "Agro Insumos Ltda",
        document: "11222333000181",
        types: ["supplier"],
        state_registration: null,
        address: null,
        phone: null,
      },
    });
    const registered = aRow({ partner: { id: "p1", name: "Agro Insumos Ltda", removed: false } });
    const formPath = `/parceiros/novo?lote=${BATCH_ID}&arquivo=${unregistered.id}&retorno=${encodeURIComponent(`/fiscal/importar/${BATCH_ID}`)}`;

    it("says that he was registered, reads the batch again and clears the address", async () => {
      server.use(http.get(`${base}/${BATCH_ID}`, () => page(aBatch({ files: [registered] }))));
      const queryClient = createTestQueryClient();
      queryClient.setDefaultOptions({ queries: { retry: false, staleTime: Infinity } });
      queryClient.setQueryData(importKeys.batch(BATCH_ID), aBatch({ files: [unregistered] }));
      setLocation(`/fiscal/importar/${BATCH_ID}`, "parceiro=p1");
      renderPage(<ImportBatchPage batchId={BATCH_ID} />, { queryClient });

      expect(await screen.findByText("Parceiro cadastrado.")).toBeInTheDocument();
      expect(router.replace).toHaveBeenCalledWith(`/fiscal/importar/${BATCH_ID}`);
      expect(await screen.findByRole("link", { name: "Agro Insumos Ltda" })).toHaveAttribute("href", "/parceiros/p1");
      expect(screen.queryByRole("button", { name: REGISTER })).not.toBeInTheDocument();
    });

    it("keeps what was decided and says nothing when it comes back from Cancelar", async () => {
      server.use(http.get(`${base}/${BATCH_ID}`, () => page(aBatch({ files: [unregistered] }))));
      const first = renderInCompany(<ImportBatchPage batchId={BATCH_ID} />, { userId: "u1" });
      await userEvent.click(await screen.findByRole("button", { name: "Não importar nf-4821.xml" }));
      await userEvent.click(screen.getByRole("button", { name: REGISTER }));
      expect(router.push).toHaveBeenCalledWith(formPath);
      first.unmount();

      renderInCompany(<ImportBatchPage batchId={BATCH_ID} />, { userId: "u1" });

      expect(await screen.findByRole("button", { name: "Desfazer nf-4821.xml" })).toBeInTheDocument();
      expect(screen.queryByText("Parceiro cadastrado.")).not.toBeInTheDocument();
      expect(router.replace).not.toHaveBeenCalled();
    });

    it("opens the same form from a card on a phone, and from the result", async () => {
      setViewportWidth(360);
      server.use(http.get(`${base}/${BATCH_ID}`, () => page(aBatch({ files: [unregistered] }))));
      const first = renderPage(<ImportBatchPage batchId={BATCH_ID} />);
      await userEvent.click(await screen.findByRole("button", { name: REGISTER }));
      expect(router.push).toHaveBeenCalledWith(formPath);
      first.unmount();

      router.push.mockClear();
      server.use(
        http.get(`${base}/${BATCH_ID}`, () =>
          page(
            aBatch({
              status: "confirmed",
              files: [{ ...unregistered, status: "imported", result_code: "imported", invoice_id: "inv-1" }],
            }),
          ),
        ),
      );
      renderPage(<ImportBatchPage batchId={BATCH_ID} />);
      await screen.findByRole("heading", { name: /Importação concluída/ });
      await userEvent.click(screen.getByRole("button", { name: REGISTER }));
      expect(router.push).toHaveBeenCalledWith(formPath);
    });
  });

  describe("the suggested operation in the result", () => {
    const PURCHASE: ImportLinkSuggestion = {
      kind: "purchase",
      id: "01960000-0000-7000-8000-0000000000c1",
      label: "Compra",
      date: "2026-10-12",
    };
    const FREIGHT: ImportLinkSuggestion = {
      kind: "freight",
      id: "01960000-0000-7000-8000-0000000000c2",
      label: "Frete",
      date: "2026-10-13",
    };
    const FIRST = "Vincular a nota 4821 a Compra";
    const SECOND = "Vincular a nota 4822 a Compra";
    const THIRD = "Vincular a nota 4823 a Frete";
    const rowOf = (number: string, overrides: Partial<ImportRowData> = {}) =>
      aRow({ id: `f-${number}`, original_name: `nf-${number}.xml`, note: { ...aRow().note!, number }, ...overrides });
    const imported = (number: string, link_suggestion: ImportLinkSuggestion | null) =>
      rowOf(number, { status: "imported", result_code: "imported", invoice_id: `inv-${number}`, link_suggestion });

    it("takes it from the other equal note at once, and reads the batch, the note, and the finance screens again", async () => {
      const answer = Promise.withResolvers<void>();
      const bodies: unknown[] = [];
      let confirmed = false;
      let linked = false;
      const files = () => [
        imported("4821", linked ? null : PURCHASE),
        imported("4822", linked ? null : PURCHASE),
        imported("4823", linked ? null : FREIGHT),
      ];
      server.use(
        http.get(`${base}/${BATCH_ID}`, () =>
          page(
            confirmed
              ? aBatch({ status: "confirmed", files: files() })
              : aBatch({ files: [rowOf("4821"), rowOf("4822"), rowOf("4823")] }),
          ),
        ),
        http.post(`${base}/${BATCH_ID}/confirm`, () => {
          confirmed = true;
          return HttpResponse.json({ data: { summary: files() } });
        }),
        http.patch(`${API_URL}/invoices/inv-4821`, async ({ request }) => {
          bodies.push(await request.json());
          await answer.promise;
          linked = true;
          return HttpResponse.json({ data: anInvoice({ id: "inv-4821" }) });
        }),
      );
      const queryClient = createTestQueryClient();
      queryClient.setQueryData(invoiceKeys.detail("inv-4821"), anInvoice({ id: "inv-4821" }));
      queryClient.setQueryData([FINANCE_SCOPE, "purchases"], []);
      renderPage(<ImportBatchPage batchId={BATCH_ID} />, { queryClient });
      await pressImport("Importar 3 notas");
      expect(await screen.findByRole("button", { name: SECOND })).toBeEnabled();

      await userEvent.click(screen.getByRole("button", { name: FIRST }));

      await waitFor(() => expect(screen.queryByRole("button", { name: SECOND })).not.toBeInTheDocument());
      expect(screen.getByRole("button", { name: THIRD })).toBeEnabled();

      answer.resolve();
      expect(await screen.findByText("Vinculada a Compra", { selector: "p" })).toBeInTheDocument();
      await waitFor(() => expect(screen.queryByRole("button", { name: THIRD })).not.toBeInTheDocument());
      expect(bodies).toEqual([{ operation: "purchase", operation_id: PURCHASE.id, expected_operation_id: null }]);
      expect(queryClient.getQueryState(invoiceKeys.detail("inv-4821"))?.isInvalidated).toBe(true);
      expect(queryClient.getQueryState([FINANCE_SCOPE, "purchases"])?.isInvalidated).toBe(true);
    });

    it("gives it back to both notes when the link is refused", async () => {
      const message = "O mês 10/2026 está fechado no financeiro.";
      const error = vi.spyOn(notify, "error").mockReturnValue("t");
      server.use(
        http.get(`${base}/${BATCH_ID}`, () =>
          page(aBatch({ status: "confirmed", files: [imported("4821", PURCHASE), imported("4822", PURCHASE)] })),
        ),
        http.patch(`${API_URL}/invoices/inv-4821`, () =>
          HttpResponse.json({ error: { code: "period_closed", message, field: null } }, { status: 422 }),
        ),
      );
      renderPage(<ImportBatchPage batchId={BATCH_ID} />);

      await userEvent.click(await screen.findByRole("button", { name: FIRST }));

      await waitFor(() => expect(error).toHaveBeenCalledWith(message));
      expect(await screen.findByRole("button", { name: SECOND })).toBeEnabled();
      expect(screen.getByRole("button", { name: FIRST })).toBeEnabled();
    });

    it("says in the note's row that somebody linked it first, until Atualizar reads the batch again", async () => {
      const message = "Esta nota já foi ligada. Atualize para ver.";
      const error = vi.spyOn(notify, "error").mockReturnValue("t");
      let reads = 0;
      let linked = false;
      server.use(
        http.get(`${base}/${BATCH_ID}`, () => {
          reads += 1;
          return page(aBatch({ status: "confirmed", files: [imported("4821", linked ? null : PURCHASE)] }));
        }),
        http.patch(`${API_URL}/invoices/inv-4821`, () =>
          HttpResponse.json({ error: { code: "conflict", message, field: null } }, { status: 409 }),
        ),
      );
      renderPage(<ImportBatchPage batchId={BATCH_ID} />);
      await userEvent.click(await screen.findByRole("button", { name: FIRST }));

      expect(await screen.findByText(message)).toBeInTheDocument();
      expect(error).not.toHaveBeenCalled();
      await waitFor(() => expect(reads).toBe(2));
      linked = true;
      await userEvent.click(screen.getByRole("button", { name: "Atualizar" }));

      expect(screen.queryByText(message)).not.toBeInTheDocument();
      expect(document.activeElement).toHaveAttribute("data-row-id", "f-4821");
      await waitFor(() => expect(screen.queryByRole("button", { name: FIRST })).not.toBeInTheDocument());
    });

    it("has no button for who can't edit the note", async () => {
      server.use(
        http.get(`${base}/${BATCH_ID}`, () => page(aBatch({ status: "confirmed", files: [imported("4821", PURCHASE)] }))),
      );
      renderPage(<ImportBatchPage batchId={BATCH_ID} />, {
        membership: restrictedTo("invoice:create", "invoice:read", "purchase:read"),
      });

      expect(await screen.findByText("Sugestão: Compra, 12/10/2026")).toBeInTheDocument();
      expect(screen.queryByRole("button", { name: /^Vincular/ })).not.toBeInTheDocument();
    });
  });
});
