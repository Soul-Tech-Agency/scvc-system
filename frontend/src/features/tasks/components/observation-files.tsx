"use client";

import { ImageOff, VideoOff } from "lucide-react";
import { useEffect, useRef, useState } from "react";

import { ActionsMenu, type MenuEntry } from "@/components/shared/actions-menu";
import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { MediaViewer } from "@/components/shared/media-viewer";
import { UploadQueueFooter } from "@/components/shared/upload-queue-parts";
import { useActiveCompany, useCan } from "@/lib/account/active-company-context";
import { useRefreshPermissionsOnForbidden } from "@/lib/account/refresh-permissions";
import { isApiError } from "@/lib/api/api-error";
import { formatFileSize } from "@/lib/files";
import { formatDate, formatTime } from "@/lib/formatters";
import type { MediaKind } from "@/lib/media";
import { notify } from "@/lib/notify";
import { UPLOAD_TEXTS } from "@/lib/upload-texts";
import { keptUntil } from "@/lib/upload-view";
import { useLeaveGuard } from "@/lib/use-leave-guard";

import { useRemoveAttachment, type Attachment } from "../api/attachments";
import type { Observation } from "../api/observations";
import { useAttachmentQueue } from "../lib/attachment-queue";
import { numberOf, viewerItems } from "../lib/attachment-viewer";
import { mediaName, ofKind, type ChosenMedia } from "../lib/chosen-media";
import { personName } from "../lib/labels";
import { PreviewButton } from "./attachment-preview";
import { MediaChooser } from "./media-chooser";
import { StoppedUploads } from "./stopped-uploads";

export const OBSERVATION_FILES_TEXTS = {
  title: "Fotos e vídeos",
  empty: "Nenhuma foto ou vídeo.",
  open: "Abrir",
  leaving: "As fotos e os vídeos que ainda não foram enviados serão perdidos. A observação continua registrada.",
  leavingOthers: "Os outros arquivos que ainda não foram enviados serão perdidos. A observação continua registrada.",
  removing: "Removendo…",
  irreversible: "O arquivo é apagado de vez e não há como recuperá-lo. A observação continua.",
};

const KIND_TEXTS = {
  photo: {
    actions: "Ações da foto",
    remove: "Remover foto",
    question: "Remover esta foto?",
    removed: "Foto removida.",
    removedBy: "Foto removida por",
  },
  video: {
    actions: "Ações do vídeo",
    remove: "Remover vídeo",
    question: "Remover este vídeo?",
    removed: "Vídeo removido.",
    removedBy: "Vídeo removido por",
  },
} satisfies Record<MediaKind, Record<string, string>>;

function leavingText(unfinished: readonly ChosenMedia[]): string {
  for (const media of unfinished) {
    const until = keptUntil(media.view);
    if (until === null) continue;
    const kept = UPLOAD_TEXTS.leaveBody(mediaName(media), until);
    return unfinished.length > 1 ? `${kept} ${OBSERVATION_FILES_TEXTS.leavingOthers}` : kept;
  }
  return OBSERVATION_FILES_TEXTS.leaving;
}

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
  const { kind } = attachment;
  const texts = KIND_TEXTS[kind];
  const entries: MenuEntry[] = [
    { kind: "action", label: OBSERVATION_FILES_TEXTS.open, onSelect: onOpen },
    ...(onRemove ? [{ kind: "destructive" as const, label: texts.remove, onSelect: onRemove }] : []),
  ];
  return (
    <li className="flex min-w-0 flex-col gap-1 md:w-24">
      <PreviewButton
        observationId={observationId}
        attachment={attachment}
        number={number}
        total={total}
        onOpen={onOpen}
        className="aspect-square w-full"
      />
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
  const guard = useLeaveGuard(queue.unfinished.length > 0);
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
              number={numberOf(attachment, saved)}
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
          onAsking={queue.onAsking}
        />
      ) : null}
      <StoppedUploads
        items={queue.items}
        live={queue.live}
        onCancel={queue.cancelStopped}
        onCanceled={() => heading.current?.focus()}
      />
      {queue.items.length > 0 ? (
        <UploadQueueFooter
          uploads={queue.items.map((item) => ({ key: item.key, name: mediaName(item), view: item.view }))}
        />
      ) : null}
      <MediaViewer
        items={viewerItems({ ...observation, sector: observation.sector?.name }, saved)}
        index={viewing}
        onIndexChange={setViewing}
        onClose={() => setViewing(null)}
      />
      <ConfirmDialog
        open={guard.asking}
        onOpenChange={(open) => (open ? undefined : guard.stay())}
        title={UPLOAD_TEXTS.leaveTitle}
        description={leavingText(queue.unfinished)}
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
