import { z } from "zod";

import {
  accessKeySchema,
  dateSchema,
  documentSchema,
  isInvalidNumber,
  moneySchema,
  optionalAccessKeySchema,
  optionalDocumentSchema,
  type FileFieldValue,
  type NumberFieldValue,
} from "@/lib/form-schemas";
import type { InvoiceOperation } from "@/lib/records/invoices";

import { asInvoiceKind, asInvoiceOperation, type InvoiceKind } from "../lib/labels";

export const XML_ACCEPT = ".xml";
export const PDF_ACCEPT = ".pdf";
export const XML_MAX_BYTES = 1_048_576;
export const PDF_MAX_BYTES = 5_242_880;

export const ATTACH_MESSAGES = {
  files: "Envie o XML, o PDF ou os dois.",
  xmlType: "Use o arquivo XML da nota, com final .xml.",
  xmlTooLarge: "O XML passa de 1 MB. Escolha um arquivo menor.",
  pdfType: "Use o arquivo PDF da nota, com final .pdf.",
  pdfTooLarge: "O PDF passa de 5 MB. Escolha um arquivo menor.",
  empty: "O arquivo está vazio.",
  kind: "Escolha a espécie da nota.",
  number: "Informe o número da nota.",
  issuerName: "Informe o nome de quem emitiu a nota.",
  total: "Informe o valor total.",
  operation: "Escolha a que a nota se refere, ou deixe sem vínculo.",
} as const;

export const XML_FILE_MESSAGES = {
  type: ATTACH_MESSAGES.xmlType,
  tooLarge: ATTACH_MESSAGES.xmlTooLarge,
  empty: ATTACH_MESSAGES.empty,
};

export const PDF_FILE_MESSAGES = {
  type: ATTACH_MESSAGES.pdfType,
  tooLarge: ATTACH_MESSAGES.pdfTooLarge,
  empty: ATTACH_MESSAGES.empty,
};

export type TypedInvoiceFields = {
  kind: InvoiceKind;
  access_key: string | null;
  number: string;
  series: string | null;
  issuer_name: string;
  issuer_document: string;
  recipient_document: string | null;
  issued_on: string;
  total: number;
};

export type InvoiceNoteValues = {
  xml: File | null;
  pdf: File | null;
  typed: TypedInvoiceFields | null;
  operation: InvoiceOperation | null;
  operation_id: string | null;
};

export type InvoiceNoteInput = {
  xml: FileFieldValue;
  pdf: FileFieldValue;
  kind: string;
  access_key: string;
  number: string;
  series: string;
  issuer_name: string;
  issuer_document: string;
  recipient_document: string;
  issued_on: string;
  total: NumberFieldValue;
  operation: string | null;
  operation_id: string | null;
};

export const EMPTY_INVOICE_NOTE: InvoiceNoteInput = {
  xml: null,
  pdf: null,
  kind: "nfe",
  access_key: "",
  number: "",
  series: "",
  issuer_name: "",
  issuer_document: "",
  recipient_document: "",
  issued_on: "",
  total: null,
  operation: null,
  operation_id: null,
};

type Mode = { files: boolean; typed: "without-xml" | "always" | "never" };

const fileValue = z.custom<FileFieldValue>(() => true);

const rawSchema = z.object({
  xml: fileValue,
  pdf: fileValue,
  kind: z.string(),
  access_key: z.string(),
  number: z.string(),
  series: z.string(),
  issuer_name: z.string(),
  issuer_document: z.string(),
  recipient_document: z.string(),
  issued_on: z.string(),
  total: z.custom<NumberFieldValue>(() => true),
  operation: z.string().nullable(),
  operation_id: z.string().nullable(),
});

function fileOf(value: unknown): File | null {
  return value instanceof File ? value : null;
}

export function invoiceNoteSchema(mode: Mode) {
  return rawSchema.transform((raw, context): InvoiceNoteValues => {
    let failed = false;
    const fail = (path: keyof InvoiceNoteInput, message: string) => {
      failed = true;
      context.addIssue({ code: "custom", message, path: [path], input: raw[path] });
    };
    const check = <T>(path: keyof InvoiceNoteInput, schema: z.ZodType<T>, value: unknown): T | null => {
      const parsed = schema.safeParse(value);
      if (parsed.success) return parsed.data;
      fail(path, parsed.error.issues[0]?.message ?? "");
      return null;
    };

    const xml = fileOf(raw.xml);
    const pdf = fileOf(raw.pdf);
    if (mode.files) {
      if (isInvalidNumber(raw.xml)) fail("xml", raw.xml.invalid);
      if (isInvalidNumber(raw.pdf)) fail("pdf", raw.pdf.invalid);
      if (!isInvalidNumber(raw.xml) && !isInvalidNumber(raw.pdf) && !xml && !pdf) {
        fail("xml", ATTACH_MESSAGES.files);
      }
    }

    const wantsTyped =
      mode.typed === "always" || (mode.typed === "without-xml" && !xml && !isInvalidNumber(raw.xml));
    let typed: TypedInvoiceFields | null = null;
    if (wantsTyped) {
      const kind = asInvoiceKind(raw.kind);
      if (!kind) fail("kind", ATTACH_MESSAGES.kind);
      const accessKey = check(
        "access_key",
        kind === "other" ? optionalAccessKeySchema() : accessKeySchema(),
        raw.access_key,
      );
      const number = raw.number.trim();
      if (number === "") fail("number", ATTACH_MESSAGES.number);
      const issuerName = raw.issuer_name.trim();
      if (issuerName === "") fail("issuer_name", ATTACH_MESSAGES.issuerName);
      const issuerDocument = check("issuer_document", documentSchema(), raw.issuer_document);
      const recipientDocument = check("recipient_document", optionalDocumentSchema(), raw.recipient_document);
      const issuedOn = check("issued_on", dateSchema(), raw.issued_on);
      const total = check("total", moneySchema({ requiredMessage: ATTACH_MESSAGES.total }), raw.total);
      if (kind && issuerDocument !== null && issuedOn !== null && total !== null) {
        typed = {
          kind,
          access_key: accessKey,
          number,
          series: raw.series.trim() || null,
          issuer_name: issuerName,
          issuer_document: issuerDocument,
          recipient_document: recipientDocument,
          issued_on: issuedOn,
          total,
        };
      }
    }

    const operation = asInvoiceOperation(raw.operation);
    if (operation && !raw.operation_id) fail("operation_id", ATTACH_MESSAGES.operation);

    if (failed) return z.NEVER;
    return {
      xml,
      pdf,
      typed,
      operation,
      operation_id: operation ? raw.operation_id : null,
    };
  });
}
