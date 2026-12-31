"use client";

import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Download, ExternalLink, FileSignature, FileText, FileX2, ImageOff, Plus } from "lucide-react";
import { useEffect, useMemo, useRef, useState, type RefObject } from "react";

import { EmptyState } from "@/components/shared/empty-state";
import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { MediaViewer, useBlobUrl, type MediaViewerItem } from "@/components/shared/media-viewer";
import { RowActions, type RowAction } from "./row-actions";
import { Button } from "@/components/ui/button";
import { Spinner } from "@/components/ui/spinner";
import { getActiveCompanyId } from "@/lib/active-company";
import { useCan, useIsOwner } from "@/lib/account/active-company-context";
import { errorMessage } from "@/lib/api/api-error";
import { formatDate, formatDateTime } from "@/lib/formatters";
import { formatFileSize, saveBlob } from "@/lib/files";
import { notify } from "@/lib/notify";

import type { AttachmentPerson, ContractAttachment } from "../api/contract-attachments-contract";
import { contractSignedCopies, type SignedCopiesSource } from "../lib/signed-copies-source";
import type { Contract } from "../api/contracts";
import { isForbidden, isNotFound } from "../lib/page-errors";
import { SIGNED_COPIES_LIMIT } from "../lib/signed-copies-queue";
import { SIGNED_COPIES_ANCHOR } from "./signed-badge";
import { SectionHeading } from "./contract-sections";
import { SIGNED_COPIES_SHEET_TEXTS, SignedCopiesSheet, countText } from "./signed-copies-sheet";

export const SIGNED_COPIES_TEXTS = {
  heading: "Vias assinadas",
  intro: "Contratos assinados no papel: envie o PDF ou a foto. Até 10 arquivos de até 20 MB.",
  add: "Adicionar vias",
  emptyTitle: "Nenhuma via assinada.",
  emptyText: "Envie o PDF ou a foto do contrato assinado no papel.",
  readOnly: "Você pode ver as vias, mas não anexar nem remover.",
  noneKept: "Nenhuma via guardada.",
  full: "Este contrato já tem 10 arquivos. Remova um para enviar outro.",
  ownerRemoves: "Contrato encerrado: só o dono remove uma via assinada.",
  fullForOwner: "Este contrato já tem 10 arquivos. Como está encerrado, só o dono remove um.",
  open: "Abrir",
  download: "Baixar",
  downloading: "Baixando…",
  downloaded: "Arquivo baixado.",
  blocked: "O navegador bloqueou a abertura. Use Baixar.",
  retryPreview: "Tentar de novo",
  removeTitle: "Remover esta via?",
  remove: "Remover",
  removing: "Removendo…",
  removed: "Via removida.",
  closedNote: "O contrato está encerrado.",
  contractStays: "O contrato continua.",
  contractStaysRemoved: "O contrato continua removido.",
  lastRemovedNote: "Sem ela, o contrato volta a ficar sem via assinada.",
  noMember: "(não é mais membro)",
} as const;

export const BLOB_URL_LIFETIME_MS = 60 * 60_000;
export const TAB_WATCH_INTERVAL_MS = 2_000;

export function revokeWhenClosed(tab: Pick<Window, "closed">, url: string): () => void {
  const release = () => {
    window.clearInterval(watcher);
    window.clearTimeout(limit);
    URL.revokeObjectURL(url);
  };
  const watcher = window.setInterval(() => {
    if (tab.closed) release();
  }, TAB_WATCH_INTERVAL_MS);
  const limit = window.setTimeout(release, BLOB_URL_LIFETIME_MS);
  return release;
}
export const PDF_TYPE = "application/pdf";

export function canOpenInTab(attachment: Pick<ContractAttachment, "kind" | "content_type">): boolean {
  return attachment.kind === "document" && attachment.content_type === PDF_TYPE;
}

function kindText(attachment: ContractAttachment): string {
  return attachment.kind === "photo" ? "Foto" : "PDF";
}

function personName(person: AttachmentPerson): string {
  return person.name ?? `Usuário ${SIGNED_COPIES_TEXTS.noMember}`;
}

