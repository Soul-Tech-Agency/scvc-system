"use client";

import { useQueryClient } from "@tanstack/react-query";
import { CircleAlert, Download, ExternalLink, FileText, FileX2, Plus } from "lucide-react";
import Link from "next/link";
import { useRef, useState, type RefObject } from "react";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { EmptyState } from "@/components/shared/empty-state";
import { FileInput } from "@/components/shared/file-input";
import { MediaViewer, type MediaViewerItem } from "@/components/shared/media-viewer";
import { PendingButton } from "@/components/shared/pending-button";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Progress } from "@/components/ui/progress";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { Sheet, SheetContent, SheetDescription, SheetFooter, SheetHeader, SheetTitle } from "@/components/ui/sheet";
import { useCan, useIsOwner } from "@/lib/account/active-company-context";
import { errorMessage, isApiError } from "@/lib/api/api-error";
import { isReleased } from "@/lib/api/upload-release";
import { formatFileSize, saveBlob } from "@/lib/files";
import { formatCalendarDate, formatDate, formatDateTime } from "@/lib/formatters";
import { notify } from "@/lib/notify";
import { useMediaQuery } from "@/lib/use-media-query";

import { PDF_TYPE, SIGNED_COPIES_TEXTS, revokeWhenClosed } from "../../components/signed-copies-section";
import { SignedCopiesSheet, type SignedCopiesSheetTexts } from "../../components/signed-copies-sheet";
import type { QueueRules } from "../../lib/signed-copies-queue";
import type { SignedCopiesSource } from "../../lib/signed-copies-source";
import {
  LoadNotSetError,
  PARTNER_NOTES_LIMIT,
  fetchPartnerAttachmentFile,
  refreshAfterNoteChange,
  sendPartnerAttachment,
  useChangeAttachmentLoad,
  useRemovePartnerAttachment,
} from "../api/attachments";
import type { PartnerContract, PartnerContractAttachment, PartnerContractLoad } from "../api/types";
import { sacks } from "../lib/names";

export const NOTES_TEXTS = {
  heading: "Notas do sócio",
  intro: "A nota do sócio fica guardada aqui, no contrato. Ela não entra nas notas da empresa.",
  help: "Envie o DANFE em PDF ou foto: até 10 arquivos de até 20 MB.",
  add: "Adicionar notas",
  sheetTitle: "Adicionar notas do sócio",
  readOnly: "Você pode ver as notas, mas não anexar nem remover.",
  full: "Este contrato já tem 10 arquivos.",
  legend: "Adicionar notas do sócio",
  takePhoto: "Fotografar a nota",
  overflow: "Só cabem 10 arquivos por contrato. Os primeiros foram adicionados.",
  oneSent: "Nota enviada.",
  manySent: "Notas enviadas.",
  type: "Envie a nota em PDF ou foto (JPG, PNG ou WEBP).",
  removeTitle: "Remover esta nota?",
  removed: "Nota removida.",
  noLoad: "Sem carga",
  loadLabel: "Carga",
  changeLoad: "Mudar a carga",
  loadChanged: "Carga alterada.",
  noMember: "(não é mais membro)",
} as const;

function personName(person: { name: string | null } | null): string {
  return person?.name ?? `Usuário ${NOTES_TEXTS.noMember}`;
}

export function loadOptionLabel(load: PartnerContractLoad): string {
  const origin = load.ticket_scale_code ? `Ticket ${load.ticket_scale_code}` : "Saída manual";
  return `${origin} · ${formatCalendarDate(load.withdrawn_on)} · ${sacks(load.quantity)}`;
}

export function loadLineText(attachment: PartnerContractAttachment): string | null {
  if (attachment.withdrawal_id === null) return null;
  const code = attachment.withdrawal_ticket_scale_code;
  if (attachment.withdrawal_linked === false) {
    return code ? `Carga: ticket ${code} (desligada do contrato)` : "Carga: retirada desligada do contrato";
  }
  return code ? `Carga: ticket ${code}` : "Carga: saída manual";
}

