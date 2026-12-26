"use client";

import { useQueryClient } from "@tanstack/react-query";
import { CircleAlert, CircleCheck, FileText, Image as ImageIcon } from "lucide-react";
import { useEffect, useRef, useState } from "react";

import { FileInput } from "@/components/shared/file-input";
import { PendingButton } from "@/components/shared/pending-button";
import { UploadFileRow } from "@/components/shared/upload-file-row";
import { UploadQueueFooter, UploadQueueSummary, UploadsInterruptedAlert } from "@/components/shared/upload-queue-parts";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Progress } from "@/components/ui/progress";
import { formatFileSize } from "@/lib/files";
import { mayBeStored } from "@/lib/upload-view";

import { SIGNED_COPIES_LIMIT, SIGNED_COPY_MESSAGES, isBusy, useSignedCopiesQueue, type QueueItem } from "../../lib/signed-copies-queue";
import { attachKeys } from "../api/attach-targets";
import type { AttachLink } from "../lib/link";
import { ATTACH_LIMIT } from "../lib/link";
import { ATTACH_TEXTS } from "../lib/texts";

function statusText(item: QueueItem): string {
  switch (item.status) {
    case "preparing":
      return "Preparando…";
    case "ready":
      return "Pronto para anexar";
    case "waiting":
      return "Aguardando";
    case "sending":
      return `Enviando (${item.percent}%)`;
    case "sent":
      return "Anexado";
    case "failed":
      return "Não enviado";
    case "refused":
      return "Recusado";
  }
}

