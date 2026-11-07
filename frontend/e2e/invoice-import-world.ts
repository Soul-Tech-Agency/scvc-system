import type { Page, Route } from "@playwright/test";

import type { ImportBatch, ImportRowData } from "@/features/fiscal/import/api-types";
import { aBatch, aCounts, aRow, BATCH_ID } from "@/features/fiscal/import/test-fixtures";
import { errorBody } from "@/test/factories";

import { API_URL } from "./support/mock-api";

function checkDigit(body: string): string {
  let weight = 2;
  let sum = 0;
  for (let index = body.length - 1; index >= 0; index -= 1) {
    sum += Number(body[index]) * weight;
    weight = weight === 9 ? 2 : weight + 1;
  }
  const rest = sum % 11;
  return rest < 2 ? "0" : String(11 - rest);
}

const KEY_BODY = "3526101122233300018155001000000012100000012";
export const PDF_KEY = `${KEY_BODY}${checkDigit(KEY_BODY)}`;

export function danfePdf(): Buffer {
  const groups = PDF_KEY.match(/.{1,4}/g)?.join(" ") ?? PDF_KEY;
  const stream = `BT /F1 12 Tf 40 700 Td (DANFE) Tj 0 -20 Td (Chave de acesso) Tj 0 -20 Td (${groups}) Tj ET`;
  const objects = [
    "<< /Type /Catalog /Pages 2 0 R >>",
    "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
    "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>",
    `<< /Length ${stream.length} >>\nstream\n${stream}\nendstream`,
    "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>",
  ];
  let out = "%PDF-1.4\n";
  const offsets: number[] = [];
  objects.forEach((body, index) => {
    offsets.push(out.length);
    out += `${index + 1} 0 obj\n${body}\nendobj\n`;
  });
  const xref = out.length;
  out += `xref\n0 ${objects.length + 1}\n0000000000 65535 f \n`;
  for (const offset of offsets) out += `${String(offset).padStart(10, "0")} 00000 n \n`;
  out += `trailer\n<< /Size ${objects.length + 1} /Root 1 0 R >>\nstartxref\n${xref}\n%%EOF\n`;
  return Buffer.from(out, "latin1");
}

export type ImportWorld = { batch: ImportBatch; uploads: string[]; confirmBodies: unknown[] };

export async function mockImports(page: Page, initial: Partial<ImportBatch> = {}): Promise<ImportWorld> {
  const world: ImportWorld = { batch: aBatch({ files: [], ...initial }), uploads: [], confirmBodies: [] };
  const recount = () => {
    const files = world.batch.files;
    world.batch.progress = { total: files.length, analysed: files.length };
    world.batch.counts = aCounts({
      total: files.length,
      new: files.filter((row) => row.result_code === "new").length,
      pdf_pending: files.filter((row) => row.result_code === "pdf_pending").length,
      needs_decision: files.filter((row) => row.result_code === "pdf_pending").length,
    });
  };
  const page1 = (data: unknown, total: number) => ({ data, meta: { page: 1, per_page: 100, total } });

  await page.route(`${API_URL}/invoice-imports**`, async (route: Route) => {
    const request = route.request();
    const origin = request.headers().origin ?? "";
    const cors = {
      "access-control-allow-origin": origin,
      "access-control-allow-credentials": "true",
      "access-control-allow-headers": "content-type, x-company-id, idempotency-key, accept",
      "access-control-allow-methods": "GET, POST, PATCH, DELETE, OPTIONS",
    };
    const json = (status: number, body: unknown) =>
      route.fulfill({ status, headers: { ...cors, "content-type": "application/json" }, body: JSON.stringify(body) });
    if (request.method() === "OPTIONS") return route.fulfill({ status: 204, headers: cors });

    const url = new URL(request.url());
    const parts = url.pathname.split("/").filter(Boolean);
    const method = request.method();

    if (parts.length === 1) {
      if (method === "POST") return json(201, { data: { ...world.batch, files: undefined } });
      return json(200, page1(world.batch.status === "open" && world.batch.files.length > 0 ? [{ ...world.batch, files: undefined }] : [], 1));
    }
    if (parts[1] !== world.batch.id) return json(404, errorBody("not_found", "Registro não encontrado."));
    if (parts.length === 2) {
      if (method === "DELETE") {
        world.batch.status = "discarded";
        return route.fulfill({ status: 204, headers: cors });
      }
      return json(200, page1(world.batch, world.batch.files.length));
    }
    if (parts[2] === "summary.csv") {
      return route.fulfill({ status: 200, headers: { ...cors, "content-type": "text/csv", "content-disposition": 'attachment; filename="resumo.csv"' }, body: "arquivo;resultado\n" });
    }
    if (parts[2] === "confirm") {
      world.confirmBodies.push(request.postDataJSON());
      const summary: ImportRowData[] = world.batch.files
        .filter((row) => row.result_code === "new" || row.result_code === "pdf_ready")
        .map((row) => ({ ...row, status: "imported", result_code: "imported", invoice_id: `inv-${row.id}` }));
      world.batch.status = "confirmed";
      world.batch.files = world.batch.files.map((row) => summary.find((item) => item.id === row.id) ?? { ...row, status: "skipped" });
      return json(200, { data: { summary: world.batch.files } });
    }
    if (parts[2] === "files") {
      if (parts.length === 3 && method === "POST") {
        const body = request.postDataBuffer()?.toString("latin1") ?? "";
        const name = /filename="([^"]+)"/.exec(body)?.[1] ?? "arquivo.xml";
        world.uploads.push(name);
        const id = `file-${world.uploads.length}`;
        const pdf = name.endsWith(".pdf");
        const row = aRow({
          id,
          original_name: name,
          media: pdf ? "pdf" : "xml",
          result_code: pdf ? "pdf_pending" : "new",
          note: pdf ? null : aRow().note,
          signature: pdf ? null : "valid",
          source: pdf ? null : "xml",
        });
        world.batch.files.push(row);
        recount();
        return json(201, { data: row });
      }
      const fileId = parts[3];
      const row = world.batch.files.find((item) => item.id === fileId);
      if (!row) return json(404, errorBody("not_found", "Registro não encontrado."));
      if (parts[4] === "content") {
        return route.fulfill({ status: 200, headers: { ...cors, "content-type": "application/pdf" }, body: danfePdf() });
      }
      if (method === "PATCH") {
        const sent = request.postDataJSON() as { fields: ImportRowData["fields"] };
        row.fields = { ...row.fields, ...sent.fields };
        return json(200, { data: row });
      }
      if (method === "DELETE") {
        world.batch.files = world.batch.files.filter((item) => item.id !== fileId);
        recount();
        return route.fulfill({ status: 204, headers: cors });
      }
    }
    return json(404, errorBody("not_found", "Registro não encontrado."));
  });
  return world;
}

export { BATCH_ID };
