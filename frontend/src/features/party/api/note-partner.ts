import { useQuery } from "@tanstack/react-query";

import { useActiveCompany } from "@/lib/account/active-company-context";
import { api, companyHeaders, dataOf } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";

type RegisteredPartner = components["schemas"]["PartnerDraftPartnerData"];

export type PartnerDraft = components["schemas"]["PartnerDraftFieldsData"];

export type NoteSource = { noteId: string } | { batchId: string; fileId: string };

export type NotePartner = {
  partner: RegisteredPartner | null;
  draft: PartnerDraft | null;
  nameAdjusted: boolean;
};

type NoteNames = { role: string | null; issuer: string | null; recipient: string | null };

type ImportedFile = {
  id: string;
  partner: RegisteredPartner | null;
  partner_draft: PartnerDraft | null;
  note: {
    issuer: { name: string | null } | null;
    recipient: { name: string | null } | null;
    company_role: string | null;
  } | null;
};

type ImportPage = { data: { files: ImportedFile[] }; meta: components["schemas"]["PageMeta"] };

type RequestOptions = { headers: ReturnType<typeof companyHeaders>; signal?: AbortSignal };

const notePartnerKey = (companyId: string | undefined, source: NoteSource) =>
  ["note-partner", companyId, source] as const;

function notePartner(
  partner: RegisteredPartner | null,
  draft: PartnerDraft | null,
  names: NoteNames | null,
): NotePartner {
  const written = names?.role === "issuer" ? names.recipient : names?.issuer;
  return {
    partner,
    draft,
    nameAdjusted: Boolean(draft?.name && written && written.trim() !== draft.name),
  };
}

async function fromNote(id: string, options: RequestOptions): Promise<NotePartner> {
  const request = { params: { path: { id } }, ...options };
  const [answer, note] = await Promise.all([
    api.GET("/invoices/{id}/partner-draft", request),
    api.GET("/invoices/{id}", request).then(
      (result) => dataOf(result).data,
      () => null,
    ),
  ]);
  const { partner, partner_draft: draft } = dataOf(answer).data;
  return notePartner(
    partner,
    draft,
    note && { role: note.company_role, issuer: note.issuer_name, recipient: note.recipient_name },
  );
}

async function fromImport(
  batchId: string,
  fileId: string,
  options: RequestOptions,
): Promise<NotePartner> {
  let read = 0;
  for (let page = 1; ; page += 1) {
    const result = await api.GET("/invoice-imports/{id}", {
      params: { path: { id: batchId }, query: { page } },
      ...options,
    });
    const { data, meta } = dataOf(result) as unknown as ImportPage;
    const file = data.files.find((each) => each.id === fileId);
    if (file) {
      const { partner, partner_draft: draft, note } = file;
      return notePartner(
        partner,
        draft,
        note && {
          role: note.company_role,
          issuer: note.issuer?.name ?? null,
          recipient: note.recipient?.name ?? null,
        },
      );
    }
    read += data.files.length;
    if (data.files.length === 0 || read >= meta.total) return notePartner(null, null, null);
  }
}

export function fetchNotePartner(
  source: NoteSource,
  companyId: string | undefined,
  signal?: AbortSignal,
): Promise<NotePartner> {
  const options = { headers: companyHeaders(companyId), signal };
  return "noteId" in source
    ? fromNote(source.noteId, options)
    : fromImport(source.batchId, source.fileId, options);
}

export function useNotePartner(source: NoteSource) {
  const companyId = useActiveCompany()?.company.id;
  return useQuery({
    queryKey: notePartnerKey(companyId, source),
    queryFn: ({ signal }) => fetchNotePartner(source, companyId, signal),
    staleTime: Infinity,
    gcTime: 0,
    refetchOnWindowFocus: false,
    refetchOnReconnect: false,
  });
}