function LoadSelect({
  loads,
  value,
  onChange,
  label,
}: {
  loads: PartnerContractLoad[];
  value: string | null;
  onChange: (next: string | null) => void;
  label: string;
}) {
  return (
    <Select value={value ?? "none"} onValueChange={(next) => onChange(next === "none" ? null : next)}>
      <SelectTrigger aria-label={label} className="w-full max-md:h-11">
        <SelectValue />
      </SelectTrigger>
      <SelectContent>
        <SelectItem value="none">{NOTES_TEXTS.noLoad}</SelectItem>
        {loads.map((load) => (
          <SelectItem key={load.withdrawal_id} value={load.withdrawal_id}>
            {loadOptionLabel(load)}
          </SelectItem>
        ))}
      </SelectContent>
    </Select>
  );
}

type Pending = {
  key: number;
  file: File;
  withdrawalId: string | null;
  status: "ready" | "sending" | "sent" | "failed";
  percent: number;
  message: string | null;
};

const PDF_OR_PHOTO = /^(application\/pdf|image\/(jpeg|png|webp))$/;

type NotesSheetProps = {
  contract: PartnerContract;
  existing: number;
  open: boolean;
  onOpenChange: (open: boolean) => void;
};

function NotesSheet({ contract, existing, open, onOpenChange }: NotesSheetProps) {
  const queryClient = useQueryClient();
  const isDesktop = useMediaQuery("(min-width: 768px)", true);
  const [items, setItems] = useState<Pending[]>([]);
  const [busy, setBusy] = useState(false);
  const keyRef = useRef(0);
  const loads = contract.loads ?? [];

  const patch = (key: number, change: Partial<Pending>) =>
    setItems((current) => current.map((item) => (item.key === key ? { ...item, ...change } : item)));

  const add = (files: File[]) => {
    const next: Pending[] = files.map((file) => {
      keyRef.current += 1;
      const accepted = PDF_OR_PHOTO.test(file.type);
      return {
        key: keyRef.current,
        file,
        withdrawalId: null,
        status: accepted ? "ready" : "failed",
        percent: 0,
        message: accepted ? null : NOTES_TEXTS.type,
      };
    });
    setItems((current) => [...current, ...next]);
  };

  const finish = (sent: number) => {
    setItems([]);
    onOpenChange(false);
    if (sent > 0) {
      void refreshAfterNoteChange(queryClient, contract.id);
      notify.success(sent === 1 ? NOTES_TEXTS.oneSent : NOTES_TEXTS.manySent);
    }
  };

  const send = async () => {
    setBusy(true);
    let sent = items.filter((item) => item.status === "sent").length;
    for (const item of items.filter((each) => each.status === "ready")) {
      patch(item.key, { status: "sending", percent: 0, message: null });
      try {
        await sendPartnerAttachment(contract.id, item.file, {
          withdrawalId: item.withdrawalId,
          onProgress: ({ loaded, total }) => patch(item.key, { percent: total > 0 ? Math.round((loaded / total) * 100) : 0 }),
        });
        sent += 1;
        patch(item.key, { status: "sent", percent: 100 });
      } catch (error) {
        patch(item.key, { status: "failed", message: errorMessage(error) });
        if (error instanceof LoadNotSetError) await refreshAfterNoteChange(queryClient, contract.id);
      }
    }
    setBusy(false);
    setItems((current) => {
      if (current.every((item) => item.status === "sent")) {
        queueMicrotask(() => finish(sent));
      }
      return current;
    });
  };

  const used = existing + items.filter((item) => item.status !== "failed" || item.message !== NOTES_TEXTS.type).length;
  const hasReady = items.some((item) => item.status === "ready");
  const failed = items.filter((item) => item.status === "failed").length;
  const sentCount = items.filter((item) => item.status === "sent").length;

  return (
    <Sheet
      open={open}
      onOpenChange={(next) => {
        if (next) onOpenChange(true);
        else if (!busy) finish(sentCount);
      }}
    >
      <SheetContent side={isDesktop ? "right" : "bottom"} className="max-md:max-h-dvh">
        <SheetHeader>
          <SheetTitle>{NOTES_TEXTS.sheetTitle}</SheetTitle>
          <SheetDescription>{NOTES_TEXTS.help}</SheetDescription>
        </SheetHeader>
        <div className="flex flex-col gap-3 overflow-y-auto px-4">
          <FileInput
            multiple
            variant="documents"
            maxFiles={PARTNER_NOTES_LIMIT}
            existing={used}
            onFiles={add}
            disabled={busy}
            texts={{ legend: NOTES_TEXTS.legend, takePhoto: NOTES_TEXTS.takePhoto }}
            messages={{ limit: NOTES_TEXTS.full, overflow: NOTES_TEXTS.overflow }}
          />
          <p role="status" className="text-sm text-muted-foreground">{`Notas: ${used} de ${PARTNER_NOTES_LIMIT}`}</p>
          {failed > 0 && !busy ? (
            <Alert variant="warning">
              <CircleAlert aria-hidden="true" />
              <AlertDescription>Algum arquivo não foi enviado. Confira a lista abaixo.</AlertDescription>
            </Alert>
          ) : null}
          {items.length > 0 ? (
            <ul className="flex flex-col gap-2" aria-label="Arquivos escolhidos">
              {items.map((item) => (
                <li key={item.key} className="flex flex-col gap-2 rounded-md border p-3">
                  <p className="font-medium">
                    {item.file.name}
                    <span className="font-normal text-muted-foreground tabular-nums">{` · ${formatFileSize(item.file.size)}`}</span>
                  </p>
                  {item.status === "ready" && loads.length > 0 ? (
                    <LoadSelect
                      loads={loads}
                      value={item.withdrawalId}
                      onChange={(withdrawalId) => patch(item.key, { withdrawalId })}
                      label={`${NOTES_TEXTS.loadLabel} de ${item.file.name}`}
                    />
                  ) : null}
                  {item.status === "sending" ? <Progress value={item.percent} aria-hidden="true" /> : null}
                  <p className="text-sm text-muted-foreground">
                    {item.status === "ready" ? "Pronta" : item.status === "sending" ? `Enviando… ${item.percent}%` : item.status === "sent" ? "Enviada" : "Não enviada"}
                    {item.message ? ` — ${item.message}` : ""}
                  </p>
                  {item.status === "ready" || item.status === "failed" ? (
                    <Button
                      type="button"
                      variant="ghost"
                      size="sm"
                      className="self-start max-md:h-11"
                      aria-label={`Remover da lista: ${item.file.name}`}
                      onClick={() => setItems((current) => current.filter((each) => each.key !== item.key))}
                    >
                      Remover da lista
                    </Button>
                  ) : null}
                </li>
              ))}
            </ul>
          ) : null}
        </div>
        <SheetFooter className="sticky bottom-0 border-t bg-popover">
          <PendingButton type="button" pending={busy} pendingLabel="Enviando…" disabled={!hasReady} onClick={() => void send()} className="max-md:h-11">
            Enviar
          </PendingButton>
          <Button type="button" variant="outline" disabled={busy} onClick={() => finish(sentCount)} className="max-md:h-11">
            Cancelar
          </Button>
        </SheetFooter>
      </SheetContent>
    </Sheet>
  );
}

