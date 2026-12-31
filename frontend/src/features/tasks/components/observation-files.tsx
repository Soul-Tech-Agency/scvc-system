"use client";

import { ImageOff, VideoOff } from "lucide-react";
import { useEffect, useRef, useState } from "react";

import { ActionsMenu, type MenuEntry } from "@/components/shared/actions-menu";
import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { MediaViewer, type MediaViewerItem } from "@/components/shared/media-viewer";
import { UploadQueueFooter } from "@/components/shared/upload-queue-parts";
import { Button } from "@/components/ui/button";
import { useActiveCompany, useCan } from "@/lib/account/active-company-context";
import { useRefreshPermissionsOnForbidden } from "@/lib/account/refresh-permissions";
import { isApiError } from "@/lib/api/api-error";
import { formatFileSize } from "@/lib/files";
import { formatCalendarDate, formatDate, formatDateTimeText, formatTime } from "@/lib/formatters";
import type { MediaKind } from "@/lib/media";
import { notify } from "@/lib/notify";
import { UPLOAD_TEXTS } from "@/lib/upload-texts";
import { useLeaveGuard } from "@/lib/use-leave-guard";

import { fetchPhoto, fetchVideo, useRemoveAttachment, type Attachment } from "../api/attachments";
import type { Observation } from "../api/observations";
import { useAttachmentQueue } from "../lib/attachment-queue";
import { mediaName, ofKind } from "../lib/chosen-media";
import { RETRY_LABEL, personName } from "../lib/labels";
import { PreviewSquare, useAttachmentPreview } from "./attachment-preview";
import { MediaChooser } from "./media-chooser";

export const OBSERVATION_FILES_TEXTS = {
  title: "Fotos e vídeos",
  empty: "Nenhuma foto ou vídeo.",
  open: "Abrir",
  failedPreview: "Não foi possível carregar",
  leaving: "As fotos e os vídeos que ainda não foram enviados serão perdidos. A observação continua registrada.",
  removing: "Removendo…",
  irreversible: "O arquivo é apagado de vez e não há como recuperá-lo. A observação continua.",
};

const KIND_TEXTS = {
  photo: {
    name: "foto",
    actions: "Ações da foto",
    remove: "Remover foto",
    question: "Remover esta foto?",
    removed: "Foto removida.",
    removedBy: "Foto removida por",
  },
  video: {
    name: "vídeo",
    actions: "Ações do vídeo",
    remove: "Remover vídeo",
    question: "Remover este vídeo?",
    removed: "Vídeo removido.",
    removedBy: "Vídeo removido por",
  },
} satisfies Record<MediaKind, Record<string, string>>;

function Tile({
  observationId,
  attachment,
  number,
  total,
  onOpen,
  onRemove,
}: {
  observationId: string;
  attachment: Attachment;
  number: number;
  total: number;
  onOpen: () => void;
  onRemove: (() => void) | null;
}) {
  const { holder, kind, url, isFailed, retry } = useAttachmentPreview(observationId, attachment);
  const texts = KIND_TEXTS[kind];
  const entries: MenuEntry[] = [
    { kind: "action", label: OBSERVATION_FILES_TEXTS.open, onSelect: onOpen },
    ...(onRemove ? [{ kind: "destructive" as const, label: texts.remove, onSelect: onRemove }] : []),
  ];
  return (
    <li className="flex min-w-0 flex-col gap-1 md:w-24">
      <button
        type="button"
        aria-label={`${OBSERVATION_FILES_TEXTS.open} ${texts.name} ${number} de ${total}`}
        onClick={onOpen}
        className="rounded-md outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
      >
        <PreviewSquare holder={holder} kind={kind} url={url} isFailed={isFailed} className="aspect-square w-full" />
      </button>
      {isFailed ? (
        <div className="text-xs text-muted-foreground">
          <p>{OBSERVATION_FILES_TEXTS.failedPreview}</p>
          <Button
            type="button"
            variant="link"
            aria-label={`${RETRY_LABEL}: ${texts.name} ${number}`}
            className="h-auto p-0 text-xs max-md:min-h-11"
            onClick={retry}
          >
            {RETRY_LABEL}
          </Button>
        </div>
      ) : null}
      <p className="text-xs text-muted-foreground tabular-nums wrap-anywhere">
        {[personName(attachment.uploaded_by), ...(kind === "video" ? [formatFileSize(attachment.size_bytes)] : [])].join(
          " · ",
        )}
      </p>
      <div className="flex items-center justify-between gap-1 text-xs text-muted-foreground tabular-nums">
        {formatTime(attachment.uploaded_at)}
        <ActionsMenu label={`${texts.actions} ${number}`} entries={entries} className="shrink-0" />
      </div>
    </li>
  );
}

function RemovedLine({ attachment }: { attachment: Attachment }) {
  const Icon = attachment.kind === "video" ? VideoOff : ImageOff;
  const who = attachment.removed_by ? personName(attachment.removed_by) : "alguém";
  return (
    <li className="flex items-center gap-2 text-sm text-muted-foreground">
      <Icon aria-hidden="true" className="size-4 shrink-0" />
      <span className="min-w-0 wrap-anywhere">
        {`${KIND_TEXTS[attachment.kind].removedBy} ${who} em ${formatDate(attachment.removed_at)}.`}
      </span>
    </li>
  );
}