function Tile({
  contractId,
  attachment,
  fetchFile,
}: {
  contractId: string;
  attachment: ContractAttachment;
  fetchFile: SignedCopiesSource["fetchFile"];
}) {
  const holder = useRef<HTMLDivElement>(null);
  const [visible, setVisible] = useState(typeof IntersectionObserver === "undefined");
  useEffect(() => {
    const element = holder.current;
    if (visible || !element) return;
    const observer = new IntersectionObserver((entries) => {
      if (entries.some((entry) => entry.isIntersecting)) setVisible(true);
    });
    observer.observe(element);
    return () => observer.disconnect();
  }, [visible]);
  const preview = useQuery({
    queryKey: ["contract-attachment-preview", getActiveCompanyId(), contractId, attachment.id],
    queryFn: ({ signal }) => fetchFile(attachment.id, { preview: true, signal }),
    enabled: attachment.kind === "photo" && visible,
    staleTime: Number.POSITIVE_INFINITY,
    gcTime: 0,
    retry: false,
  });
  const url = useBlobUrl(preview.data?.blob);

  return (
    <div
      ref={holder}
      className="flex size-14 shrink-0 items-center justify-center overflow-hidden rounded-md border bg-muted text-muted-foreground"
    >
      {attachment.kind === "document" ? (
        <FileText aria-hidden="true" className="size-6" />
      ) : url ? (
        <img src={url} alt="" className="size-full object-cover" />
      ) : preview.isError ? (
        <button
          type="button"
          onClick={() => void preview.refetch()}
          aria-label={`${SIGNED_COPIES_TEXTS.retryPreview}: ${attachment.file_name}`}
          title={SIGNED_COPIES_TEXTS.retryPreview}
          className="flex size-full items-center justify-center focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
        >
          <ImageOff aria-hidden="true" className="size-5" />
        </button>
      ) : (
        <Spinner aria-hidden="true" />
      )}
    </div>
  );
}

function RemovedLine({ attachment }: { attachment: ContractAttachment }) {
  const who = attachment.removed_by ? personName(attachment.removed_by) : "Alguém";
  return (
    <li className="flex items-center gap-2 px-4 py-3 text-sm text-muted-foreground">
      <FileX2 aria-hidden="true" className="size-4 shrink-0" />
      {`Via removida por ${who} em ${formatDate(attachment.removed_at)}.`}
    </li>
  );
}

