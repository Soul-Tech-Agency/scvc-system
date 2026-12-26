import { HttpResponse, http as rawHttp } from "msw";

import { server } from "@/test/msw/server";
import { API_URL } from "@/test/msw/http";

import type { DocumentType, FinanceDocument, SettlementDocuments, TitleDocuments } from "@/features/finance/documents/api/types";

export const TITLE = "01960000-0000-7000-8000-0000000001a1";
export const SETTLEMENT = "01960000-0000-7000-8000-0000000002a1";

export function aDocument(overrides: Partial<FinanceDocument> = {}): FinanceDocument {
  const type: DocumentType = overrides.type ?? "nota_fiscal";
  return {
    id: "doc-1",
    type,
    file_name: "nota-fiscal-4821-1.xml",
    original_name: "NFe_35261012.xml",
    captured_at: null,
    version: 1,
    description: null,
    current_version: {
      id: "v1",
      number: 1,
      media: "xml",
      content_type: "application/xml",
      size_bytes: 317_440,
      sha256: "a".repeat(64),
      uploaded_by: { user_id: "u1", name: "Ana" },
      uploaded_at: "2026-11-05T12:00:00Z",
    },
    fields: { number: "4821", series: "1", issuer_document: "12345678000190", issued_on: "2026-10-14", total: 2_196_000, access_key: null },
    fields_source: "xml",
    locked_fields: [],
    links: [{ id: "l1", target: "title", title_id: TITLE, settlement_id: null, settlement_reversed: false, label: "Energia de setembro" }],
    links_count: 1,
    warnings: { divergence: null, duplicates: [] },
    fiscal_invoice_id: null,
    signature: "valid",
    ...overrides,
  };
}

export function aProof(overrides: Partial<FinanceDocument> = {}): FinanceDocument {
  return aDocument({
    id: "doc-2",
    type: "comprovante",
    file_name: "comprovante-2026-11-13-1.pdf",
    original_name: "pix-13-11.pdf",
    current_version: { ...aDocument().current_version, id: "v2", media: "document", content_type: "application/pdf", size_bytes: 90_112 },
    fields: { paid_on: "2026-11-13", amount: 1_098_000, bank: "Sicredi", transaction_id: "E2E123" },
    fields_source: "manual",
    links: [{ id: "l2", target: "settlement", title_id: TITLE, settlement_id: SETTLEMENT, settlement_reversed: false, label: "Baixa de 13/11/2026" }],
    ...overrides,
  });
}

export function aSettlementBlock(overrides: Partial<SettlementDocuments> = {}): SettlementDocuments {
  return { settlement_id: SETTLEMENT, reversed: false, kind: "payment", net: 1_098_000, settled_on: "2026-11-13", offset: null, documents: [aProof()], ...overrides };
}

export function documentsOf(overrides: Partial<TitleDocuments> = {}): TitleDocuments {
  return { own: [aDocument()], settlements: [aSettlementBlock()], by_type: {}, ...overrides };
}

export function serveDocuments(read: () => TitleDocuments) {
  server.use(rawHttp.get(`${API_URL}/titles/:id/documents`, () => HttpResponse.json({ data: read() })));
}

export function servePaymentDocuments(read: (paymentId: string | null) => FinanceDocument[] = () => []) {
  server.use(
    rawHttp.get(`${API_URL}/documents`, ({ request }) => {
      const data = read(new URL(request.url).searchParams.get("card_bill_payment_id"));
      return HttpResponse.json({ data, meta: { page: 1, per_page: 10, total: data.length } });
    }),
  );
}

export const URL_OF = (path: string) => `${API_URL}${path}`;

export type ParsedForm = {
  get: (name: string) => string | null;
  has: (name: string) => boolean;
  keys: () => string[];
  file: () => { name: string; type: string } | null;
};

export function parseMultipart(text: string, contentType: string): ParsedForm {
  const boundary = /boundary=(.+)$/.exec(contentType)?.[1] ?? "";
  const parts = text
    .split(`--${boundary}`)
    .map((part) => part.replace(/^\r\n/, ""))
    .filter((part) => part !== "" && !part.startsWith("--"))
    .map((part) => {
      const [head, ...rest] = part.split("\r\n\r\n");
      return {
        name: /name="([^"]*)"/.exec(head)?.[1] ?? "",
        filename: /filename="([^"]*)"/.exec(head)?.[1] ?? null,
        type: /Content-Type: (.+)/i.exec(head)?.[1]?.trim() ?? "",
        body: rest.join("\r\n\r\n").replace(/\r\n$/, ""),
      };
    });
  return {
    get: (name) => parts.find((part) => part.name === name && part.filename === null)?.body ?? null,
    has: (name) => parts.some((part) => part.name === name),
    keys: () => parts.map((part) => part.name),
    file: () => {
      const part = parts.find((each) => each.filename !== null);
      return part ? { name: part.filename ?? "", type: part.type } : null;
    },
  };
}
