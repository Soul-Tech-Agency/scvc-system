"use client";

import { useQueryClient } from "@tanstack/react-query";
import { CircleAlert, FileText, Image as ImageIcon } from "lucide-react";
import { useEffect, useRef, useState, type ReactNode } from "react";

import { FileInput } from "@/components/shared/file-input";
import { LeaveUploadDialog, keptUploads } from "@/components/shared/leave-upload-dialog";
import { PendingButton } from "@/components/shared/pending-button";
import { UploadFileRow } from "@/components/shared/upload-file-row";
import { UploadQueueFooter, UploadQueueSummary, UploadsInterruptedAlert } from "@/components/shared/upload-queue-parts";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Progress } from "@/components/ui/progress";
import {
  Sheet,
  SheetContent,
  SheetDescription,
  SheetFooter,
  SheetHeader,
  SheetTitle,
} from "@/components/ui/sheet";
import { useCompanyWhileOpen } from "@/lib/active-company";
import { isReleased } from "@/lib/api/upload-release";
import { formatFileSize } from "@/lib/files";
import { notify } from "@/lib/notify";
import { mayBeStored } from "@/lib/upload-view";
import { useMediaQuery } from "@/lib/use-media-query";

import { refreshAfterAttachmentChange } from "../api/contract-attachments";
import type { Contract } from "../api/contracts";
import type { SignedCopiesSource } from "../lib/signed-copies-source";
import {
  SIGNED_COPIES_LIMIT,
  isBusy,
  useSignedCopiesQueue,
  type QueueItem,
} from "../lib/signed-copies-queue";

export const SIGNED_COPIES_SHEET_TEXTS = {
  title: "Adicionar vias assinadas",
  description: "Envie o PDF ou a foto do contrato assinado no papel. Até 10 arquivos de até 20 MB.",
  cancel: "Cancelar",
  send: "Enviar",
  sending: "Enviando…",
  resend: "Reenviar",
  removeFromList: "Remover da lista",
  limit: "Este contrato já tem 10 arquivos. Remova um para enviar outro.",
  overflow: "Só cabem 10 arquivos por contrato. Os primeiros foram adicionados.",
  waitToLeave: "Aguarde o envio terminar.",
  oneSent: "Via enviada.",
  manySent: "Vias enviadas.",
} as const;

export type SignedCopiesSheetTexts = {
  title: string;
  description: string;
  limit: string;
  overflow: string;
  oneSent: string;
  manySent: string;
  count: (used: number) => string;
  legend?: string;
  takePhoto?: string;
};

export function countText(used: number): string {
  return `Vias: ${used} de ${SIGNED_COPIES_LIMIT}`;
}

const DEFAULT_TEXTS: SignedCopiesSheetTexts = { ...SIGNED_COPIES_SHEET_TEXTS, count: countText };

function statusText(item: QueueItem): string {
  switch (item.status) {
    case "preparing":
      return "Preparando…";
    case "ready":
      return "Pronta";
    case "waiting":
      return "Aguardando";
    case "sending":
      return `Enviando… ${item.percent}%`;
    case "sent":
      return "Enviada";
    case "failed":
      return "Não enviada";
    case "refused":
      return "Recusada";
  }
}