export function SignedCopiesSection({
  contract,
  headingRef,
  readOnly = false,
}: {
  contract: Contract | SignedCopiesSource;
  headingRef: RefObject<HTMLHeadingElement | null>;
  readOnly?: boolean;
}) {
  const source = useMemo(() => ("fetchFile" in contract ? contract : contractSignedCopies(contract)), [contract]);
  const isOwner = useIsOwner();
  const mayUpdate = useCan(source.updatePermission) || isOwner;
  const canUpdate = mayUpdate && !readOnly;
  const ownerRemoves = mayUpdate && source.closed === true && !isOwner;
  const queryClient = useQueryClient();
  const active = source.attachments.filter((each) => each.removed_at === null);
  const attachments = readOnly ? active : source.attachments;
  const photos = active.filter((each) => each.kind === "photo");
  const [adding, setAdding] = useState(false);
  const [viewing, setViewing] = useState<number | null>(null);
  const [removing, setRemoving] = useState<ContractAttachment | null>(null);
  const [downloading, setDownloading] = useState<string | null>(null);
  const [announcement, setAnnouncement] = useState("");
  const opener = useRef<HTMLElement | null>(null);
  const addButton = useRef<HTMLButtonElement>(null);
  const remove = useMutation({
    mutationFn: (attachmentId: string) => source.remove(attachmentId),
    onSuccess: () => source.refresh(queryClient),
  });
  const full = active.length >= SIGNED_COPIES_LIMIT;
  const fullText = ownerRemoves ? SIGNED_COPIES_TEXTS.fullForOwner : SIGNED_COPIES_TEXTS.full;
  const numberText = source.number ?? source.id.slice(0, 8);

  const viewerItems: MediaViewerItem[] = photos.map((photo, position) => ({
    id: photo.id,
    alt: `Via assinada ${position + 1} do contrato ${numberText}`,
    caption: `${photo.file_name} · enviado em ${formatDateTime(photo.uploaded_at)}`,
    load: async (signal) => (await source.fetchFile(photo.id, { signal })).blob,
    loadPreview: async (signal) => (await source.fetchFile(photo.id, { preview: true, signal })).blob,
  }));

  const open = async (attachment: ContractAttachment, trigger: HTMLElement | null) => {
    opener.current = trigger;
    if (attachment.kind === "photo") {
      setViewing(photos.findIndex((each) => each.id === attachment.id));
      return;
    }
    if (!canOpenInTab(attachment)) return;
    const tab = window.open("about:blank", "_blank");
    if (!tab) {
      notify.error(SIGNED_COPIES_TEXTS.blocked);
      return;
    }
    tab.opener = null;
    try {
      const { blob } = await source.fetchFile(attachment.id);
      const url = URL.createObjectURL(new Blob([blob], { type: PDF_TYPE }));
      tab.location.href = url;
      revokeWhenClosed(tab, url);
    } catch (error) {
      tab.close();
      notify.error(errorMessage(error));
    }
  };

  const download = async (attachment: ContractAttachment) => {
    setDownloading(attachment.id);
    try {
      const { blob, fileName } = await source.fetchFile(attachment.id);
      saveBlob(blob, fileName ?? attachment.file_name);
      setAnnouncement(SIGNED_COPIES_TEXTS.downloaded);
    } catch (error) {
      notify.error(errorMessage(error));
    } finally {
      setDownloading(null);
    }
  };

  const actionsOf = (attachment: ContractAttachment): RowAction[] => [
    ...(attachment.kind === "photo" || canOpenInTab(attachment)
      ? [{ kind: "select" as const, label: SIGNED_COPIES_TEXTS.open, onSelect: () => void open(attachment, null) }]
      : []),
    { kind: "select", label: SIGNED_COPIES_TEXTS.download, onSelect: () => void download(attachment) },
    ...(mayUpdate && !ownerRemoves
      ? [{ kind: "destructive" as const, label: SIGNED_COPIES_TEXTS.remove, onSelect: () => setRemoving(attachment) }]
      : []),
  ];

  const addControl = canUpdate ? (
    <Button
      ref={addButton}
      type="button"
      variant="outline"
      disabled={full}
      onClick={() => setAdding(true)}
    >
      <Plus aria-hidden="true" />
      {SIGNED_COPIES_TEXTS.add}
    </Button>
  ) : null;

  const afterRemoval = readOnly
    ? SIGNED_COPIES_TEXTS.contractStaysRemoved
    : [SIGNED_COPIES_TEXTS.contractStays, ...(active.length === 1 ? [SIGNED_COPIES_TEXTS.lastRemovedNote] : [])].join(" ");

  const confirmRemoval = async () => {
    if (!removing) return;
    try {
      await remove.mutateAsync(removing.id);
    } catch (error) {
      if (isNotFound(error)) {
        await source.refresh(queryClient);
        return;
      }
      if (isForbidden(error)) void source.refresh(queryClient);
      throw error;
    }
    notify.success(SIGNED_COPIES_TEXTS.removed);
  };

  return (
    <section aria-labelledby={SIGNED_COPIES_ANCHOR} className="flex flex-col gap-3 print:hidden">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <SectionHeading id={SIGNED_COPIES_ANCHOR} headingRef={headingRef}>
          {`${SIGNED_COPIES_TEXTS.heading} (${active.length})`}
        </SectionHeading>
        {addControl}
      </div>
      {readOnly ? null : (
        <>
          <p className="text-sm text-muted-foreground">{SIGNED_COPIES_TEXTS.intro}</p>
          <p role="status" className="text-sm text-muted-foreground">
            {`Vias: ${active.length} de ${SIGNED_COPIES_LIMIT}`}
          </p>
        </>
      )}
      {ownerRemoves && active.length > 0 ? (
        <p className="text-sm text-muted-foreground">{SIGNED_COPIES_TEXTS.ownerRemoves}</p>
      ) : null}
      {full && canUpdate ? <p className="text-sm text-muted-foreground">{fullText}</p> : null}
      {!mayUpdate && !readOnly ? <p className="text-sm text-muted-foreground">{SIGNED_COPIES_TEXTS.readOnly}</p> : null}
      {attachments.length === 0 && readOnly ? (
        <p className="text-sm text-muted-foreground">{SIGNED_COPIES_TEXTS.noneKept}</p>
      ) : attachments.length === 0 ? (
        <EmptyState
          icon={FileSignature}
          title={SIGNED_COPIES_TEXTS.emptyTitle}
          description={SIGNED_COPIES_TEXTS.emptyText}
          headingLevel={3}
        />
      ) : (
        <ul className="divide-y surface">
          {attachments.map((attachment) =>
            attachment.removed_at !== null ? (
              <RemovedLine key={attachment.id} attachment={attachment} />
            ) : (
              <li key={attachment.id} className="flex items-center gap-3 px-4 py-3" aria-label={attachment.file_name}>
                <Tile contractId={source.id} attachment={attachment} fetchFile={source.fetchFile} />
                <div className="min-w-0 flex-1">
                  <p className="truncate font-medium" title={attachment.file_name}>
                    {attachment.file_name}
                  </p>
                  <p className="text-sm text-muted-foreground">
                    {`${kindText(attachment)} · ${formatFileSize(attachment.size_bytes)} · enviado por ${personName(attachment.uploaded_by)} em ${formatDateTime(attachment.uploaded_at)}`}
                  </p>
                </div>
                <div className="hidden shrink-0 items-center gap-1 md:flex">
                  {attachment.kind === "photo" || canOpenInTab(attachment) ? (
                    <Button
                      type="button"
                      variant="outline"
                      size="sm"
                      aria-label={`${SIGNED_COPIES_TEXTS.open} ${attachment.file_name}`}
                      onClick={(event) => void open(attachment, event.currentTarget)}
                    >
                      <ExternalLink aria-hidden="true" />
                      {SIGNED_COPIES_TEXTS.open}
                    </Button>
                  ) : null}
                  <Button
                    type="button"
                    variant="ghost"
                    size="sm"
                    aria-label={`${SIGNED_COPIES_TEXTS.download} ${attachment.file_name}`}
                    disabled={downloading === attachment.id}
                    onClick={() => void download(attachment)}
                  >
                    {downloading === attachment.id ? <Spinner aria-hidden="true" /> : <Download aria-hidden="true" />}
                    {downloading === attachment.id ? SIGNED_COPIES_TEXTS.downloading : SIGNED_COPIES_TEXTS.download}
                  </Button>
                </div>
                <RowActions label={`Ações da via ${attachment.file_name}`} actions={actionsOf(attachment)} />
              </li>
            ),
          )}
        </ul>
      )}
      <p role="status" className="sr-only">
        {announcement}
      </p>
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
      <SignedCopiesSheet
        contract={source}
        source={source}
        existing={active.length}
        open={adding}
        onOpenChange={setAdding}
        texts={{ ...SIGNED_COPIES_SHEET_TEXTS, limit: fullText, count: countText }}
      />
      <ConfirmDialog
        open={removing !== null}
        onOpenChange={(next) => {
          if (!next) setRemoving(null);
        }}
        title={SIGNED_COPIES_TEXTS.removeTitle}
        description={
          removing
            ? `${source.closed ? `${SIGNED_COPIES_TEXTS.closedNote} ` : ""}O arquivo ${removing.file_name} é apagado de vez e não há como recuperá-lo. ${afterRemoval}`
            : ""
        }
        confirmLabel={SIGNED_COPIES_TEXTS.remove}
        pendingLabel={SIGNED_COPIES_TEXTS.removing}
        blockingCodes={{ forbidden: null }}
        onConfirm={confirmRemoval}
        onCloseAutoFocus={(event) => {
          event.preventDefault();
          headingRef.current?.focus();
        }}
      />
    </section>
  );
}
