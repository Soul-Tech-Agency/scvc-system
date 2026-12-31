import { fetchInvoices, type Invoice } from "@/lib/records/invoices";

import type { InvoiceNoteValues } from "../schemas/invoice-attach-schema";

type NoteInFile = { accessKey: string; issuerDocument: string; issuedOn: string };

function first(parent: Document | Element, ...names: string[]): Element | undefined {
  return names.flatMap((name) => [...parent.getElementsByTagNameNS("*", name)])[0];
}

export function noteInXml(text: string): NoteInFile | null {
  const xml = new DOMParser().parseFromString(text, "application/xml");
  const issuer = first(xml, "emit");
  const accessKey = first(xml, "infNFe", "infCte")?.getAttribute("Id")?.slice("NFe".length);
  const issuerDocument = issuer && first(issuer, "CNPJ", "CPF")?.textContent;
  const issuedOn = first(xml, "dhEmi", "dEmi")?.textContent?.slice(0, "aaaa-mm-dd".length);
  return accessKey && issuerDocument && issuedOn ? { accessKey, issuerDocument, issuedOn } : null;
}

export async function findAttachedNote({
  xml,
  typed,
}: Pick<InvoiceNoteValues, "xml" | "typed">): Promise<Invoice | null> {
  const note = xml
    ? noteInXml(await xml.text())
    : typed && { accessKey: typed.access_key, issuerDocument: typed.issuer_document, issuedOn: typed.issued_on };
  if (!note?.accessKey) return null;
  const { data } = await fetchInvoices({
    document: note.issuerDocument,
    from: note.issuedOn,
    to: note.issuedOn,
    per_page: 100,
  });
  return data.find((invoice) => invoice.access_key === note.accessKey) ?? null;
}
