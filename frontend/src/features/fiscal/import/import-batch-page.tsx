"use client";

import { useQueryClient } from "@tanstack/react-query";
import { CircleAlert, TriangleAlert } from "lucide-react";
import Link from "next/link";
import { useRouter, useSearchParams } from "next/navigation";
import { useCallback, useEffect, useMemo, useRef, useState, useSyncExternalStore } from "react";

import { ErrorState } from "@/components/shared/error-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { PageBreadcrumb } from "@/components/shared/page-breadcrumb";
import { PageHeader } from "@/components/shared/page-header";
import { PendingButton } from "@/components/shared/pending-button";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Progress } from "@/components/ui/progress";
import { Skeleton } from "@/components/ui/skeleton";
import { useActiveCompany, useCan, useCanAny } from "@/lib/account/active-company-context";
import { errorMessage, isApiError, isHandledByTheShell } from "@/lib/api/api-error";
import { formatDateTime } from "@/lib/formatters";
import { notify } from "@/lib/notify";
import { FINANCE_SCOPE } from "@/lib/records/finance-keys";
import { invoiceKeys } from "@/lib/records/invoices";

import { isForbidden, isNotFound } from "../lib/page-errors";
import type { ImportBatch, ImportRowData } from "./api-types";
import { linkInvoice } from "./import-api";
import { ImportConfirmDialog } from "./import-confirm-dialog";
import { ImportDropZone } from "./import-drop-zone";
import { ImportFilter } from "./import-filter";
import { ImportList, type ListRow } from "./import-list";
import {
  importKeys,
  replaceRow,
  useBatch,
  useConfirmBatch,
  useDiscardBatch,
  useDiscardFile,
} from "./import-queries";
import { ImportResult, plural } from "./import-result";
import { IMPORT_TEXTS, discardBatchText, importButtonLabel, removeFileText } from "./import-texts";
import { PdfFieldsDialog, type PdfDialogMode } from "./pdf-fields-dialog";
import { usePolite } from "./polite";
import {
  FILTER_LABELS,
  ROW_FILTERS,
  buildItems,
  confirmations,
  entriesOf,
  filterCounts,
  importCount,
  isReading,
  matchesFilter,
  orderRows,
  pendingRows,
  type Decision,
  type Decisions,
  type RowFilter,
} from "./row-model";
import { SimpleConfirm } from "./simple-confirm";
import { MAX_BATCH_FILES, queueFor, splitByCapacity, type QueueSnapshot } from "./upload-queue";
import { eraseHandoff, peekHandoff, saveHandoff } from "./handoff";
import { useKeySearch } from "./use-pdf-key-search";

type RowLink = { pending: boolean; label: string | null; operationId: string | null; conflict?: string };

const LIST_PATH = "/fiscal/notas";
const TRAIL = [
  { label: "Notas", href: LIST_PATH },
] as const;

function BatchSkeleton() {
  return (
    <div aria-hidden="true" className="flex flex-col gap-3">
      <Skeleton className="h-16 w-full" />
      {Array.from({ length: 8 }, (_, index) => (
        <Skeleton key={index} className="h-10 w-full" />
      ))}
    </div>
  );
}

function NotFoundBatch() {
  return (
    <div className="flex flex-col items-start gap-3">
      <h1 className="text-xl font-semibold">{IMPORT_TEXTS.notFoundTitle}</h1>
      <p>{IMPORT_TEXTS.notFoundText}</p>
      <Button asChild>
        <Link href="/fiscal/importar">Importar notas</Link>
      </Button>
    </div>
  );
}

