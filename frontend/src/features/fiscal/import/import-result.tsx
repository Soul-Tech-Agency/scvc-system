"use client";

import { CircleCheck } from "lucide-react";
import Link from "next/link";
import { forwardRef, useState } from "react";

import { Button } from "@/components/ui/button";
import { errorMessage, isHandledByTheShell } from "@/lib/api/api-error";
import { fileNameFromDisposition, saveBlob } from "@/lib/files";
import { notify } from "@/lib/notify";

import { PendingButton } from "@/components/shared/pending-button";

import type { ImportRowData } from "./api-types";
import { downloadSummaryCsv } from "./import-api";
import { ImportFilter } from "./import-filter";
import { ImportList, type ListRow, type LocalHandlers } from "./import-list";
import { IMPORT_TEXTS } from "./import-texts";
import { RESULT_FILTER_LABELS, resultFilterOf, type ResultFilter } from "./row-result";

export function resultCounts(rows: readonly ImportRowData[]) {
  const counts = { imported: 0, restored: 0, existing: 0, refused: 0, skipped: 0, upgraded: 0 };
  for (const row of rows) {
    if (row.media === "zip") continue;
    if (row.status === "imported") counts.imported += 1;
    else if (row.status === "restored") counts.restored += 1;
    else if (row.status === "upgraded") counts.upgraded += 1;
    else if (row.status === "already_imported") counts.existing += 1;
    else if (row.status === "refused") counts.refused += 1;
    else if (row.status === "skipped") counts.skipped += 1;
  }
  return counts;
}

function plural(count: number, one: string, many: string): string {
  return `${count} ${count === 1 ? one : many}`;
}

export function summaryLine(rows: readonly ImportRowData[]): string {
  const c = resultCounts(rows);
  const parts = [plural(c.imported, "importada", "importadas")];
  if (c.restored > 0) parts.push(plural(c.restored, "restaurada", "restauradas"));
  if (c.upgraded > 0) parts.push(plural(c.upgraded, "confirmada pelo XML", "confirmadas pelo XML"));
  parts.push(plural(c.existing, "já importada", "já importadas"));
  parts.push(plural(c.refused, "recusada", "recusadas"));
  parts.push(plural(c.skipped, "não importada", "não importadas"));
  return parts.join(" · ");
}

export const ImportResultHeading = forwardRef<HTMLHeadingElement, { rows: readonly ImportRowData[] }>(
  function ImportResultHeading({ rows }, ref) {
    return (
      <div className="flex items-start gap-3">
        <CircleCheck aria-hidden="true" className="mt-1 size-6 shrink-0 text-success" />
        <div className="flex min-w-0 flex-col gap-1">
          <h2 ref={ref} tabIndex={-1} className="text-lg font-semibold">
            Importação concluída
          </h2>
          <p>{summaryLine(rows)}</p>
          <p className="text-sm text-muted-foreground">Nada mudou no estoque, nos contratos ou nas contas.</p>
        </div>
      </div>
    );
  },
);

export function ImportResult({
  batchId,
  rows,
  shared,
  canReadInvoices,
  localCount,
  headingRef,
}: {
  batchId: string;
  rows: readonly ImportRowData[];
  shared: ListRow;
  canReadInvoices: boolean;
  localCount: number;
  headingRef: React.Ref<HTMLHeadingElement>;
}) {
  const [filter, setFilter] = useState<ResultFilter>("all");
  const [downloading, setDownloading] = useState(false);
  const [downloaded, setDownloaded] = useState("");
  const noHandlers: LocalHandlers = { onCancel: () => undefined, onRetry: () => undefined, onRemove: () => undefined };

  const visible = rows.filter((row) => row.media !== "zip" || row.status === "refused");
  const counts: Record<ResultFilter, number> = { all: visible.length, imported: 0, existing: 0, refused: 0, skipped: 0 };
  for (const row of visible) {
    const key = resultFilterOf(row);
    if (key) counts[key] += 1;
  }
  const shown = visible.filter((row) => filter === "all" || resultFilterOf(row) === filter);

  const download = async () => {
    setDownloading(true);
    setDownloaded("");
    try {
      const { blob, fileName } = await downloadSummaryCsv(batchId);
      saveBlob(blob, fileNameFromDisposition(fileName) ?? "resumo-importacao.csv");
      setDownloaded("Arquivo baixado.");
    } catch (error) {
      if (!isHandledByTheShell(error)) notify.error(errorMessage(error));
    } finally {
      setDownloading(false);
    }
  };

  return (
    <section aria-label="Resultado da importação" className="flex flex-col gap-4">
      <ImportResultHeading ref={headingRef} rows={rows} />
      <div className="flex flex-wrap gap-2">
        <PendingButton type="button" variant="outline" pending={downloading} pendingLabel="Baixando…" onClick={() => void download()} className="max-md:h-11">
          Baixar resumo (CSV)
        </PendingButton>
        {canReadInvoices ? (
          <Button asChild variant="outline" className="max-md:h-11">
            <Link href="/fiscal/notas?operacao=none&periodo=todos">Ver notas sem operação</Link>
          </Button>
        ) : null}
        <Button asChild className="max-md:h-11">
          <Link href="/fiscal/importar">Importar mais notas</Link>
        </Button>
      </div>
      {localCount > 0 ? (
        <p className="text-sm text-muted-foreground">
          {`${localCount} ${localCount === 1 ? "arquivo não foi enviado e não aparece" : "arquivos não foram enviados e não aparecem"} no CSV.`}
        </p>
      ) : null}
      <span role="status" className="sr-only">
        {downloaded}
      </span>
      <ImportFilter
        label="Filtrar o resultado"
        value={filter}
        onChange={setFilter}
        options={(Object.keys(RESULT_FILTER_LABELS) as ResultFilter[]).map((value) => ({
          value,
          label: RESULT_FILTER_LABELS[value],
          count: counts[value],
        }))}
      />
      <ImportList rows={shown} locals={[]} shared={shared} localHandlers={noHandlers} phase="result" />
      <p className="text-sm text-muted-foreground">{IMPORT_TEXTS.nothingChanges}</p>
    </section>
  );
}