const NOTE_RULES: QueueRules = {
  labelOf: (file) => file.name,
  reducePhotos: false,
  typeMessage: NOTES_TEXTS.type,
  failureOf: (error) => ({ message: errorMessage(error), canResend: !isApiError(error) || error.status >= 500, busy: false }),
};

const NOTES_SHEET_TEXTS: SignedCopiesSheetTexts = {
  title: NOTES_TEXTS.sheetTitle,
  description: NOTES_TEXTS.help,
  limit: NOTES_TEXTS.full,
  overflow: NOTES_TEXTS.overflow,
  oneSent: NOTES_TEXTS.oneSent,
  manySent: NOTES_TEXTS.manySent,
  count: (used) => `Notas: ${used} de ${PARTNER_NOTES_LIMIT}`,
  legend: NOTES_TEXTS.legend,
  takePhoto: NOTES_TEXTS.takePhoto,
};

function NotesInPartsSheet({ contract, existing, open, onOpenChange }: NotesSheetProps) {
  const [chosenLoads, setChosenLoads] = useState<Record<number, string | null>>({});
  const loads = contract.loads ?? [];
  const source: SignedCopiesSource = {
    id: contract.id,
    number: contract.number,
    attachments: [],
    updatePermission: "partner_contract:update",
    purpose: "finance_partner_contract_attachment",
    rules: NOTE_RULES,
    fetchFile: (attachmentId, options) => fetchPartnerAttachmentFile(contract.id, attachmentId, options),
    send: async (file, { onUpload, signal, companyId }, key) => {
      try {
        await sendPartnerAttachment(contract.id, file, { withdrawalId: chosenLoads[key] ?? null, onUpload, signal, companyId });
      } catch (error) {
        if (!(error instanceof LoadNotSetError)) throw error;
        notify.error(error.message);
      }
    },
    remove: () => Promise.resolve(),
    refresh: (queryClient) => refreshAfterNoteChange(queryClient, contract.id),
  };
  return (
    <SignedCopiesSheet
      contract={contract}
      source={source}
      existing={existing}
      open={open}
      onOpenChange={onOpenChange}
      texts={NOTES_SHEET_TEXTS}
      readyFields={(item) =>
        loads.length > 0 ? (
          <LoadSelect
            loads={loads}
            value={chosenLoads[item.key] ?? null}
            onChange={(withdrawalId) => setChosenLoads((old) => ({ ...old, [item.key]: withdrawalId }))}
            label={`${NOTES_TEXTS.loadLabel} de ${item.label}`}
          />
        ) : null
      }
    />
  );
}

