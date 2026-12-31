import { json, send } from "./import-api";

export type TitleKind = "payable" | "receivable";

export type RegisteredBill = {
  kind: "purchase" | "sale" | "input_purchase" | "freight" | "title";
  id: string | null;
  label: string | null;
  date: string;
  amount: number;
};

export type TitleDraft = {
  invoice_id: string;
  kind: TitleKind;
  partner: { id: string; name: string | null } | null;
  partner_missing: boolean;
  installments: { number: number; due_on: string; amount: number }[];
  total: number;
  note_total: number;
  description: string;
  note_mark: "verified" | "signature_not_verified" | "without_xml";
  warnings: {
    total_differs: boolean;
    past_due: { count: number } | null;
    registered: RegisteredBill[];
    from_producer: boolean;
    file_unread: boolean;
  };
  existing_title: { id?: string; kind?: TitleKind; description?: string; hidden?: boolean } | null;
  draft_sha256: string;
};

export type TitleFromNoteResult = {
  created: boolean;
  data: { id: string } | null;
};

export async function fetchTitleDraft(invoiceId: string, signal?: AbortSignal): Promise<TitleDraft> {
  const response = await send("GET", `/fiscal-notes/${invoiceId}/title-draft`, { signal });
  return (await json<{ data: TitleDraft }>(response)).data;
}

export async function createTitleFromNote(body: {
  invoice_id: string;
  category_id: string;
  description?: string;
  draft_sha256: string;
  confirm_duplicate?: true;
}): Promise<TitleFromNoteResult> {
  const response = await send("POST", "/titles/from-fiscal-note", { body });
  return json<TitleFromNoteResult>(response);
}
