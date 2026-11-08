"use client";

import { Spinner } from "@/components/ui/spinner";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import {
  Table,
  TableBody,
  TableCaption,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from "@/components/ui/table";
import { formatFileSize } from "@/lib/files";
import { useMediaQuery } from "@/lib/use-media-query";

import type { ImportRowData } from "./api-types";
import {
  DateValue,
  FileName,
  NoteCell,
  PartnerCell,
  RemoveButton,
  ResultBadge,
  RowDetail,
  TotalValue,
  resultOf,
  type RowViewProps,
} from "./import-row";
import { IMPORT_TEXTS } from "./import-texts";
import type { LocalFile } from "./upload-queue";

export type ListRow = Omit<RowViewProps, "row" | "decision" | "searching" | "linkState"> & {
  decisionOf: (id: string) => RowViewProps["decision"];
  searchingIds: ReadonlySet<string>;
  linkStateOf?: (row: ImportRowData) => RowViewProps["linkState"];
};

export type LocalHandlers = {
  onCancel: (localId: string) => void;
  onRetry: (localId: string) => void;
  onRemove: (localId: string) => void;
};

function viewProps(shared: ListRow, row: ImportRowData): RowViewProps {
  return {
    ...shared,
    row,
    decision: shared.decisionOf(row.id),
    searching: shared.searchingIds.has(row.id),
    linkState: shared.linkStateOf?.(row),
  };
}

function LocalStatus({ item, handlers }: { item: LocalFile; handlers: LocalHandlers }) {
  const name = item.file.name;
  return (
    <div className="flex min-w-0 flex-col gap-1.5">
      {item.status === "queued" ? <Badge variant="outline">Na fila</Badge> : null}
      {item.status === "sending" ? (
        <Badge variant="outline">
          <Spinner aria-hidden="true" role={undefined} aria-label={undefined} className="motion-reduce:animate-none" />
          {`Enviando… ${item.progress}%`}
        </Badge>
      ) : null}
      {item.status === "failed" || item.status === "refused" ? <Badge variant="destructive">Não enviado</Badge> : null}
      {item.message ? <p className="text-sm wrap-anywhere">{item.message}</p> : null}
      <div className="flex flex-wrap gap-2">
        {item.status === "queued" || item.status === "sending" ? (
          <Button type="button" variant="ghost" size="sm" aria-label={`Cancelar ${name}`} onClick={() => handlers.onCancel(item.localId)} className="max-md:h-11">
            Cancelar
          </Button>
        ) : null}
        {item.status === "failed" && item.retryable ? (
          <Button type="button" variant="outline" size="sm" aria-label={`Tentar de novo ${name}`} onClick={() => handlers.onRetry(item.localId)} className="max-md:h-11">
            Tentar de novo
          </Button>
        ) : null}
        {item.status === "failed" || item.status === "refused" ? (
          <Button type="button" variant="ghost" size="sm" aria-label={`Tirar ${name} da lista`} onClick={() => handlers.onRemove(item.localId)} className="max-md:h-11">
            Tirar da lista
          </Button>
        ) : null}
      </div>
    </div>
  );
}

function LocalName({ item }: { item: LocalFile }) {
  return (
    <div className="min-w-0">
      <p className="truncate font-medium" title={item.file.name}>
        {item.file.name}
      </p>
      <p className="text-xs text-muted-foreground tabular-nums">{formatFileSize(item.file.size)}</p>
    </div>
  );
}

export function ImportList({
  rows,
  locals,
  shared,
  localHandlers,
  phase,
}: {
  rows: readonly ImportRowData[];
  locals: readonly LocalFile[];
  shared: ListRow;
  localHandlers: LocalHandlers;
  phase: "review" | "result";
}) {
  const wide = useMediaQuery("(min-width: 1024px)", true);
  if (!wide) {
    return (
      <ul aria-label={IMPORT_TEXTS.tableCaption} className="flex flex-col gap-3">
        {locals.map((item) => (
          <li key={item.localId} className="flex flex-col gap-2 rounded-lg border p-3">
            <LocalName item={item} />
            <LocalStatus item={item} handlers={localHandlers} />
          </li>
        ))}
        {rows.map((row) => (
          <RowCard key={row.id} props={viewProps(shared, row)} />
        ))}
      </ul>
    );
  }
  return (
    <div role="region" aria-label={IMPORT_TEXTS.tableCaption} tabIndex={0} className="overflow-x-auto rounded-lg border">
      <Table>
        <TableCaption className="sr-only">{IMPORT_TEXTS.tableCaption}</TableCaption>
        <TableHeader>
          <TableRow>
            <TableHead>Arquivo</TableHead>
            <TableHead>Nota</TableHead>
            <TableHead>Parceiro</TableHead>
            <TableHead>Data</TableHead>
            <TableHead className="text-right">Total</TableHead>
            <TableHead>Resultado</TableHead>
            {phase === "review" ? (
              <TableHead>
                <span className="sr-only">Tirar do lote</span>
              </TableHead>
            ) : null}
          </TableRow>
        </TableHeader>
        <TableBody>
          {locals.map((item) => (
            <TableRow key={item.localId}>
              <TableCell className="max-w-64">
                <LocalName item={item} />
              </TableCell>
              <TableCell colSpan={phase === "review" ? 6 : 5}>
                <LocalStatus item={item} handlers={localHandlers} />
              </TableCell>
            </TableRow>
          ))}
          {rows.map((row) => (
            <RowTable key={row.id} props={viewProps(shared, row)} phase={phase} />
          ))}
        </TableBody>
      </Table>
    </div>
  );
}

function RowTable({ props, phase }: { props: RowViewProps; phase: "review" | "result" }) {
  const { row } = props;
  const result = resultOf(props);
  const zip = row.media === "zip";
  const columns = phase === "review" ? 7 : 6;
  return (
    <TableRow data-row-id={row.id} tabIndex={-1}>
      <TableCell className="max-w-64 align-top">
        <FileName row={row} />
      </TableCell>
      {zip ? (
        <>
          <TableCell colSpan={phase === "review" ? 5 : 4} className="align-top text-sm">
            {row.status === "expanding" ? "Abrindo o .zip…" : `Expandido: ${props.nameOf(row.id) ? "" : ""}${row.message ?? ""}`.trim()}
            {row.status === "refused" ? <ResultBadge result={result} /> : null}
            {row.status === "refused" && result.line ? <p className="text-sm wrap-anywhere">{result.line}</p> : null}
          </TableCell>
          {phase === "review" ? (
            <TableCell className="align-top">
              <RemoveButton props={props} />
            </TableCell>
          ) : null}
        </>
      ) : (
        <>
          <TableCell className="align-top">
            <NoteCell row={row} />
          </TableCell>
          <TableCell className="max-w-64 align-top">
            <PartnerCell row={row} permissions={props.permissions} handlers={props.handlers} busy={props.busy} queueRunning={props.queueRunning} />
          </TableCell>
          <TableCell className="align-top">
            <DateValue row={row} />
          </TableCell>
          <TableCell className="text-right align-top">
            <TotalValue row={row} />
          </TableCell>
          <TableCell className="align-top">
            <div className="flex min-w-0 flex-col gap-2">
              <ResultBadge result={result} />
              <RowDetail props={props} result={result} />
            </div>
          </TableCell>
          {phase === "review" ? (
            <TableCell className="align-top">
              <RemoveButton props={props} />
            </TableCell>
          ) : null}
        </>
      )}
      <td hidden aria-hidden="true" data-columns={columns} />
    </TableRow>
  );
}

function RowCard({ props }: { props: RowViewProps }) {
  const { row } = props;
  const result = resultOf(props);
  const zip = row.media === "zip";
  return (
    <li data-row-id={row.id} tabIndex={-1} className="flex flex-col gap-2 rounded-lg border p-3">
      <div className="flex items-start justify-between gap-2">
        <FileName row={row} />
        <RemoveButton props={props} />
      </div>
      {zip ? (
        <>
          <p className="text-sm">{row.status === "expanding" ? "Abrindo o .zip…" : (row.message ?? "Expandido")}</p>
          {row.status === "refused" ? <ResultBadge result={result} /> : null}
          {row.status === "refused" && result.line ? <p className="text-sm wrap-anywhere">{result.line}</p> : null}
        </>
      ) : (
        <>
          <p className="text-sm">
            Nota <NoteCell row={row} />
          </p>
          <PartnerCell row={row} permissions={props.permissions} handlers={props.handlers} busy={props.busy} queueRunning={props.queueRunning} />
          <p className="text-sm">
            <DateValue row={row} /> · <TotalValue row={row} />
          </p>
          <ResultBadge result={result} />
          <RowDetail props={props} result={result} />
        </>
      )}
    </li>
  );
}