export function ImportBatchPage({ batchId }: { batchId: string }) {
  const router = useRouter();
  const queryClient = useQueryClient();
  const active = useActiveCompany();
  const canCreate = useCanAny(["invoice:create", "invoice_import:create"]);
  const canReadInvoice = useCan("invoice:read");
  const canUpdateInvoice = useCan("invoice:update");
  const canReadTitle = useCan("title:read");
  const canReadPartner = useCan("partner:read");
  const canCreatePartner = useCan("partner:create");
  const polite = usePolite();
  const announce = polite.announce;

  const queue = useMemo(() => queueFor(batchId), [batchId]);
  const snapshot: QueueSnapshot = useSyncExternalStore(queue.subscribe, queue.getSnapshot, queue.getSnapshot);

  const batchQuery = useBatch(batchId, { polling: false });
  const batch: ImportBatch | undefined = batchQuery.data;
  const confirm = useConfirmBatch(batchId);
  const discardBatch = useDiscardBatch();
  const discardFile = useDiscardFile(batchId);

  const [stored] = useState(() => (active?.userId ? peekHandoff(active.userId, active.company.id, batchId) : null));
  const returned = stored !== null;
  const partnerRegistered = useSearchParams().get("parceiro") !== null;
  const [decisions, setDecisions] = useState<Decisions>(() => {
    const next: Record<string, Decision> = {};
    for (const [id, value] of Object.entries(stored ?? {})) {
      next[id] = { skip: value.skip };
    }
    return next;
  });
  const [filter, setFilter] = useState<RowFilter>("all");
  const [pdfRowId, setPdfRowId] = useState<string | null>(null);
  const [confirmOpen, setConfirmOpen] = useState(false);
  const [discardOpen, setDiscardOpen] = useState(false);
  const [leaveOpen, setLeaveOpen] = useState(false);
  const [removeTarget, setRemoveTarget] = useState<ImportRowData | null>(null);
  const [notice, setNotice] = useState<"changed" | "in-progress" | "unknown" | null>(null);
  const [summary, setSummary] = useState<ImportRowData[] | null>(null);
  const [links, setLinks] = useState<Record<string, RowLink>>({});
  const [openedAt] = useState(() => Date.now());
  const noticeRef = useRef<HTMLDivElement>(null);
  const resultHeading = useRef<HTMLHeadingElement>(null);

  const rows = useMemo(() => orderRows(batch?.files ?? []), [batch?.files]);
  const confirmed = batch?.status === "confirmed";
  const open = batch?.status === "open";
  const linkedByAnother = (row: ImportRowData) =>
    Object.entries(links).some(([id, link]) => id !== row.id && link.operationId === row.link_suggestion?.id);
  const finalRows = (confirmed ? rows : summary)?.map((row) =>
    linkedByAnother(row) ? { ...row, link_suggestion: null } : row,
  );

  const onPatched = useCallback(
    (row: ImportRowData) => {
      replaceRow(queryClient, batchId, row);
      void queryClient.invalidateQueries({ queryKey: importKeys.batch(batchId) });
    },
    [queryClient, batchId],
  );
  const search = useKeySearch({ batchId, rows, enabled: open === true, onPatched });
  const remember = search.remember;

  useEffect(() => {
    queue.setEvents({
      onUploaded: ({ file, result }) => {
        if (result.status === 200) announce(`${file.name} já estava no lote.`);
        replaceRow(queryClient, batchId, result.row);
        if (result.row.media === "pdf") remember(result.row.id, file);
      },
      onSessionEnded: () => void queryClient.invalidateQueries({ queryKey: importKeys.batch(batchId) }),
      onBatchClosed: () => void queryClient.invalidateQueries({ queryKey: importKeys.batch(batchId) }),
    });
    return () => queue.setEvents({});
  }, [queue, queryClient, batchId, remember, announce]);

  useEffect(() => {
    if (!active?.userId || !returned) return;
    eraseHandoff(active.userId, active.company.id, batchId);
  }, [active, batchId, returned]);

  useEffect(() => {
    if (!partnerRegistered) return;
    router.replace(`/fiscal/importar/${batchId}`);
    void queryClient.invalidateQueries({ queryKey: importKeys.batch(batchId) });
    announce("Parceiro cadastrado.");
  }, [partnerRegistered, batchId, router, queryClient, announce]);

  const wasRunning = useRef(false);
  useEffect(() => {
    if (wasRunning.current && !snapshot.running) {
      void queryClient.invalidateQueries({ queryKey: importKeys.batch(batchId) });
    }
    wasRunning.current = snapshot.running;
  }, [snapshot.running, queryClient, batchId]);

  useEffect(() => {
    if (!snapshot.running) return;
    const guard = (event: BeforeUnloadEvent) => event.preventDefault();
    window.addEventListener("beforeunload", guard);
    return () => window.removeEventListener("beforeunload", guard);
  }, [snapshot.running]);

  useEffect(() => {
    const stop = (event: Event) => event.preventDefault();
    window.addEventListener("dragover", stop);
    window.addEventListener("drop", stop);
    return () => {
      window.removeEventListener("dragover", stop);
      window.removeEventListener("drop", stop);
    };
  }, []);

  useEffect(() => {
    if (confirmed && summary === null) resultHeading.current?.focus();
  }, [confirmed, summary]);

  useEffect(() => {
    if (notice) noticeRef.current?.focus();
  }, [notice]);

  const refusedLocal = snapshot.items.filter((item) => item.status === "refused" || item.status === "failed").length;
  const counts = filterCounts(rows, refusedLocal);
  const counted = rows.filter((row) => row.status !== "expanded");
  const total = counted.length;
  const analysed = counted.filter((row) => !isReading(row)).length;
  const sending = snapshot.items.filter((item) => item.status === "queued" || item.status === "sending").length;
  const expected = total + sending;
  const progressText = `${analysed} de ${plural(expected, "arquivo analisado", "arquivos analisados")}`;
  const doneText = `Análise concluída: ${[
    plural(counts.new, "nova", "novas"),
    plural(counts.needs, "precisa de você", "precisam de você"),
    plural(counts.refused, "recusado", "recusados"),
  ].join(", ")}.`;
  const expanding = rows.some(isReading);
  const reading = expanding || search.waiting;
  const busy = confirm.isPending || notice === "in-progress" || batch?.status === "confirming";
  const count = importCount(rows, decisions);
  const pending = pendingRows(rows, decisions);
  const visible = rows.filter((row) => matchesFilter(row, filter));
  const expired = batch?.status === "expired" || (batch ? new Date(batch.expires_at).getTime() < openedAt : false);

  const quarter = useRef<number | null>(null);
  useEffect(() => {
    if (sending > 0 || reading) {
      if (quarter.current === null && sending === 0 && !expanding) return;
      const now = Math.floor((4 * analysed) / expected);
      if (quarter.current !== null && now > quarter.current && now < 4) announce(`${progressText}.`);
      quarter.current = now;
      return;
    }
    if (quarter.current === null || batchQuery.isFetching) return;
    if (queryClient.isFetching({ queryKey: importKeys.batch(batchId) }) > 0) return;
    quarter.current = null;
    announce(doneText);
  }, [sending, reading, expanding, analysed, expected, progressText, doneText, batchQuery.isFetching, queryClient, batchId, announce]);

  const handleFiles = (files: File[]) => {
    const room = MAX_BATCH_FILES - total - snapshot.items.filter((item) => item.status !== "refused").length;
    const { kept, left } = splitByCapacity(files, room);
    if (left.length > 0) queue.noteLeftOut(left.map((file) => file.name));
    if (kept.length > 0) queue.add(kept);
    polite.announce(`${kept.length} ${kept.length === 1 ? "arquivo adicionado" : "arquivos adicionados"}.`);
  };

  const handleDecision = (fileId: string, change: Decision) => {
    setDecisions((current) => ({ ...current, [fileId]: { ...current[fileId], ...change } }));
  };

  const doRemove = (row: ImportRowData) => {
    discardFile.mutate(row.id, {
      onSuccess: () => announce(`${row.original_name} saiu do lote.`),
      onError: (error) => {
        if (isApiError(error) && error.code === "invoice_import_in_progress") setNotice("in-progress");
        else if (!isHandledByTheShell(error)) notify.error(errorMessage(error));
      },
    });
  };

  const handleRemove = (row: ImportRowData) => {
    const entries = entriesOf(rows, row.id).length;
    if (row.media === "zip" || (row.media === "pdf" && row.fields)) setRemoveTarget(row);
    else if (entries === 0) doRemove(row);
  };

  const removeText = (row: ImportRowData): string => {
    if (row.media === "pdf") return removeFileText("pdf-data", 0);
    if (row.status === "expanding") return removeFileText("zip-expanding", 0);
    const entries = entriesOf(rows, row.id).length;
    return entries === 1 ? removeFileText("zip-one", 1) : removeFileText("zip-many", entries);
  };

  const handleConfirm = () => {
    if (!batch) return;
    announce("Importando as notas…");
    confirm.mutate(
      { sha: batch.analysis_sha256, items: buildItems(rows, decisions) },
      {
        onSuccess: (result) => {
          setConfirmOpen(false);
          setSummary(result);
          const imported = result.filter((row) => ["imported", "restored", "upgraded"].includes(row.status)).length;
          const refused = result.filter((row) => row.status === "refused").length;
          polite.announce(
            `Importação concluída: ${plural(imported, "importada", "importadas")}, ${plural(refused, "recusada", "recusadas")}.`,
          );
        },
        onError: (error) => {
          setConfirmOpen(false);
          if (isApiError(error) && error.status === 409 && error.code === "invoice_import_changed") setNotice("changed");
          else if (isApiError(error) && error.status === 409 && error.code === "invoice_import_in_progress") setNotice("in-progress");
          else if (isApiError(error) && error.status === 422 && error.code === "invalid") setNotice("changed");
          else if (isApiError(error) && error.code === "invoice_import_closed") void batchQuery.refetch();
          else if (!isApiError(error) || error.status >= 500) setNotice("unknown");
          else if (!isHandledByTheShell(error)) notify.error(errorMessage(error));
        },
      },
    );
  };

  const handlePress = () => {
    if (confirmations(rows, decisions).length > 0 || pending.length > 0) setConfirmOpen(true);
    else handleConfirm();
  };

  const handleDiscard = () => {
    discardBatch.mutate(batchId, {
      onSuccess: () => {
        queue.abort();
        setDiscardOpen(false);
        notify.success("Lote descartado.");
        router.replace("/fiscal/importar");
      },
      onError: (error) => {
        setDiscardOpen(false);
        if (isApiError(error) && error.code === "invoice_import_in_progress") setNotice("in-progress");
        else if (isApiError(error) && error.code === "invoice_import_closed") void batchQuery.refetch();
        else if (!isHandledByTheShell(error)) notify.error(errorMessage(error));
      },
    });
  };

  const handleRegisterPartner = (row: ImportRowData) => {
    if (active?.userId) {
      const stored: Record<string, { skip?: boolean }> = {};
      for (const [id, value] of Object.entries(decisions)) if (value.skip) stored[id] = { skip: true };
      saveHandoff(active.userId, active.company.id, batchId, stored);
    }
    const back = encodeURIComponent(`/fiscal/importar/${batchId}`);
    router.push(`/parceiros/novo?lote=${batchId}&arquivo=${row.id}&retorno=${back}`);
  };

  const handleLink = (row: ImportRowData) => {
    const suggestion = row.link_suggestion;
    if (!suggestion || !row.invoice_id) return;
    const setLink = (link: RowLink) => setLinks((current) => ({ ...current, [row.id]: link }));
    setLink({ pending: true, label: null, operationId: suggestion.id });
    linkInvoice(row.invoice_id, suggestion.kind, suggestion.id)
      .then(
        () => {
          setLink({ pending: false, label: suggestion.label, operationId: suggestion.id });
          polite.announce(`Vinculada a ${suggestion.label}`);
        },
        (error: unknown) => {
          const conflict = isApiError(error) && error.status === 409 ? error.message : undefined;
          setLink({ pending: false, label: null, operationId: null, conflict });
          if (!conflict && !isHandledByTheShell(error)) notify.error(errorMessage(error));
        },
      )
      .finally(() => {
        void queryClient.invalidateQueries({ queryKey: importKeys.batch(batchId) });
        void queryClient.invalidateQueries({ queryKey: invoiceKeys.all });
        void queryClient.invalidateQueries({ queryKey: [FINANCE_SCOPE] });
      });
  };

  const handleRefreshLink = (row: ImportRowData) => {
    setLinks((current) => ({ ...current, [row.id]: { pending: false, label: null, operationId: null } }));
    document.querySelector<HTMLElement>(`[data-row-id="${row.id}"]`)?.focus();
    void batchQuery.refetch();
  };

  const nameOf = (fileId: string) => batch?.files.find((file) => file.id === fileId)?.original_name ?? "";

  const shared: ListRow = {
    phase: confirmed || summary ? "result" : "review",
    decisionOf: (id) => decisions[id],
    searchingIds: search.searching,
    busy,
    queueRunning: snapshot.running,
    permissions: {
      canReadInvoice,
      canReadTitle,
      canReadPartner,
      canCreatePartner,
      canLink: canUpdateInvoice,
    },
    handlers: {
      onDecision: handleDecision,
      onOpenPdf: (row) => setPdfRowId(row.id),
      onRegisterPartner: handleRegisterPartner,
      onRemove: handleRemove,
      onLink: handleLink,
      onRefreshLink: handleRefreshLink,
    },
    nameOf,
    linkStateOf: (row) => {
      const state = links[row.id];
      return state ? { pending: state.pending, linkedLabel: state.label, conflict: state.conflict } : undefined;
    },
  };

  const header = (
    <PageHeader
      title={IMPORT_TEXTS.title}
      breadcrumb={<PageBreadcrumb trail={TRAIL} current={IMPORT_TEXTS.title} />}
      description={
        batch
          ? expired || batch.status === "expired"
            ? "Lote expirado"
            : confirmed
              ? undefined
              : `Lote aberto até ${formatDateTime(batch.expires_at)}`
          : undefined
      }
    />
  );

  if (!canCreate && !batchQuery.isPending) return <ForbiddenState />;
  if (batchQuery.isPending) {
    return (
      <>
        {header}
        <BatchSkeleton />
        {polite.region}
      </>
    );
  }
  if (!batch) {
    const error = batchQuery.error;
    if (isForbidden(error)) return <ForbiddenState />;
    if (isNotFound(error)) return <NotFoundBatch />;
    return (
      <>
        {header}
        <ErrorState onRetry={() => void batchQuery.refetch()} description={error ? errorMessage(error) : undefined} />
      </>
    );
  }

  if (batch.status === "discarded") {
    return (
      <>
        {header}
        <Alert variant="warning">
          <TriangleAlert aria-hidden="true" />
          <AlertDescription>
            <p>{IMPORT_TEXTS.discardedAlert}</p>
            <Button asChild className="mt-2">
              <Link href="/fiscal/importar">Importar notas</Link>
            </Button>
          </AlertDescription>
        </Alert>
      </>
    );
  }

  if (finalRows) {
    return (
      <>
        {header}
        <ImportResult
          batchId={batchId}
          rows={finalRows}
          shared={shared}
          canReadInvoices={canReadInvoice}
          localCount={refusedLocal}
          headingRef={resultHeading}
        />
        {polite.region}
      </>
    );
  }

  if (batch.status === "expired") {
    return (
      <>
        {header}
        <Alert variant="warning">
          <TriangleAlert aria-hidden="true" />
          <AlertDescription>
            <p>{`Este lote expirou em ${formatDateTime(batch.expires_at)} e os arquivos foram apagados. Nada foi importado.`}</p>
            <Button asChild className="mt-2">
              <Link href="/fiscal/importar">Importar notas</Link>
            </Button>
          </AlertDescription>
        </Alert>
      </>
    );
  }

  const pdfRow = pdfRowId ? rows.find((row) => row.id === pdfRowId) : undefined;
  const pdfMode: PdfDialogMode = pdfRow
    ? search.downloadFailed.has(pdfRow.id)
      ? "download-failed"
      : search.foundKeys.has(pdfRow.id)
        ? "found"
        : "none"
    : "none";
  const disabledImport = busy || snapshot.running || batchQuery.isFetching || reading || count === 0 || expired;
  const disabledHint = snapshot.running || reading ? IMPORT_TEXTS.waitReading : count === 0 && !reading ? IMPORT_TEXTS.nothingReady : null;
  const anyDecision = Object.values(decisions).some((value) => value.skip || value.restore || value.upgrade || value.keepSignature);
  const filterOptions = ROW_FILTERS.map((value) => ({ value, label: FILTER_LABELS[value], count: counts[value] }));

  return (
    <>
      {header}
      <div className="flex flex-col gap-4">
        {batch.source === "assistant" ? (
          <Alert variant="info">
            <CircleAlert aria-hidden="true" />
            <AlertDescription>
              <p>{IMPORT_TEXTS.assistantBatch}</p>
              {anyDecision ? <p>{IMPORT_TEXTS.assistantChoices}</p> : null}
            </AlertDescription>
          </Alert>
        ) : null}
        {notice ? (
          <div ref={noticeRef} tabIndex={-1} role="alert">
            <Alert variant={notice === "in-progress" ? "info" : "warning"}>
              <CircleAlert aria-hidden="true" />
              <AlertDescription>
                <p>
                  {notice === "changed"
                    ? IMPORT_TEXTS.changed
                    : notice === "in-progress"
                      ? IMPORT_TEXTS.inProgress
                      : IMPORT_TEXTS.unknownResult}
                </p>
                {notice === "unknown" ? (
                  <Button
                    type="button"
                    variant="outline"
                    size="sm"
                    className="max-md:h-11"
                    onClick={() => {
                      setNotice(null);
                      void batchQuery.refetch();
                    }}
                  >
                    Conferir
                  </Button>
                ) : null}
              </AlertDescription>
            </Alert>
          </div>
        ) : null}
        {snapshot.blocked ? (
          <Alert variant="warning">
            <TriangleAlert aria-hidden="true" />
            <AlertDescription>{snapshot.blocked}</AlertDescription>
          </Alert>
        ) : null}
        {snapshot.leftOut.length > 0 ? (
          <Alert variant="warning">
            <TriangleAlert aria-hidden="true" />
            <AlertDescription>
              <p>
                {`Só cabem ${MAX_BATCH_FILES} arquivos em um lote. ${plural(snapshot.leftOut.length, "ficou", "ficaram")} de fora: envie em outro lote.`}
              </p>
              <details>
                <summary>Ver os nomes</summary>
                <ul className="list-disc pl-5">
                  {snapshot.leftOut.map((name) => (
                    <li key={name} className="wrap-anywhere">
                      {name}
                    </li>
                  ))}
                </ul>
              </details>
            </AlertDescription>
          </Alert>
        ) : null}
        <div className="flex flex-wrap items-center justify-between gap-2">
          <ImportDropZone
            compact
            disabled={busy || expired}
            onFiles={handleFiles}
            onFolder={() => notify.error(IMPORT_TEXTS.folders)}
          />
          <p className="text-sm tabular-nums">{`${total} de ${MAX_BATCH_FILES} arquivos`}</p>
        </div>
        {analysed < expected ? (
          <div className="flex flex-col gap-1">
            <Progress
              value={Math.round((analysed / expected) * 100)}
              aria-label="Arquivos analisados"
              aria-valuetext={`${analysed} de ${expected}`}
            />
            <p className="text-sm">
              {progressText}
              {sending > 0 ? ` · Enviando ${plural(sending, "arquivo", "arquivos")}…` : ""}
            </p>
          </div>
        ) : null}
        {rows.length === 0 && snapshot.items.length === 0 ? (
          <p className="text-sm text-muted-foreground">Nenhum arquivo neste lote ainda.</p>
        ) : (
          <>
            <ImportFilter label="Filtrar os arquivos" options={filterOptions} value={filter} onChange={setFilter} />
            <ImportList
              rows={visible}
              locals={snapshot.items}
              shared={shared}
              localHandlers={{ onCancel: queue.cancel, onRetry: queue.retry, onRemove: queue.remove }}
              phase="review"
            />
          </>
        )}
        <p className="text-sm text-muted-foreground">{IMPORT_TEXTS.nothingChanges}</p>
        <div data-bottom-actions className="flex flex-col-reverse gap-2 sm:flex-row sm:items-center sm:justify-between max-md:sticky max-md:bottom-0 max-md:bg-background max-md:pt-2 max-md:pb-[max(0.5rem,env(safe-area-inset-bottom))]">
          <Button
            type="button"
            variant="ghost"
            className="text-destructive"
            disabled={busy}
            onClick={() => setDiscardOpen(true)}
          >
            Descartar lote
          </Button>
          <div className="flex flex-col-reverse gap-2 sm:flex-row sm:items-center">
            <Button
              type="button"
              variant="ghost"
              onClick={() => (snapshot.running || anyDecision ? setLeaveOpen(true) : router.push(LIST_PATH))}
            >
              Sair
            </Button>
            <PendingButton
              type="button"
              pending={confirm.isPending}
              pendingLabel="Importando…"
              disabled={disabledImport}
              onClick={handlePress}
            >
              {importButtonLabel(count)}
            </PendingButton>
          </div>
        </div>
        {disabledHint ? <p className="text-sm text-muted-foreground">{disabledHint}</p> : null}
      </div>

      <ImportConfirmDialog
        open={confirmOpen}
        count={count}
        confirmations={confirmations(rows, decisions)}
        pending={pending}
        running={confirm.isPending}
        onCancel={() => setConfirmOpen(false)}
        onConfirm={handleConfirm}
      />
      <SimpleConfirm
        open={discardOpen}
        title="Descartar este lote?"
        description={discardBatchText(total)}
        confirmLabel="Descartar lote"
        pendingLabel="Descartando…"
        destructive
        pending={discardBatch.isPending}
        onConfirm={handleDiscard}
        onCancel={() => setDiscardOpen(false)}
      />
      <SimpleConfirm
        open={leaveOpen}
        title={snapshot.running ? "Sair agora?" : "Sair sem importar?"}
        description={
          snapshot.running
            ? `Os arquivos que ainda não foram enviados ficam de fora. Os enviados ficam no lote até ${formatDateTime(batch.expires_at)}.`
            : `Os arquivos ficam no lote até ${formatDateTime(batch.expires_at)}. As escolhas feitas aqui são perdidas.`
        }
        confirmLabel="Sair"
        pendingLabel="Saindo…"
        onConfirm={() => {
          queue.abort();
          router.push(LIST_PATH);
        }}
        onCancel={() => setLeaveOpen(false)}
      />
      <SimpleConfirm
        open={removeTarget !== null}
        title="Tirar do lote?"
        description={removeTarget ? removeText(removeTarget) : ""}
        confirmLabel="Tirar do lote"
        pendingLabel="Tirando…"
        destructive
        onConfirm={() => {
          if (removeTarget) doRemove(removeTarget);
          setRemoveTarget(null);
        }}
        onCancel={() => setRemoveTarget(null)}
      />
      {pdfRow ? (
        <PdfFieldsDialog
          batchId={batchId}
          row={pdfRow}
          mode={pdfMode}
          foundKey={search.foundKeys.get(pdfRow.id) ?? null}
          open
          onOpenChange={(next) => {
            if (!next) setPdfRowId(null);
          }}
          onSaved={(row) => {
            onPatched(row);
            setPdfRowId(null);
            if (row.result_code === "pdf_ready") announce("Dados do PDF salvos.");
          }}
          onEnded={(error) => {
            setPdfRowId(null);
            if (isApiError(error) && error.code === "invoice_import_in_progress") setNotice("in-progress");
            else void queryClient.invalidateQueries({ queryKey: importKeys.batch(batchId) });
          }}
        />
      ) : null}
      {polite.region}
    </>
  );
}