export function AttachContractForm({
  link,
  existing,
  onDone,
}: {
  link: AttachLink;
  existing: number;
  onDone: (names: string[]) => void;
}) {
  const [fileError, setFileError] = useState<string | null>(null);
  const [asking, setAsking] = useState(false);
  const queryClient = useQueryClient();
  const queue = useSignedCopiesQueue({ contractId: link.ids[0], companyId: link.companyId, asking, onSent: () => undefined });
  const { items, busy, staged } = queue;
  const uploads = items.map((item) => ({ key: item.key, name: item.label, view: item.view }));
  const counted = items.filter((item) => item.status !== "refused").length;
  const sent = items.filter((item) => item.status === "sent");
  const failed = items.filter((item) => item.status === "failed").length;
  const interrupted = items.filter((item) => item.view?.status === "interrupted").length;
  const polite = sent.length > 0 && !busy ? ATTACH_TEXTS.progress(sent.length, counted) : "";
  const pending = items.filter((item) => item.status !== "sent" && item.status !== "refused").length;
  const done = useRef(onDone);
  useEffect(() => {
    done.current = onDone;
  });

  useEffect(() => {
    if (items.length > 0 && !busy && sent.length > 0 && sent.length === counted) {
      done.current(sent.map((item) => item.label));
    }
  }, [items.length, busy, sent, counted]);

  useEffect(() => {
    if (items.some((item) => item.status !== "sent")) {
      const warn = (event: BeforeUnloadEvent) => event.preventDefault();
      window.addEventListener("beforeunload", warn);
      return () => window.removeEventListener("beforeunload", warn);
    }
  }, [items]);

  const cancel = async (item: QueueItem) => {
    await queue.cancel(item);
    if (mayBeStored(item.view)) void queryClient.invalidateQueries({ queryKey: attachKeys.all });
  };

  const submit = () => {
    if (busy) return;
    if (items.length === 0) {
      setFileError(ATTACH_TEXTS.chooseFile);
      return;
    }
    setFileError(null);
    for (const item of items) if (item.status === "failed" && item.canResend) queue.resend(item.key);
    queue.send();
  };

  const label = busy ? ATTACH_TEXTS.attaching : failed > 0 ? ATTACH_TEXTS.retryAll(failed) : items.length === 0 ? ATTACH_TEXTS.attachEmpty : ATTACH_TEXTS.attach(pending);

  return (
    <form
      noValidate
      className="flex flex-col gap-6"
      onSubmit={(event) => {
        event.preventDefault();
        submit();
      }}
    >
      <section aria-labelledby="attach-files" className="flex flex-col gap-2">
        <h2 id="attach-files" className="text-base font-medium">{ATTACH_TEXTS.files}</h2>
        <FileInput
          multiple
          variant="documents"
          maxFiles={SIGNED_COPIES_LIMIT}
          existing={existing + counted}
          onFiles={(files) => {
            setFileError(null);
            queue.add(files);
          }}
          disabled={busy}
          messages={{
            limit: "Este contrato já tem 10 arquivos.",
            overflow: `Só cabem ${ATTACH_LIMIT - existing} arquivos neste contrato. Os primeiros foram adicionados.`,
          }}
        />
        <p className="text-sm text-muted-foreground">PDF até 20 MB ou foto (JPG, PNG ou WEBP)</p>
        {fileError ? <p role="alert" className="text-sm text-destructive">{fileError}</p> : null}
        {staged ? <UploadQueueSummary uploads={uploads} /> : null}
        {items.length > 0 ? (
          <ul className="flex flex-col gap-2" aria-label="Arquivos escolhidos">
            {items.map((item) => {
              if (item.view) {
                return (
                  <UploadFileRow
                    key={item.key}
                    name={item.label}
                    kindLabel={item.kind === "pdf" ? "PDF" : "Foto"}
                    view={item.view}
                    onRetry={() => queue.resend(item.key)}
                    onRestart={() => queue.resend(item.key)}
                    onCancel={() => cancel(item)}
                    onAsking={setAsking}
                    onRemove={() => queue.remove(item.key)}
                  />
                );
              }
              const Icon = item.kind === "pdf" ? FileText : ImageIcon;
              return (
                <li key={item.key} className="flex flex-col gap-2 rounded-md border p-3" aria-label={`${item.label}: ${statusText(item)}`}>
                  <div className="flex items-start gap-2">
                    <Icon aria-hidden="true" className="mt-0.5 size-5 shrink-0 text-muted-foreground" />
                    <p className="min-w-0 flex-1 font-medium">
                      {item.label}
                      {item.file ? <span className="font-normal text-muted-foreground">{` · ${formatFileSize(item.file.size)}`}</span> : null}
                    </p>
                  </div>
                  <p className="flex items-center gap-1.5 text-sm">
                    {item.status === "sent" ? <CircleCheck aria-hidden="true" className="size-4 text-success" /> : null}
                    {item.status === "failed" || item.status === "refused" ? <CircleAlert aria-hidden="true" className="size-4 text-destructive" /> : null}
                    {statusText(item)}
                  </p>
                  {item.status === "sending" ? <Progress value={item.percent} aria-hidden="true" /> : null}
                  {item.message && (item.status === "failed" || item.status === "refused") ? (
                    <p className="text-sm text-destructive">{item.status === "failed" && item.message !== SIGNED_COPY_MESSAGES.network ? `${ATTACH_TEXTS.nothingStored} ${item.message}` : item.message}</p>
                  ) : null}
                  <div className="flex flex-wrap gap-2">
                    {item.status === "failed" && item.canResend ? (
                      <Button type="button" variant="outline" size="sm" aria-label={`${ATTACH_TEXTS.retry}: ${item.label}`} onClick={() => queue.resend(item.key)} className="max-md:h-11">
                        {ATTACH_TEXTS.retry}
                      </Button>
                    ) : null}
                    {item.status !== "sending" && item.status !== "waiting" && item.status !== "sent" ? (
                      <Button type="button" variant="ghost" size="sm" aria-label={`${ATTACH_TEXTS.remove} ${item.label}`} onClick={() => queue.remove(item.key)} className="max-md:h-11">
                        {ATTACH_TEXTS.remove}
                      </Button>
                    ) : null}
                  </div>
                </li>
              );
            })}
          </ul>
        ) : null}
      </section>
      {staged ? <UploadQueueFooter uploads={uploads} /> : <p role="status" className="sr-only">{polite}</p>}
      {busy ? null : <UploadsInterruptedAlert uploads={uploads} />}
      {failed > interrupted && !busy ? (
        <Alert variant="warning" role="alert">
          <CircleAlert aria-hidden="true" />
          <AlertDescription>{ATTACH_TEXTS.notSent(failed - interrupted)}</AlertDescription>
        </Alert>
      ) : null}
      <div data-bottom-actions className="sticky bottom-0 -mx-4 border-t bg-background p-4 pb-[max(1rem,env(safe-area-inset-bottom))] md:static md:mx-0 md:border-0 md:p-0 [@media(max-height:480px)]:static">
        <PendingButton type="submit" pending={items.some(isBusy)} pendingLabel={ATTACH_TEXTS.attaching} className="h-11 w-full md:w-auto">
          {label}
        </PendingButton>
      </div>
    </form>
  );
}
