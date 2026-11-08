import type {
  ImportConfirmItem,
  ImportRowData,
  ImportSignature,
} from "./api-types";

export type Decision = {
  skip?: boolean;
  restore?: boolean;
  upgrade?: boolean;
  keepSignature?: boolean;
};

export type Decisions = Readonly<Record<string, Decision>>;

export type RowFilter = "all" | "needs" | "new" | "existing" | "refused";

export const ROW_FILTERS: readonly RowFilter[] = ["all", "needs", "new", "existing", "refused"];

export const FILTER_LABELS: Record<RowFilter, string> = {
  all: "Todos",
  needs: "Precisam de você",
  new: "Novas",
  existing: "Já cadastradas",
  refused: "Recusados",
};

const NEW_CODES = ["new", "new_attached", "pdf_ready", "pdf_with_xml"];
const EXISTING_CODES = ["already_imported", "duplicate_in_batch"];
const NEEDS_CODES = ["removed", "upgrade_available", "pdf_pending", "signature_not_verified"];
const TRUSTED: readonly (ImportSignature | null)[] = ["valid", "valid_legacy_chain"];
const BAD_SIGNATURES: readonly (ImportSignature | null)[] = ["invalid", "absent", "valid_unchained"];
const FINAL_STATUSES = ["imported", "restored", "upgraded", "already_imported", "skipped"];

export function isZip(row: ImportRowData): boolean {
  return row.media === "zip";
}

export function isFinal(row: ImportRowData): boolean {
  return FINAL_STATUSES.includes(row.status);
}

export function hasUnverifiedSignature(row: ImportRowData): boolean {
  return row.media === "xml" && !TRUSTED.includes(row.signature) && BAD_SIGNATURES.includes(row.signature);
}

export function needsRestore(row: ImportRowData): boolean {
  return row.status === "analysed" && row.result_code === "removed";
}

export function needsUpgrade(row: ImportRowData): boolean {
  return row.status === "analysed" && row.result_code === "upgrade_available";
}

export function needsSignatureCheck(row: ImportRowData): boolean {
  return (
    row.status === "analysed" &&
    hasUnverifiedSignature(row) &&
    [...NEW_CODES, "removed", "upgrade_available", "signature_not_verified"].includes(row.result_code ?? "")
  );
}

export function filterOf(row: ImportRowData): RowFilter | null {
  if (isZip(row)) return null;
  if (row.status === "refused") return "refused";
  if (row.status !== "analysed") return null;
  const code = row.result_code ?? "";
  if (NEEDS_CODES.includes(code) || needsSignatureCheck(row)) return "needs";
  if (NEW_CODES.includes(code)) return "new";
  if (EXISTING_CODES.includes(code)) return "existing";
  return null;
}

export function filterCounts(rows: readonly ImportRowData[], localRefused: number): Record<RowFilter, number> {
  const counts: Record<RowFilter, number> = { all: 0, needs: 0, new: 0, existing: 0, refused: localRefused };
  for (const row of rows) {
    if (row.status === "discarded") continue;
    counts.all += 1;
    const filter = filterOf(row);
    if (filter && filter !== "all") counts[filter] += 1;
  }
  counts.all += localRefused;
  return counts;
}

export function matchesFilter(row: ImportRowData, filter: RowFilter): boolean {
  if (filter === "all") return true;
  if (isZip(row)) return false;
  return filterOf(row) === filter;
}

export function willImport(row: ImportRowData, decision: Decision | undefined): boolean {
  if (row.status !== "analysed" || isZip(row)) return false;
  if (decision?.skip) return false;
  const code = row.result_code ?? "";
  if (needsSignatureCheck(row) && !decision?.keepSignature) return false;
  if (code === "removed") return decision?.restore === true;
  if (code === "upgrade_available") return decision?.upgrade === true;
  if (code === "signature_not_verified") return decision?.keepSignature === true;
  return NEW_CODES.includes(code);
}

