"use client";

import { TriangleAlert } from "lucide-react";
import { useRouter } from "next/navigation";
import { useEffect, useRef, useState } from "react";

import { ForbiddenState } from "@/components/shared/forbidden-state";
import { PageBreadcrumb } from "@/components/shared/page-breadcrumb";
import { PageHeader } from "@/components/shared/page-header";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { useCanAny } from "@/lib/account/active-company-context";
import { errorMessage, isApiError, isHandledByTheShell } from "@/lib/api/api-error";
import { formatDateTime } from "@/lib/formatters";
import { notify } from "@/lib/notify";

import { ImportDropZone } from "./import-drop-zone";
import { useCreateBatch, useDiscardBatch, useOpenBatches } from "./import-queries";
import { IMPORT_TEXTS, discardBatchText } from "./import-texts";
import { SimpleConfirm } from "./simple-confirm";
import { MAX_BATCH_FILES, queueFor, splitByCapacity } from "./upload-queue";

const TRAIL = [{ label: "Notas", href: "/fiscal/notas" }] as const;

export function ImportStartPage() {
  const router = useRouter();
  const canCreate = useCanAny(["invoice:create", "invoice_import:create"]);
  const open = useOpenBatches(canCreate);
  const create = useCreateBatch();
  const discard = useDiscardBatch();
  const [limit, setLimit] = useState<string | null>(null);
  const [inProgress, setInProgress] = useState(false);
  const [discardTarget, setDiscardTarget] = useState<{ id: string; total: number } | null>(null);
  const heading = useRef<HTMLDivElement>(null);
  const focusAfterDiscard = useRef<{ gone: string; next: string | null } | null>(null);

  const batches = open.data ?? [];
  const loaded = open.data;

  useEffect(() => {
    const pending = focusAfterDiscard.current;
    if (!pending || (loaded ?? []).some((batch) => batch.id === pending.gone)) return;
    focusAfterDiscard.current = null;
    const target = pending.next
      ? heading.current?.querySelector<HTMLElement>(`[data-open-batch="${pending.next}"]`)
      : heading.current?.querySelector<HTMLElement>('input[type="file"]');
    target?.focus();
  }, [loaded]);

  if (!canCreate) return <ForbiddenState />;

  const handleFiles = (files: File[]) => {
    setLimit(null);
    create.mutate(undefined, {
      onSuccess: (batch) => {
        const queue = queueFor(batch.id);
        const { kept, left } = splitByCapacity(files, MAX_BATCH_FILES);
        if (left.length > 0) queue.noteLeftOut(left.map((file) => file.name));
        queue.add(kept);
        router.replace(`/fiscal/importar/${batch.id}`);
      },
      onError: (error) => {
        if (isApiError(error) && error.status === 422 && error.code === "invoice_import_limit") setLimit(error.message);
        else if (!isHandledByTheShell(error)) notify.error(errorMessage(error));
      },
    });
  };

  const handleDiscard = (id: string) => {
    discard.mutate(id, {
      onSuccess: () => {
        const index = batches.findIndex((batch) => batch.id === id);
        const neighbour = batches[index + 1] ?? batches[index - 1];
        focusAfterDiscard.current = { gone: id, next: neighbour ? neighbour.id : null };
        setDiscardTarget(null);
        notify.success("Lote descartado.");
      },
      onError: (error) => {
        setDiscardTarget(null);
        if (isApiError(error) && error.code === "invoice_import_in_progress") {
          setInProgress(true);
          void open.refetch();
        } else if (!isHandledByTheShell(error)) notify.error(errorMessage(error));
      },
    });
  };

  return (
    <div ref={heading} className="mx-auto flex w-full max-w-5xl flex-col">
      <PageHeader
        title={IMPORT_TEXTS.title}
        description={IMPORT_TEXTS.description}
        breadcrumb={<PageBreadcrumb trail={TRAIL} current={IMPORT_TEXTS.title} />}
      />
      <div className="flex flex-col gap-6">
        {limit ? (
          <Alert variant="warning">
            <TriangleAlert aria-hidden="true" />
            <AlertDescription>
              <p>{limit}</p>
              <p>{batches.length > 0 ? IMPORT_TEXTS.ownLimitHelp : IMPORT_TEXTS.companyLimitHelp}</p>
            </AlertDescription>
          </Alert>
        ) : null}
        {inProgress ? (
          <Alert variant="info" role="alert">
            <AlertDescription>{IMPORT_TEXTS.inProgress}</AlertDescription>
          </Alert>
        ) : null}
        <ImportDropZone
          disabled={create.isPending}
          onFiles={handleFiles}
          onFolder={() => notify.error(IMPORT_TEXTS.folders)}
        />
        {batches.length > 0 ? (
          <section aria-labelledby="open-batches" className="flex flex-col gap-2">
            <h2 id="open-batches" className="text-lg font-semibold">
              {IMPORT_TEXTS.openBatches}
            </h2>
            <ul className="flex flex-col divide-y rounded-lg border">
              {batches.map((batch) => (
                <li key={batch.id} className="flex flex-wrap items-center justify-between gap-2 p-3">
                  <span className="text-sm">
                    {`${batch.counts.total} ${batch.counts.total === 1 ? "arquivo" : "arquivos"} · criado em ${formatDateTime(batch.created_at)} · aberto até ${formatDateTime(batch.expires_at)}`}
                  </span>
                  <span className="flex gap-2">
                    <Button variant="outline" size="sm" className="max-md:h-11" aria-label={`Abrir o lote criado em ${formatDateTime(batch.created_at)}`}
                      data-open-batch={batch.id}
                      onClick={() => router.push(`/fiscal/importar/${batch.id}`)}
                    >
                      Abrir
                    </Button>
                    <Button
                      variant="ghost"
                      size="sm"
                      className="text-destructive max-md:h-11"
                      disabled={discard.isPending || batch.status === "confirming"}
                      aria-label={`Descartar o lote criado em ${formatDateTime(batch.created_at)}`}
                      onClick={() => setDiscardTarget({ id: batch.id, total: batch.counts.total })}
                    >
                      Descartar
                    </Button>
                  </span>
                </li>
              ))}
            </ul>
          </section>
        ) : null}
      </div>
      <SimpleConfirm
        open={discardTarget !== null}
        title="Descartar este lote?"
        description={discardTarget ? discardBatchText(discardTarget.total) : ""}
        confirmLabel="Descartar lote"
        pendingLabel="Descartando…"
        destructive
        pending={discard.isPending}
        onConfirm={() => discardTarget && handleDiscard(discardTarget.id)}
        onCancel={() => setDiscardTarget(null)}
      />
    </div>
  );
}
