import { configure, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse, http } from "msw";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { API_URL } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";

import { renderPage } from "../test/helpers";
import { ImportBatchPage } from "./import-batch-page";
import { ImportStartPage } from "./import-start-page";
import { BATCH_ID, aBatch, aCounts, aRow } from "./test-fixtures";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);
vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const base = `${API_URL}/invoice-imports`;
const page = (data: unknown) => {
  const total = typeof data === "object" && data !== null && "files" in data ? (data as { files: unknown[] }).files.length : Array.isArray(data) ? data.length : 0;
  return HttpResponse.json({ data, meta: { page: 1, per_page: 100, total } });
};

beforeEach(() => {
  resetNavigation();
});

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
    await userEvent.click(await screen.findByRole("button", { name: "Importar 1 nota" }));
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
    await userEvent.click(await screen.findByRole("button", { name: "Importar 1 nota" }).catch(() => screen.findByRole("button", { name: /Importar/ })));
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
    await userEvent.click(await screen.findByRole("button", { name: "Importar 1 nota" }));
    expect(await screen.findByText("O lote mudou desde a última leitura. Confira as linhas e importe de novo.")).toBeInTheDocument();
  });
});
