"use client";

import { useQueryClient } from "@tanstack/react-query";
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
import { DOWNLOAD_LIFETIME_MS, formatFileSize, saveBlob } from "@/lib/files";
import { formatDateTimeText } from "@/lib/formatters";
import { askBeforeLeaving } from "@/lib/leaving";
import { notify } from "@/lib/notify";
import { UPLOAD_TEXTS } from "@/lib/upload-texts";

import {
  fetchTaskFile,
  refreshTaskFiles,
  rereadTaskFiles,
  useRemoveTaskFile,
  useTaskFilePreview,
  useTaskFiles,
  type TaskFile,
} from "../api/files";
import { personLabel } from "../lib/person-label";
import { TASK_FILES_LIMIT, TASK_FILE_ACCEPT, TASK_FILE_KIND_LABELS, taskFileKind } from "../lib/task-file";
import { TaskFileSending } from "./task-file-sending";

export const FILES_TEXTS = {
  title: "Arquivos",
  add: "Adicionar arquivo",
  takePhoto: "Tirar foto",
  choose: "Escolher arquivo",
  empty: "Nenhum arquivo ainda. Envie PDF, foto, Word ou Excel.",
  limits: "PDF, foto, Word ou Excel. Fotos até 10 MB, os outros até 20 MB.",
  full: "Esta tarefa já tem 20 arquivos.",
  sent: "Arquivo adicionado.",
  photoSent: "Foto adicionada.",
  alreadyThere: "Este arquivo já estava na tarefa.",
  see: "Ver",
  download: "Baixar",
  remove: "Remover",
  removed: "Arquivo removido.",
  irreversible: "Esta ação não pode ser desfeita.",
  leaving: "O envio para. Para continuar, abra esta tarefa de novo e escolha o mesmo arquivo.",
};

const PDF_TYPE = "application/pdf";

export type AddTaskFiles = (files: File[]) => void;
type Sending = { key: number; file: File; stopped: boolean };

function nameOf(file: TaskFile): string {
  return file.name ?? TASK_FILE_KIND_LABELS[file.kind];
}

function Thumbnail({ taskId, file }: { taskId: string; file: TaskFile }) {
  const url = useBlobUrl(useTaskFilePreview(taskId, file).data);
  const Icon = file.kind === "photo" ? ImageIcon : file.kind === "excel" ? FileSpreadsheet : FileText;
  return (
    <span className="flex size-14 shrink-0 items-center justify-center overflow-hidden rounded-md border bg-muted text-muted-foreground">
      {url ? <img src={url} alt="" className="size-full object-cover" /> : <Icon aria-hidden="true" className="size-6" />}
    </span>
  );
}

