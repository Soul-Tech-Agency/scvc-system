"use client";

import { useQuery, type QueryKey } from "@tanstack/react-query";
import { FileSpreadsheet, FileText, Image as ImageIcon } from "lucide-react";
import { useEffect, useId, useImperativeHandle, useRef, useState, type Ref } from "react";

import { ActionsMenu, type MenuEntry } from "@/components/shared/actions-menu";
import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { ErrorAlert } from "@/components/shared/error-state";
import { FileInput } from "@/components/shared/file-input";
import { MediaViewer, useBlobUrl } from "@/components/shared/media-viewer";
import { Button } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";
import { useRefreshPermissionsOnForbidden } from "@/lib/account/refresh-permissions";
import { errorMessage, isApiError, isHandledByTheShell } from "@/lib/api/api-error";
import type { InPartsOptions } from "@/lib/api/chunked-upload";
import type { UploadPurpose } from "@/lib/api/upload-paths";
import { DOWNLOAD_LIFETIME_MS, formatFileSize, saveBlob } from "@/lib/files";
import { formatDateTimeText } from "@/lib/formatters";
import { askBeforeLeaving } from "@/lib/leaving";
import { notify } from "@/lib/notify";
import { RECORD_FILE_ACCEPT, RECORD_FILE_KIND_LABELS, recordFileKind, type RecordFileKind } from "@/lib/record-file";
import { UPLOAD_TEXTS } from "@/lib/upload-texts";

import { RecordFileSending } from "./record-file-sending";

export const FILES_TEXTS = {
  title: "Arquivos",
  add: "Adicionar arquivo",
  takePhoto: "Tirar foto",
  choose: "Escolher arquivo",
  empty: "Nenhum arquivo ainda. Envie PDF, foto, Word ou Excel.",
  limits: "PDF, foto, Word ou Excel. Fotos até 10 MB, os outros até 20 MB.",
  sent: "Arquivo adicionado.",
  photoSent: "Foto adicionada.",
  see: "Ver",
  download: "Baixar",
  remove: "Remover",
  removed: "Arquivo removido.",
  irreversible: "Esta ação não pode ser desfeita.",
};

const PDF_TYPE = "application/pdf";

export type RecordFile = {
  id: string;
  kind: RecordFileKind;
  name: string | null;
  size_bytes: number;
  uploaded_at: string;
  removable: boolean;
  sentBy: string;
};

type Download = { blob: Blob; fileName: string | null };

export type RecordFilesSource = {
  purpose: UploadPurpose;
  limit: number;
  texts: { full: string; alreadyThere: string; leaving: string; none?: string };
  files: { data: RecordFile[] | undefined; isPending: boolean; error: unknown; refetch: () => unknown };
  previewKey: (fileId: string) => QueryKey;
  send: (file: File, options: InPartsOptions) => Promise<{ alreadyThere: boolean }>;
  fetch: (fileId: string, options?: { preview?: boolean; signal?: AbortSignal }) => Promise<Download>;
  remove: (fileId: string) => Promise<void>;
  refresh: () => Promise<unknown>;
  reread: () => Promise<Pick<RecordFile, "id" | "name" | "size_bytes">[]>;
};

export type AddFiles = (files: File[]) => void;
export type AskBeforeClosing = (close: () => void) => void;
type Sending = { key: number; file: File; stopped: boolean };

function nameOf(file: RecordFile): string {
  return file.name ?? RECORD_FILE_KIND_LABELS[file.kind];
}

function Thumbnail({ source, file }: { source: RecordFilesSource; file: RecordFile }) {
  const preview = useQuery({
    queryKey: source.previewKey(file.id),
    queryFn: async ({ signal }) => (await source.fetch(file.id, { preview: true, signal })).blob,
    enabled: file.kind === "photo",
    staleTime: Number.POSITIVE_INFINITY,
    gcTime: 0,
    retry: false,
  });
  const url = useBlobUrl(preview.data);
  const Icon = file.kind === "photo" ? ImageIcon : file.kind === "excel" ? FileSpreadsheet : FileText;
  return (
    <span className="flex size-14 shrink-0 items-center justify-center overflow-hidden rounded-md border bg-muted text-muted-foreground">
      {url ? <img src={url} alt="" className="size-full object-cover" /> : <Icon aria-hidden="true" className="size-6" />}
    </span>
  );
}