function QueueRow({
  item,
  onResend,
  onRemove,
  children,
}: {
  item: QueueItem;
  onResend: (key: number) => void;
  onRemove: (key: number) => void;
  children?: ReactNode;
}) {
  const Icon = item.kind === "pdf" ? FileText : ImageIcon;
  const canRemove = item.status !== "sending" && item.status !== "waiting" && item.status !== "sent";
  return (
    <li className="flex flex-col gap-2 rounded-md border p-3">
      <div className="flex items-start gap-3">
        <Icon aria-hidden="true" className="mt-0.5 size-5 shrink-0 text-muted-foreground" />
        <div className="min-w-0 flex-1">
          <p className="font-medium">
            {item.label}
            {item.file ? (
              <span className="font-normal text-muted-foreground tabular-nums">{` · ${formatFileSize(item.file.size)}`}</span>
            ) : null}
          </p>
          <p className="text-sm text-muted-foreground">
            {statusText(item)}
            {item.message ? ` — ${item.message}` : ""}
          </p>
        </div>
      </div>
      {item.status === "ready" ? children : null}
      {item.status === "sending" ? <Progress value={item.percent} aria-hidden="true" /> : null}
      {item.status === "failed" || item.status === "refused" || item.status === "ready" ? (
        <div className="flex flex-wrap gap-2">
          {item.status === "failed" && item.canResend ? (
            <Button
              type="button"
              variant="outline"
              size="sm"
              aria-label={`${SIGNED_COPIES_SHEET_TEXTS.resend} ${item.label}`}
              onClick={() => onResend(item.key)}
              className="max-md:h-11"
            >
              {SIGNED_COPIES_SHEET_TEXTS.resend}
            </Button>
          ) : null}
          {canRemove ? (
            <Button
              type="button"
              variant="ghost"
              size="sm"
              aria-label={`${SIGNED_COPIES_SHEET_TEXTS.removeFromList}: ${item.label}`}
              onClick={() => onRemove(item.key)}
              className="max-md:h-11"
            >
              {SIGNED_COPIES_SHEET_TEXTS.removeFromList}
            </Button>
          ) : null}
        </div>
      ) : null}
    </li>
  );
}

