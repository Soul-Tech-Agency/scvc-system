import type { ReactNode } from "react";

import { TextLink } from "@/components/shared/text-link";
import { shortText } from "@/lib/short-text";

import type { ImportRowData } from "./api-types";
import { IMPORT_TEXTS } from "./import-texts";
import { signatureText } from "./row-model";

export type BadgeVariant = "success" | "secondary" | "warning" | "destructive" | "outline";

export type RowResult = {
  variant: BadgeVariant;
  label: string;
  spinner?: boolean;
  line?: ReactNode;
  marks: string[];
};

export type ResultContext = {
  nameOf: (fileId: string) => string;
  canReadInvoice: boolean;
  canReadTitle: boolean;
  searching: boolean;
  skipped: boolean;
};

export function invoiceHref(id: string): string {
  return `/fiscal/notas/${id}`;
}

export function titleHref(id: string): string {
  return `/financeiro/contas-a-pagar/${id}`;
}

function seeNote(row: ImportRowData, ctx: ResultContext): ReactNode {
  const id = row.existing?.invoice_id ?? row.invoice_id;
  if (!id) return null;
  return ctx.canReadInvoice ? (
    <TextLink href={invoiceHref(id)} aria-label={`Ver a nota ${row.note?.number ?? ""}`.trim()}>
      Ver a nota
    </TextLink>
  ) : null;
}

function attachedLine(row: ImportRowData, ctx: ResultContext, prefix: string): ReactNode {
  const list = row.attached_to;
  if (list.length === 0) return null;
  const visible = ctx.canReadTitle && list.every((item) => item.description !== null);
  if (!visible) return `${prefix} uma conta`;
  if (list.length === 1) {
    return (
      <>
        {prefix} a conta{" "}
        <TextLink href={titleHref(list[0].title_id)}>{shortText(list[0].description ?? "")}</TextLink>
      </>
    );
  }
  return (
    <>
      {prefix} {list.length} contas:{" "}
      {list.map((item, index) => (
        <span key={item.title_id}>
          {index > 0 ? ", " : ""}
          <TextLink href={titleHref(item.title_id)}>{shortText(item.description ?? "")}</TextLink>
        </span>
      ))}
    </>
  );
}

function sourceMarks(row: ImportRowData): string[] {
  const marks: string[] = [];
  if (row.source === "pdf_typed" || row.result_code === "pdf_ready") marks.push("Sem XML");
  if (row.note?.company_role === "issuer") marks.push("Emitida por esta empresa");
  return marks;
}

export function reviewResult(row: ImportRowData, ctx: ResultContext): RowResult {
  const marks = sourceMarks(row);
  if (ctx.skipped) return { variant: "outline", label: "Não importar", marks };
  if (row.status === "expanding") {
    return { variant: "outline", label: "Lendo…", spinner: true, line: row.media === "zip" ? "Abrindo o .zip…" : undefined, marks };
  }
  if (row.status === "refused") return refusedResult(row, ctx, marks);
  const code = row.result_code ?? "";
  switch (code) {
    case "new":
      return { variant: "success", label: "Nova", marks };
    case "new_attached":
      return {
        variant: "success",
        label: "Nova",
        line: attachedLine(row, ctx, "Já é anexo de"),
        marks,
      };
    case "duplicate_in_batch":
      return {
        variant: "secondary",
        label: "Repetida no lote",
        line: row.duplicate_of ? `Mesma nota de ${ctx.nameOf(row.duplicate_of)}.` : row.message,
        marks,
      };
    case "already_imported":
      return existingResult(row, ctx, marks);
    case "removed":
      return { variant: "warning", label: "Precisa de você", line: "Esta nota foi removida.", marks };
    case "upgrade_available":
      return {
        variant: "warning",
        label: "Precisa de você",
        line: (
          <>
            Este XML confirma a nota já cadastrada. {seeNote(row, ctx)}
          </>
        ),
        marks,
      };
    case "signature_not_verified":
      return { variant: "warning", label: "Precisa de você", line: signatureText(row), marks };
    case "pdf_pending":
      return {
        variant: "warning",
        label: "Precisa de você",
        spinner: false,
        line: ctx.searching ? "Procurando a chave…" : "PDF: confira os dados.",
        marks,
      };
    case "pdf_ready":
      return { variant: "success", label: "Nova", line: "Dados digitados.", marks: [...new Set([...marks, "Sem XML"])] };
    case "month_closed":
      return { variant: "secondary", label: "Não importada", line: row.message, marks };
    case "pdf_with_xml":
      return {
        variant: "secondary",
        label: "Vai com o XML",
        line: row.paired_with ? `PDF da nota de ${ctx.nameOf(row.paired_with)}.` : undefined,
        marks,
      };
    default:
      return { variant: "outline", label: "Lendo…", spinner: true, marks };
  }
}