function FileRow({
  source,
  file,
  onOpen,
  entries,
}: {
  source: RecordFilesSource;
  file: RecordFile;
  onOpen: () => void;
  entries: MenuEntry[];
}) {
  const name = nameOf(file);
  const action = file.kind === "photo" || file.kind === "pdf" ? FILES_TEXTS.see : FILES_TEXTS.download;
  return (
    <li className="flex items-center gap-3 py-3">
      <Thumbnail source={source} file={file} />
      <div className="min-w-0 flex-1">
        <p className="truncate font-medium" title={name}>
          {name}
        </p>
        <p className="text-sm text-muted-foreground tabular-nums wrap-anywhere">
          {[
            RECORD_FILE_KIND_LABELS[file.kind],
            formatFileSize(file.size_bytes),
            file.sentBy,
            formatDateTimeText(file.uploaded_at),
          ].join(" · ")}
        </p>
        <Button
          type="button"
          variant="link"
          aria-label={`${action} ${name}`}
          className="h-auto px-0 max-md:min-h-11"
          onClick={onOpen}
        >
          {action}
        </Button>
      </div>
      <ActionsMenu label={`Ações do arquivo ${name}`} entries={entries} />
    </li>
  );
}

export function RecordFiles({
  source,
  canWork,
  heading: Heading = "h2",
  addRef,
  closeRef,
}: {
  source: RecordFilesSource;
  canWork: boolean;
  heading?: "h2" | "h3";
  addRef?: Ref<AddFiles>;
  closeRef?: Ref<AskBeforeClosing>;
}) {
  const { files, limit, texts } = source;
  const headingId = useId();
  const heading = useRef<HTMLHeadingElement>(null);
  const refreshPermissions = useRefreshPermissionsOnForbidden();
  const [sending, setSending] = useState<Sending[]>([]);
  const [viewing, setViewing] = useState<number | null>(null);
  const [removing, setRemoving] = useState<RecordFile | null>(null);
  const [removed, setRemoved] = useState(false);
  const [leaving, setLeaving] = useState<{ leave: () => void } | null>(null);
  const [unfinished, setUnfinished] = useState(0);
  const lastKey = useRef(0);
  const left = useRef(false);
  const rows = files.data ?? [];
  const photos = rows.filter((file) => file.kind === "photo");
  const taken = rows.length + sending.length;
  const next = sending.find((each) => !each.stopped)?.key;

  const add: AddFiles = (chosen) => {
    const kept = chosen.slice(0, Math.max(0, limit - taken));
    if (kept.length < chosen.length) notify.error(texts.full);
    setSending((old) => [...old, ...kept.map((file) => ({ key: (lastKey.current += 1), file, stopped: false }))]);
    heading.current?.scrollIntoView?.({ block: "nearest" });
  };
  useImperativeHandle(addRef, () => add);
  const isUnfinished = unfinished > 0;
  useImperativeHandle(closeRef, () => (close) => (isUnfinished ? setLeaving({ leave: close }) : close()));
  useEffect(() => (isUnfinished ? askBeforeLeaving((leave) => setLeaving({ leave })) : undefined), [isUnfinished]);

  if (files.data?.length === 0 && !canWork && !texts.none) return null;

  const drop = (key: number) => setSending((old) => old.filter((each) => each.key !== key));
  const showError = (error: unknown) => {
    refreshPermissions(error);
    if (isApiError(error) && error.status === 404) void source.refresh();
    if (!isHandledByTheShell(error)) notify.error(errorMessage(error));
  };
  const download = async (file: RecordFile) => {
    try {
      const { blob, fileName } = await source.fetch(file.id);
      saveBlob(blob, file.name ?? fileName ?? nameOf(file));
    } catch (error) {
      showError(error);
    }
  };
  const openPdf = async (file: RecordFile) => {
    const tab = window.open("about:blank", "_blank");
    if (!tab) return download(file);
    tab.opener = null;
    try {
      const { blob } = await source.fetch(file.id);
      const url = URL.createObjectURL(new Blob([blob], { type: PDF_TYPE }));
      tab.location.href = url;
      window.setTimeout(() => URL.revokeObjectURL(url), DOWNLOAD_LIFETIME_MS);
    } catch (error) {
      tab.close();
      showError(error);
    }
  };
  const open = (file: RecordFile) => {
    if (file.kind === "photo") setViewing(photos.indexOf(file));
    else void (file.kind === "pdf" ? openPdf(file) : download(file));
  };
  const entriesOf = (file: RecordFile): MenuEntry[] => [
    ...(file.kind === "photo" || file.kind === "pdf"
      ? [{ kind: "action" as const, label: FILES_TEXTS.download, onSelect: () => void download(file) }]
      : []),
    ...(file.removable
      ? [
          {
            kind: "destructive" as const,
            label: FILES_TEXTS.remove,
            onSelect: () => {
              setRemoved(false);
              setRemoving(file);
            },
          },
        ]
      : []),
  ];

  return (
    <section aria-labelledby={headingId} data-upload-host="" className="flex flex-col gap-3">
      <Heading id={headingId} ref={heading} tabIndex={-1} className="scroll-mt-20 text-lg font-semibold outline-none">
        {FILES_TEXTS.title}
      </Heading>
      {files.isPending ? (
        <div role="status" aria-busy="true" className="flex flex-col gap-3">
          <span className="sr-only">Carregando…</span>
          <Skeleton className="h-14" />
        </div>
      ) : files.data ? (
        <>
          {rows.length === 0 && sending.length === 0 ? <p className="text-muted-foreground">{canWork ? FILES_TEXTS.empty : texts.none}</p> : null}
          <ul className="flex flex-col divide-y empty:hidden">
            {rows.map((file) => (
              <FileRow key={file.id} source={source} file={file} onOpen={() => open(file)} entries={entriesOf(file)} />
            ))}
          </ul>
        </>
      ) : (
        <ErrorAlert message={errorMessage(files.error)} onRetry={() => void files.refetch()} />
      )}
      {sending.length > 0 ? (
        <ul className="flex flex-col gap-2">
          {sending.map(({ key, file }) => (
            <RecordFileSending
              key={key}
              purpose={source.purpose}
              sendFile={source.send}
              file={file}
              turn={key === next}
              savedIds={rows.map(({ id }) => id)}
              wasSaved={async (sent, known) => {
                const now = await source.reread();
                return now.some(({ id, name, size_bytes }) => !known.has(id) && name === sent.name && size_bytes === sent.size);
              }}
              onUnfinished={(started) => setUnfinished((count) => count + (started ? 1 : -1))}
              onSent={(alreadyThere) => {
                if (alreadyThere) notify.info(texts.alreadyThere);
                else notify.success(recordFileKind(file) === "photo" ? FILES_TEXTS.photoSent : FILES_TEXTS.sent);
                void source.refresh().then(() => drop(key));
              }}
              onStopped={(error) => {
                refreshPermissions(error);
                if (isApiError(error) && error.status === 403) void source.refresh();
                setSending((old) => old.map((each) => (each.key === key ? { ...each, stopped: true } : each)));
              }}
              onLeft={(mayBeSaved) => {
                drop(key);
                if (mayBeSaved) void source.refresh();
              }}
            />
          ))}
        </ul>
      ) : null}
      {canWork && files.data ? (
        <>
          <FileInput
            multiple
            variant="documents"
            maxFiles={limit}
            existing={taken}
            accept={RECORD_FILE_ACCEPT}
            onFiles={add}
            messages={{ limit: texts.full, overflow: texts.full }}
            texts={{
              legend: FILES_TEXTS.add,
              takePhoto: FILES_TEXTS.takePhoto,
              choose: FILES_TEXTS.choose,
              chooseFiles: FILES_TEXTS.add,
            }}
          />
          <p className="text-sm text-muted-foreground">{FILES_TEXTS.limits}</p>
        </>
      ) : null}
      <MediaViewer
        items={photos.map((file) => ({
          id: file.id,
          alt: nameOf(file),
          caption: `${file.sentBy} · ${formatDateTimeText(file.uploaded_at)}`,
          load: async (signal) => (await source.fetch(file.id, { signal })).blob,
          loadPreview: async (signal) => (await source.fetch(file.id, { preview: true, signal })).blob,
        }))}
        index={viewing}
        onIndexChange={setViewing}
        onClose={() => setViewing(null)}
        onCloseAutoFocus={(event) => {
          if (rows.length > 0) return;
          event.preventDefault();
          heading.current?.focus();
        }}
      />
      <ConfirmDialog
        open={leaving !== null}
        onOpenChange={(isOpen) => (isOpen ? undefined : setLeaving(null))}
        title={UPLOAD_TEXTS.leaveTitle}
        description={texts.leaving}
        confirmLabel={UPLOAD_TEXTS.leave}
        cancelLabel={UPLOAD_TEXTS.back}
        variant="default"
        onCloseAutoFocus={(event) => {
          if (left.current) event.preventDefault();
          left.current = false;
        }}
        onConfirm={() => {
          left.current = true;
          leaving?.leave();
        }}
      />
      <ConfirmDialog
        open={removing !== null}
        onOpenChange={(isOpen) => (isOpen ? undefined : setRemoving(null))}
        title={removing ? `Remover o arquivo “${nameOf(removing)}”?` : ""}
        description={FILES_TEXTS.irreversible}
        confirmLabel={FILES_TEXTS.remove}
        pendingLabel="Removendo…"
        onCloseAutoFocus={(event) => {
          if (!removed) return;
          event.preventDefault();
          heading.current?.focus();
        }}
        onConfirm={async () => {
          if (!removing) return;
          try {
            await source.remove(removing.id);
          } catch (error) {
            refreshPermissions(error);
            if (!isApiError(error) || error.status !== 404) throw error;
          }
          setRemoved(true);
          notify.success(FILES_TEXTS.removed);
        }}
      />
    </section>
  );
}