export function ObservationFiles({ observation }: { observation: Observation }) {
  const canUpdate = useCan("observation:update");
  const userId = useActiveCompany()?.userId;
  const refreshPermissions = useRefreshPermissionsOnForbidden();
  const removal = useRemoveAttachment(observation.id);
  const saved = observation.attachments.filter(({ removed_at }) => removed_at === null);
  const removed = observation.attachments.filter(({ removed_at }) => removed_at !== null);
  const queue = useAttachmentQueue(observation, saved);
  const guard = useLeaveGuard(queue.isUnfinished);
  const heading = useRef<HTMLHeadingElement>(null);
  const [cameWithFiles] = useState(queue.items.length > 0);
  const [viewing, setViewing] = useState<number | null>(null);
  const [toRemove, setToRemove] = useState<Attachment | null>(null);
  const [askingToRemove, setAskingToRemove] = useState(false);
  const [wasRemoved, setWasRemoved] = useState(false);
  const canSend = canUpdate || observation.author.user_id === userId;
  const removalTexts = KIND_TEXTS[toRemove?.kind ?? "photo"];

  useEffect(() => {
    if (!cameWithFiles) return;
    const timer = window.setTimeout(() => heading.current?.scrollIntoView?.({ block: "start" }), 0);
    return () => window.clearTimeout(timer);
  }, [cameWithFiles]);

  const place = [formatCalendarDate(observation.date), observation.sector?.name, observation.point].filter(Boolean).join(", ");
  const numberOf = (attachment: Attachment) => ofKind(saved, attachment.kind).indexOf(attachment) + 1;
  const viewerItems = saved.map((attachment): MediaViewerItem => {
    const item = {
      id: attachment.id,
      caption: `${personName(attachment.uploaded_by)} · ${formatDateTimeText(attachment.uploaded_at)}`,
    };
    if (attachment.kind === "video") {
      return {
        ...item,
        kind: "video",
        sizeBytes: attachment.size_bytes,
        load: (signal, onProgress) => fetchVideo(observation.id, attachment, signal, onProgress),
      };
    }
    return {
      ...item,
      alt: `Foto ${numberOf(attachment)} de ${ofKind(saved, "photo").length} da observação de ${place}`,
      load: (signal) => fetchPhoto(observation.id, attachment.id, { signal }),
      loadPreview: (signal) => fetchPhoto(observation.id, attachment.id, { preview: true, signal }),
    };
  });

  return (
    <section aria-labelledby="fotos-e-videos" className="flex flex-col gap-3">
      <h2 id="fotos-e-videos" ref={heading} tabIndex={-1} className="scroll-mt-20 text-lg font-semibold outline-none">
        {`${OBSERVATION_FILES_TEXTS.title} (${saved.length})`}
      </h2>
      {saved.length > 0 ? (
        <ul aria-labelledby="fotos-e-videos" className="grid grid-cols-3 gap-2 md:flex md:flex-wrap md:gap-4">
          {saved.map((attachment, index) => (
            <Tile
              key={attachment.id}
              observationId={observation.id}
              attachment={attachment}
              number={numberOf(attachment)}
              total={ofKind(saved, attachment.kind).length}
              onOpen={() => setViewing(index)}
              onRemove={
                canUpdate || attachment.uploaded_by.user_id === userId
                  ? () => {
                      setWasRemoved(false);
                      setToRemove(attachment);
                      setAskingToRemove(true);
                    }
                  : null
              }
            />
          ))}
        </ul>
      ) : queue.items.length === 0 ? (
        <p className="text-muted-foreground">{OBSERVATION_FILES_TEXTS.empty}</p>
      ) : null}
      {removed.length > 0 ? (
        <ul className="flex flex-col gap-1">
          {removed.map((attachment) => (
            <RemovedLine key={attachment.id} attachment={attachment} />
          ))}
        </ul>
      ) : null}
      {canSend || queue.items.length > 0 ? (
        <MediaChooser
          items={queue.items}
          saved={saved}
          onFiles={queue.add}
          onRetry={queue.retry}
          onRemove={queue.remove}
        />
      ) : null}
      {queue.items.length > 0 ? (
        <UploadQueueFooter
          uploads={queue.items.map((item) => ({ key: item.key, name: mediaName(item), view: item.view }))}
        />
      ) : null}
      <MediaViewer items={viewerItems} index={viewing} onIndexChange={setViewing} onClose={() => setViewing(null)} />
      <ConfirmDialog
        open={guard.asking}
        onOpenChange={(open) => (open ? undefined : guard.stay())}
        title={UPLOAD_TEXTS.leaveTitle}
        description={OBSERVATION_FILES_TEXTS.leaving}
        confirmLabel={UPLOAD_TEXTS.leave}
        cancelLabel={UPLOAD_TEXTS.back}
        onConfirm={() => {
          queue.clear();
          guard.leave();
        }}
      />
      <ConfirmDialog
        open={askingToRemove}
        onOpenChange={setAskingToRemove}
        title={removalTexts.question}
        description={OBSERVATION_FILES_TEXTS.irreversible}
        confirmLabel="Remover"
        pendingLabel={OBSERVATION_FILES_TEXTS.removing}
        onError={refreshPermissions}
        onCloseAutoFocus={(event) => {
          if (!wasRemoved) return;
          event.preventDefault();
          heading.current?.focus();
        }}
        onConfirm={async () => {
          if (!toRemove) return;
          try {
            await removal.mutateAsync(toRemove.id);
          } catch (error) {
            if (!isApiError(error) || error.status !== 404) throw error;
          }
          setWasRemoved(true);
          notify.success(removalTexts.removed);
        }}
      />
    </section>
  );
}