function existingResult(row: ImportRowData, ctx: ResultContext, marks: string[]): RowResult {
  if (row.existing?.issued_by_system) {
    return {
      variant: "secondary",
      label: "Já cadastrada",
      line: <>Esta nota foi emitida pelo sistema. {seeNote(row, ctx)}</>,
      marks,
    };
  }
  return {
    variant: "secondary",
    label: "Já importada",
    line: (
      <>
        {row.message ? `${row.message} ` : ""}
        {seeNote(row, ctx)}
      </>
    ),
    marks,
  };
}

function refusedResult(row: ImportRowData, ctx: ResultContext, marks: string[]): RowResult {
  const code = row.result_code ?? "";
  let line: ReactNode = row.message;
  if (code === "not_this_company") line = "Esta nota não é desta empresa.";
  else if (code === "homologation") line = "Esta nota é de homologação e não tem valor fiscal.";
  else if (code === "not_model_55") line = "Importe aqui só NF-e (modelo 55). CT-e continua pela tela da nota.";
  else if (code === "conflicting_content") {
    line = <>Conteúdo diferente da nota já cadastrada. {seeNote(row, ctx)}</>;
  } else if (code === "zip_timeout") {
    line = (
      <>
        {row.message} Tente enviar os arquivos soltos ou em um .zip menor.
      </>
    );
  }
  return { variant: "destructive", label: "Recusado", line, marks };
}

export function finalResult(row: ImportRowData, ctx: ResultContext): RowResult {
  const marks = sourceMarks(row);
  if (row.signature && row.signature !== "valid" && row.signature !== "valid_legacy_chain" && row.media === "xml" && row.status === "imported") {
    marks.push("Assinatura não verificada");
  }
  switch (row.status) {
    case "imported":
      return {
        variant: "success",
        label: "Importada",
        line:
          row.attached_to.length > 0 ? (
            <>{attachedLine(row, ctx, "Importada; já era anexo de")} </>
          ) : (
            seeNote(row, ctx)
          ),
        marks,
      };
    case "restored":
      return {
        variant: "success",
        label: "Restaurada",
        line: (
          <>
            {seeNote(row, ctx)} {IMPORT_TEXTS.restoredLine}
          </>
        ),
        marks,
      };
    case "upgraded":
      return { variant: "success", label: "Confirmada pelo XML", line: seeNote(row, ctx), marks };
    case "already_imported":
      return existingResult(row, ctx, marks);
    case "refused":
      return refusedResult(row, ctx, marks);
    case "skipped":
      return { variant: "outline", label: "Não importada", line: skippedLine(row), marks };
    default:
      return { variant: "outline", label: "Lendo…", marks };
  }
}

function skippedLine(row: ImportRowData): ReactNode {
  if (row.result_code === "pdf_not_attached") return IMPORT_TEXTS.pdfNotAttached;
  if (row.result_code === "pdf_fields_missing") return IMPORT_TEXTS.pdfFieldsMissing;
  return null;
}

export type ResultFilter = "all" | "imported" | "existing" | "refused" | "skipped";

export const RESULT_FILTER_LABELS: Record<ResultFilter, string> = {
  all: "Todos",
  imported: "Importadas",
  existing: "Já cadastradas",
  refused: "Recusados",
  skipped: "Não importadas",
};

export function resultFilterOf(row: ImportRowData): ResultFilter | null {
  if (row.media === "zip") return null;
  if (["imported", "restored", "upgraded"].includes(row.status)) return "imported";
  if (row.status === "already_imported") return "existing";
  if (row.status === "refused") return "refused";
  if (row.status === "skipped") return "skipped";
  return null;
}