export function buildItems(rows: readonly ImportRowData[], decisions: Decisions): ImportConfirmItem[] {
  const items: ImportConfirmItem[] = [];
  for (const row of rows) {
    if (isZip(row) || row.status !== "analysed") continue;
    const decision = decisions[row.id];
    if (!willImport(row, decision)) {
      items.push({ file_id: row.id, action: "skip" });
      continue;
    }
    const item: ImportConfirmItem = { file_id: row.id, action: "import" };
    if (decision?.keepSignature && needsSignatureCheck(row)) item.keep_unverified_signature = true;
    if (decision?.restore && needsRestore(row)) item.restore = true;
    if (decision?.upgrade && needsUpgrade(row)) item.upgrade = true;
    items.push(item);
  }
  return items;
}

export function importCount(rows: readonly ImportRowData[], decisions: Decisions): number {
  return rows.filter((row) => row.result_code !== "pdf_with_xml" && willImport(row, decisions[row.id])).length;
}

export function pendingRows(rows: readonly ImportRowData[], decisions: Decisions): ImportRowData[] {
  return rows.filter(
    (row) =>
      row.status === "analysed" &&
      filterOf(row) === "needs" &&
      !decisions[row.id]?.skip &&
      !willImport(row, decisions[row.id]),
  );
}

export type Confirmation = { row: ImportRowData; text: string };

export function confirmations(rows: readonly ImportRowData[], decisions: Decisions): Confirmation[] {
  const list: Confirmation[] = [];
  for (const row of rows) {
    const decision = decisions[row.id];
    if (!willImport(row, decision)) continue;
    const number = row.note?.number ?? "";
    const prefix = number ? `nota ${number}` : "sem número";
    if (decision?.keepSignature && needsSignatureCheck(row)) {
      list.push({ row, text: `${prefix}: mantida com "Assinatura não verificada"` });
    }
    if (decision?.restore && needsRestore(row)) list.push({ row, text: `${prefix}: restaurada` });
    if (decision?.upgrade && needsUpgrade(row)) list.push({ row, text: `${prefix}: dados vindos deste XML` });
  }
  return list;
}

export function isReading(row: ImportRowData): boolean {
  return row.status === "expanding";
}

export function hasRowInFlight(rows: readonly ImportRowData[]): boolean {
  return rows.some(isReading);
}

export const SIGNATURE_TEXTS = {
  tampered:
    "A assinatura digital desta nota não confere. O arquivo pode ter sido alterado depois de assinado.",
  signer: "Esta nota foi assinada por um certificado que não é do emitente.",
  validity: "O certificado que assinou esta nota não era válido na data de emissão.",
  absent: "Este XML não tem assinatura digital.",
  untrusted: "Não reconhecemos o certificado que assinou esta nota.",
  algorithm: "Esta nota usa um tipo de assinatura que o sistema não consegue conferir.",
  other: "Não foi possível verificar a assinatura digital desta nota.",
} as const;

const TAMPERED = ["digest_mismatch", "bad_signature", "reference_mismatch", "malformed"];

export function signatureText(row: Pick<ImportRowData, "signature" | "signature_problem">): string {
  const problem = row.signature_problem ?? "";
  if (TAMPERED.includes(problem)) return SIGNATURE_TEXTS.tampered;
  if (problem === "signer_not_issuer") return SIGNATURE_TEXTS.signer;
  if (problem === "certificate_not_valid_at_issue") return SIGNATURE_TEXTS.validity;
  if (problem === "unsupported_algorithm") return SIGNATURE_TEXTS.algorithm;
  if (row.signature === "absent" || problem === "absent") return SIGNATURE_TEXTS.absent;
  if (row.signature === "valid_unchained" || problem === "untrusted_chain") return SIGNATURE_TEXTS.untrusted;
  return SIGNATURE_TEXTS.other;
}

export function entriesOf(rows: readonly ImportRowData[], zipId: string): ImportRowData[] {
  return rows.filter((row) => row.parent_file_id === zipId && row.status !== "discarded");
}

export function orderRows(rows: readonly ImportRowData[]): ImportRowData[] {
  const visible = rows.filter((row) => row.status !== "discarded");
  const roots = visible.filter((row) => row.parent_file_id === null);
  const ordered: ImportRowData[] = [];
  for (const root of roots) {
    ordered.push(root);
    ordered.push(...visible.filter((row) => row.parent_file_id === root.id));
  }
  const placed = new Set(ordered.map((row) => row.id));
  ordered.push(...visible.filter((row) => !placed.has(row.id)));
  return ordered;
}