export function SignedCopiesSheet({
  contract,
  source,
  existing,
  open,
  onOpenChange,
  texts = DEFAULT_TEXTS,
  readyFields,
}: {
  contract: Pick<Contract, "id">;
  source?: SignedCopiesSource;
  existing: number;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  texts?: SignedCopiesSheetTexts;
  readyFields?: (item: QueueItem) => ReactNode;
}) {
  const queryClient = useQueryClient();
  const isDesktop = useMediaQuery("(min-width: 768px)", true);
  const anySent = useRef(false);
  const [sentOnce, setSentOnce] = useState(false);
  const [leaving, setLeaving] = useState(false);
  const [canceling, setCanceling] = useState(false);
  const purpose = source?.purpose ?? "finance_contract_attachment";
  const pinned = useCompanyWhileOpen(open);
  const queue = useSignedCopiesQueue({
    contractId: contract.id,
    companyId: isReleased(purpose) ? (pinned ?? undefined) : undefined,
    asking: leaving || canceling,
    sendFile: source?.send,
    purpose,
    rules: source?.rules,
    onSent: () => {
      anySent.current = true;
      setSentOnce(true);
    },
  });
  const { items, busy, staged } = queue;
  const uploads = items.map((item) => ({ key: item.key, name: item.label, view: item.view }));

  const occupied = items.filter((item) => item.status !== "refused").length;
  const used = existing + occupied;
  const hasReady = items.some((item) => item.status === "ready");
  const failed = items.filter((item) => item.status === "failed" && item.view?.status !== "interrupted").length;
  const sent = items.filter((item) => item.status === "sent").length;
  const allSent = items.length > 0 && sent === items.length;

  const refresh = () =>
    source ? source.refresh(queryClient) : refreshAfterAttachmentChange(queryClient, contract.id);

  const cancelItem = async (item: QueueItem) => {
    await queue.cancel(item);
    if (mayBeStored(item.view)) void refresh();
  };

  const finish = () => {
    const count = sent;
    queue.clear();
    onOpenChange(false);
    if (anySent.current) {
      anySent.current = false;
      setSentOnce(false);
      void refresh();
      if (count > 0) notify.success(count === 1 ? texts.oneSent : texts.manySent);
    }
  };

  const finishRef = useRef(finish);
  useEffect(() => {
    finishRef.current = finish;
  });
  useEffect(() => {
    if (allSent && sentOnce) finishRef.current();
  }, [allSent, sentOnce]);

  const cancel = () => {
    if (busy) return;
    if (keptUploads(uploads).length > 0) setLeaving(true);
    else finish();
  };

  return (
    <Sheet
      open={open}
      onOpenChange={(next) => {
        if (next) onOpenChange(true);
        else if (items.length === 0) onOpenChange(false);
      }}
    >
      <SheetContent
        side={isDesktop ? "right" : "bottom"}
        showCloseButton={items.length === 0}
        className="max-md:max-h-dvh"
        onInteractOutside={(event) => {
          if (items.length > 0) event.preventDefault();
        }}
        onEscapeKeyDown={(event) => {
          if (items.length > 0) event.preventDefault();
        }}
      >
        <SheetHeader>
          <SheetTitle>{texts.title}</SheetTitle>
          <SheetDescription>{texts.description}</SheetDescription>
        </SheetHeader>
        <div className="flex flex-col gap-3 px-4">
          <FileInput
            multiple
            variant="documents"
            maxFiles={SIGNED_COPIES_LIMIT}
            existing={used}
            onFiles={queue.add}
            disabled={busy}
            messages={{ limit: texts.limit, overflow: texts.overflow }}
            texts={{ legend: texts.legend, takePhoto: texts.takePhoto }}
          />
          <p role="status" className="text-sm text-muted-foreground">
            {texts.count(used)}
          </p>
          {staged ? <UploadQueueSummary uploads={uploads} /> : null}
          {busy ? null : <UploadsInterruptedAlert uploads={uploads} />}
          {failed > 0 && !busy ? (
            <Alert variant="warning">
              <CircleAlert aria-hidden="true" />
              <AlertDescription>
                {failed === 1
                  ? "1 arquivo não foi enviado. Reenvie ou remova da lista."
                  : `${failed} arquivos não foram enviados. Reenvie ou remova da lista.`}
              </AlertDescription>
            </Alert>
          ) : null}
          {items.length > 0 ? (
            <ul className="flex flex-col gap-2" aria-label="Arquivos escolhidos">
              {items.map((item) =>
                item.view ? (
                  <UploadFileRow
                    key={item.key}
                    name={item.label}
                    kindLabel={item.kind === "pdf" ? "PDF" : "Foto"}
                    view={item.view}
                    onRetry={() => queue.resend(item.key)}
                    onRestart={() => queue.resend(item.key)}
                    onCancel={() => cancelItem(item)}
                    onAsking={setCanceling}
                    onRemove={() => queue.remove(item.key)}
                  />
                ) : (
                  <QueueRow key={item.key} item={item} onResend={queue.resend} onRemove={queue.remove}>
                    {readyFields?.(item)}
                  </QueueRow>
                ),
              )}
            </ul>
          ) : null}
          {staged ? (
            <UploadQueueFooter uploads={uploads} />
          ) : (
            <p role="status" className="sr-only">
              {sent > 0 ? `${sent} de ${items.length} arquivos enviados.` : ""}
            </p>
          )}
        </div>
        <SheetFooter className="sticky bottom-0 border-t bg-popover">
          {busy ? <p className="text-sm text-muted-foreground">{SIGNED_COPIES_SHEET_TEXTS.waitToLeave}</p> : null}
          <PendingButton
            type="button"
            pending={items.some(isBusy)}
            pendingLabel={SIGNED_COPIES_SHEET_TEXTS.sending}
            disabled={!hasReady}
            onClick={queue.send}
            className="max-md:h-11"
          >
            {SIGNED_COPIES_SHEET_TEXTS.send}
          </PendingButton>
          <Button type="button" variant="outline" disabled={busy} onClick={cancel} className="max-md:h-11">
            {SIGNED_COPIES_SHEET_TEXTS.cancel}
          </Button>
        </SheetFooter>
        <LeaveUploadDialog open={leaving} onOpenChange={setLeaving} uploads={uploads} onLeave={finish} />
      </SheetContent>
    </Sheet>
  );
}