function ChangeLoadDialog({
  contract,
  attachment,
  onClose,
}: {
  contract: PartnerContract;
  attachment: PartnerContractAttachment | null;
  onClose: () => void;
}) {
  const change = useChangeAttachmentLoad(contract.id);
  const [choice, setChoice] = useState<string | null | undefined>(undefined);
  const current = choice === undefined ? (attachment?.withdrawal_id ?? null) : choice;
  const [error, setError] = useState<string | null>(null);

  const close = () => {
    setChoice(undefined);
    setError(null);
    onClose();
  };
  const save = async () => {
    if (!attachment) return;
    try {
      await change.mutateAsync({ attachmentId: attachment.id, withdrawalId: current });
      notify.success(NOTES_TEXTS.loadChanged);
      close();
    } catch (failure) {
      setError(errorMessage(failure));
    }
  };

  return (
    <Dialog open={attachment !== null} onOpenChange={(next) => (next ? undefined : close())}>
      <DialogContent>
        <DialogHeader>
          <DialogTitle>{NOTES_TEXTS.changeLoad}</DialogTitle>
          <DialogDescription>{attachment?.file_name}</DialogDescription>
        </DialogHeader>
        <LoadSelect loads={contract.loads ?? []} value={current} onChange={setChoice} label={NOTES_TEXTS.loadLabel} />
        {error ? (
          <Alert variant="destructive" role="alert">
            <CircleAlert aria-hidden="true" />
            <AlertDescription>{error}</AlertDescription>
          </Alert>
        ) : null}
        <DialogFooter>
          <Button type="button" variant="outline" onClick={close}>
            Cancelar
          </Button>
          <PendingButton type="button" pending={change.isPending} pendingLabel="Salvando…" onClick={() => void save()}>
            Salvar
          </PendingButton>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

export function PartnerContractNotes({
  contract,
  headingRef,
}: {
  contract: PartnerContract;
  headingRef: RefObject<HTMLHeadingElement | null>;
}) {
  const isOwner = useIsOwner();
  const canUpdate = useCan("partner_contract:update") || isOwner;
  const canReadWithdrawals = useCan("withdrawal:read") || isOwner;
  const queryClient = useQueryClient();
  const attachments = contract.attachments ?? [];
  const active = attachments.filter((each) => each.removed_at === null);
  const [adding, setAdding] = useState(false);
  const [removing, setRemoving] = useState<PartnerContractAttachment | null>(null);
  const [changing, setChanging] = useState<PartnerContractAttachment | null>(null);
  const [announcement, setAnnouncement] = useState("");
  const remove = useRemovePartnerAttachment(contract.id);
  const full = active.length >= PARTNER_NOTES_LIMIT;
  const seller = contract.seller_name ?? "o sócio";

  const photos = active.filter((each) => each.kind === "photo");
  const [viewing, setViewing] = useState<number | null>(null);
  const opener = useRef<HTMLElement | null>(null);
  const viewerItems: MediaViewerItem[] = photos.map((photo, position) => ({
    id: photo.id,
    alt: `Nota ${position + 1} do contrato ${contract.number}`,
    caption: `${photo.file_name} · enviado em ${formatDateTime(photo.uploaded_at)}`,
    load: async (signal) => (await fetchPartnerAttachmentFile(contract.id, photo.id, { signal })).blob,
    loadPreview: async (signal) => (await fetchPartnerAttachmentFile(contract.id, photo.id, { preview: true, signal })).blob,
  }));

  const open = async (attachment: PartnerContractAttachment, trigger: HTMLElement | null) => {
    if (attachment.kind === "photo") {
      opener.current = trigger;
      setViewing(photos.findIndex((each) => each.id === attachment.id));
      return;
    }
    const tab = window.open("about:blank", "_blank");
    if (!tab) {
      notify.error(SIGNED_COPIES_TEXTS.blocked);
      return;
    }
    tab.opener = null;
    try {
      const { blob } = await fetchPartnerAttachmentFile(contract.id, attachment.id);
      const url = URL.createObjectURL(new Blob([blob], { type: PDF_TYPE }));
      tab.location.href = url;
      revokeWhenClosed(tab, url);
    } catch (error) {
      tab.close();
      notify.error(errorMessage(error));
    }
  };
  const download = async (attachment: PartnerContractAttachment) => {
    try {
      const { blob, fileName } = await fetchPartnerAttachmentFile(contract.id, attachment.id);
      saveBlob(blob, fileName ?? attachment.file_name);
      setAnnouncement("Arquivo baixado.");
    } catch (error) {
      notify.error(errorMessage(error));
    }
  };
  const confirmRemoval = async () => {
    if (!removing) return;
    try {
      await remove.mutateAsync(removing.id);
    } catch (error) {
      if (isApiError(error) && error.status === 404) {
        await refreshAfterNoteChange(queryClient, contract.id);
        return;
      }
      throw error;
    }
    notify.success(NOTES_TEXTS.removed);
  };

  return (
    <section aria-labelledby="notas-do-socio" className="flex flex-col gap-3 print:hidden">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <h2
          id="notas-do-socio"
          ref={headingRef}
          tabIndex={-1}
          className="rounded-sm text-lg font-semibold focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
        >
          {`${NOTES_TEXTS.heading} (${active.length})`}
        </h2>
        {canUpdate ? (
          <Button type="button" variant="outline" disabled={full} onClick={() => setAdding(true)} className="max-md:h-11">
            <Plus aria-hidden="true" />
            {NOTES_TEXTS.add}
          </Button>
        ) : null}
      </div>
      <p className="text-sm text-muted-foreground">{NOTES_TEXTS.intro}</p>
      <p className="text-sm text-muted-foreground">{NOTES_TEXTS.help}</p>
      {full && canUpdate ? <p className="text-sm text-muted-foreground">{NOTES_TEXTS.full}</p> : null}
      {!canUpdate ? <p className="text-sm text-muted-foreground">{NOTES_TEXTS.readOnly}</p> : null}
      {attachments.length === 0 ? (
        <EmptyState
          icon={FileText}
          title="Nenhuma nota do sócio."
          description={`Quando ${seller} emitir a nota da venda, guarde aqui o DANFE em PDF ou foto.`}
          headingLevel={3}
          action={
            canUpdate ? (
              <Button type="button" variant="outline" onClick={() => setAdding(true)}>
                {NOTES_TEXTS.add}
              </Button>
            ) : undefined
          }
        />
      ) : (
        <ul className="divide-y rounded-lg border">
          {attachments.map((attachment) => {
            if (attachment.removed_at !== null) {
              return (
                <li key={attachment.id} className="flex items-center gap-2 px-4 py-3 text-sm text-muted-foreground">
                  <FileX2 aria-hidden="true" className="size-4 shrink-0" />
                  {`Nota removida por ${personName(attachment.removed_by)} em ${formatDate(attachment.removed_at)}.`}
                </li>
              );
            }
            const line = loadLineText(attachment);
            return (
              <li key={attachment.id} className="flex flex-wrap items-center gap-3 px-4 py-3" aria-label={attachment.file_name}>
                <FileText aria-hidden="true" className="size-6 shrink-0 text-muted-foreground" />
                <div className="min-w-0 flex-1">
                  <p className="truncate font-medium" title={attachment.file_name}>
                    {attachment.file_name}
                  </p>
                  <p className="text-sm text-muted-foreground">
                    {`${attachment.kind === "photo" ? "Foto" : "PDF"} · ${formatFileSize(attachment.size_bytes)}`}
                    {line ? " · " : ""}
                    {line && canReadWithdrawals && attachment.withdrawal_id ? (
                      <Link href={`/comercial/retiradas/${attachment.withdrawal_id}`} className="underline">
                        {line}
                      </Link>
                    ) : (
                      line
                    )}
                    {` · enviado por ${personName(attachment.uploaded_by)} em ${formatDateTime(attachment.uploaded_at)}`}
                  </p>
                </div>
                <div className="flex max-w-full flex-wrap items-center gap-1">
                  <Button
                    type="button"
                    variant="outline"
                    size="sm"
                    aria-label={`Abrir ${attachment.file_name}`}
                    onClick={(event) => void open(attachment, event.currentTarget)}
                    className="max-md:h-11"
                  >
                    <ExternalLink aria-hidden="true" />
                    Abrir
                  </Button>
                  <Button
                    type="button"
                    variant="ghost"
                    size="sm"
                    aria-label={`Baixar ${attachment.file_name}`}
                    onClick={() => void download(attachment)}
                    className="max-md:h-11"
                  >
                    <Download aria-hidden="true" />
                    Baixar
                  </Button>
                  {canUpdate ? (
                    <>
                      <Button
                        type="button"
                        variant="ghost"
                        size="sm"
                        aria-label={`${NOTES_TEXTS.changeLoad}: ${attachment.file_name}`}
                        onClick={() => setChanging(attachment)}
                        className="max-md:h-11"
                      >
                        {NOTES_TEXTS.changeLoad}
                      </Button>
                      <Button
                        type="button"
                        variant="ghost"
                        size="sm"
                        aria-label={`Remover ${attachment.file_name}`}
                        onClick={() => setRemoving(attachment)}
                        className="text-destructive max-md:h-11"
                      >
                        Remover
                      </Button>
                    </>
                  ) : null}
                </div>
              </li>
            );
          })}
        </ul>
      )}
      <p role="status" className="sr-only">
        {announcement}
      </p>
      {isReleased("finance_partner_contract_attachment") ? (
        <NotesInPartsSheet contract={contract} existing={active.length} open={adding} onOpenChange={setAdding} />
      ) : (
        <NotesSheet contract={contract} existing={active.length} open={adding} onOpenChange={setAdding} />
      )}
      <ChangeLoadDialog contract={contract} attachment={changing} onClose={() => setChanging(null)} />
      <ConfirmDialog
        open={removing !== null}
        onOpenChange={(next) => {
          if (!next) setRemoving(null);
        }}
        title={NOTES_TEXTS.removeTitle}
        description={removing ? `O arquivo ${removing.file_name} é apagado de vez e não há como recuperá-lo. O contrato continua.` : ""}
        confirmLabel="Remover"
        pendingLabel="Removendo…"
        onConfirm={confirmRemoval}
        onCloseAutoFocus={(event) => {
          event.preventDefault();
          headingRef.current?.focus();
        }}
      />
      <MediaViewer
        items={viewerItems}
        index={viewing}
        onIndexChange={setViewing}
        onClose={() => setViewing(null)}
        onCloseAutoFocus={(event) => {
          const target = opener.current;
          if (!target?.isConnected) return;
          event.preventDefault();
          target.focus();
        }}
      />
    </section>
  );
}