function FileRow({
  taskId,
  file,
  onOpen,
  entries,
}: {
  taskId: string;
  file: TaskFile;
  onOpen: () => void;
  entries: MenuEntry[];
}) {
  const name = nameOf(file);
  const action = file.kind === "photo" || file.kind === "pdf" ? FILES_TEXTS.see : FILES_TEXTS.download;
  return (
    <li className="flex items-center gap-3 py-3">
      <Thumbnail taskId={taskId} file={file} />
      <div className="min-w-0 flex-1">
        <p className="truncate font-medium" title={name}>
          {name}
        </p>
        <p className="text-sm text-muted-foreground tabular-nums wrap-anywhere">
          {[
            TASK_FILE_KIND_LABELS[file.kind],
            formatFileSize(file.size_bytes),
            personLabel(file.uploaded_by),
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

export function TaskFiles({ taskId, canWork, addRef }: { taskId: string; canWork: boolean; addRef?: Ref<AddTaskFiles> }) {
  const headingId = useId();
  const heading = useRef<HTMLHeadingElement>(null);
  const queryClient = useQueryClient();
  const files = useTaskFiles(taskId);
  const removal = useRemoveTaskFile(taskId);
  const refreshPermissions = useRefreshPermissionsOnForbidden();
  const [sending, setSending] = useState<Sending[]>([]);
  const [viewing, setViewing] = useState<number | null>(null);
  const [removing, setRemoving] = useState<TaskFile | null>(null);
  const [removed, setRemoved] = useState(false);
  const [leaving, setLeaving] = useState<{ leave: () => void } | null>(null);
  const [moving, setMoving] = useState(0);
  const lastKey = useRef(0);
  const rows = files.data ?? [];
  const photos = rows.filter((file) => file.kind === "photo");
  const taken = rows.length + sending.length;
  const next = sending.find((each) => !each.stopped)?.key;

  const add: AddTaskFiles = (chosen) => {
    const kept = chosen.slice(0, Math.max(0, TASK_FILES_LIMIT - taken));
    if (kept.length < chosen.length) notify.error(FILES_TEXTS.full);
    setSending((old) => [...old, ...kept.map((file) => ({ key: (lastKey.current += 1), file, stopped: false }))]);
    heading.current?.scrollIntoView?.({ block: "nearest" });
  };
  useImperativeHandle(addRef, () => add);
  const isSending = moving > 0;
  useEffect(() => (isSending ? askBeforeLeaving((leave) => setLeaving({ leave })) : undefined), [isSending]);

  if (files.data?.length === 0 && !canWork) return null;

  const drop = (key: number) => setSending((old) => old.filter((each) => each.key !== key));
  const showError = (error: unknown) => {
    refreshPermissions(error);
    if (isApiError(error) && error.status === 404) void refreshTaskFiles(queryClient, taskId);
    if (!isHandledByTheShell(error)) notify.error(errorMessage(error));
  };
  const download = async (file: TaskFile) => {
    try {
      const { blob, fileName } = await fetchTaskFile(taskId, file.id);
      saveBlob(blob, file.name ?? fileName ?? nameOf(file));
    } catch (error) {
      showError(error);
    }
  };
  const openPdf = async (file: TaskFile) => {
    const tab = window.open("about:blank", "_blank");
    if (!tab) return download(file);
    tab.opener = null;
    try {
      const { blob } = await fetchTaskFile(taskId, file.id);
      const url = URL.createObjectURL(new Blob([blob], { type: PDF_TYPE }));
      tab.location.href = url;
      window.setTimeout(() => URL.revokeObjectURL(url), DOWNLOAD_LIFETIME_MS);
    } catch (error) {
      tab.close();
      showError(error);
    }
  };
  const open = (file: TaskFile) => {
    if (file.kind === "photo") setViewing(photos.indexOf(file));
    else void (file.kind === "pdf" ? openPdf(file) : download(file));
  };
  const entriesOf = (file: TaskFile): MenuEntry[] => [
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
      <h2 id={headingId} ref={heading} tabIndex={-1} className="scroll-mt-20 text-lg font-semibold outline-none">
        {FILES_TEXTS.title}
      </h2>
      {files.isPending ? (
        <div role="status" aria-busy="true" className="flex flex-col gap-3">
          <span className="sr-only">Carregando…</span>
          <Skeleton className="h-14" />
        </div>
      ) : files.data ? (
        <>
          {rows.length === 0 && sending.length === 0 ? <p className="text-muted-foreground">{FILES_TEXTS.empty}</p> : null}
          <ul className="flex flex-col divide-y empty:hidden">
            {rows.map((file) => (
              <FileRow key={file.id} taskId={taskId} file={file} onOpen={() => open(file)} entries={entriesOf(file)} />
            ))}
          </ul>
        </>
      ) : (
        <ErrorAlert message={errorMessage(files.error)} onRetry={() => void files.refetch()} />
      )}
      {sending.length > 0 ? (
        <ul className="flex flex-col gap-2">
          {sending.map(({ key, file }) => (
            <TaskFileSending
              key={key}
              taskId={taskId}
              file={file}
              turn={key === next}
              wasSaved={async (sent) => {
                const known = new Set(rows.map(({ id }) => id));
                const now = await rereadTaskFiles(queryClient, taskId);
                return now.some(({ id, name, size_bytes }) => !known.has(id) && name === sent.name && size_bytes === sent.size);
              }}
              onMoving={(started) => setMoving((count) => count + (started ? 1 : -1))}
              onSent={(alreadyThere) => {
                if (alreadyThere) notify.info(FILES_TEXTS.alreadyThere);
                else notify.success(taskFileKind(file) === "photo" ? FILES_TEXTS.photoSent : FILES_TEXTS.sent);
                void refreshTaskFiles(queryClient, taskId).then(() => drop(key));
              }}
              onStopped={(error) => {
                refreshPermissions(error);
                setSending((old) => old.map((each) => (each.key === key ? { ...each, stopped: true } : each)));
              }}
              onLeft={(mayBeSaved) => {
                drop(key);
                if (mayBeSaved) void refreshTaskFiles(queryClient, taskId);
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
            maxFiles={TASK_FILES_LIMIT}
            existing={taken}
            accept={TASK_FILE_ACCEPT}
            onFiles={add}
            messages={{ limit: FILES_TEXTS.full, overflow: FILES_TEXTS.full }}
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
          caption: `${personLabel(file.uploaded_by)} · ${formatDateTimeText(file.uploaded_at)}`,
          load: async (signal) => (await fetchTaskFile(taskId, file.id, { signal })).blob,
          loadPreview: async (signal) => (await fetchTaskFile(taskId, file.id, { preview: true, signal })).blob,
        }))}
        index={viewing}
        onIndexChange={setViewing}
        onClose={() => setViewing(null)}
      />
      <ConfirmDialog
        open={leaving !== null}
        onOpenChange={(isOpen) => (isOpen ? undefined : setLeaving(null))}
        title={UPLOAD_TEXTS.leaveTitle}
        description={FILES_TEXTS.leaving}
        confirmLabel={UPLOAD_TEXTS.leave}
        cancelLabel={UPLOAD_TEXTS.back}
        variant="default"
        onConfirm={() => leaving?.leave()}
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
            await removal.mutateAsync(removing.id);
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
