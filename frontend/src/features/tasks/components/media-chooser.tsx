"use client";

import { FileInput } from "@/components/shared/file-input";
import { useBlobUrl } from "@/components/shared/media-viewer";
import { UploadFileRow } from "@/components/shared/upload-file-row";
import type { MediaKind } from "@/lib/media";

import { MEDIA_LABELS, UNKNOWN_LABEL, mediaName, ofKind, type ChosenMedia } from "../lib/chosen-media";

export const MAX_PHOTOS = 10;
export const MAX_VIDEOS = 3;
export const MEDIA_LIMITS = "Fotos até 10 MB. Vídeos até 60 MB, cerca de 30 segundos.";
const MESSAGES = {
  photoLimit: "Esta observação já tem 10 fotos.",
  videoLimit: "Esta observação já tem 3 vídeos.",
  photoOverflow: "Só cabem 10 fotos por observação. As primeiras foram adicionadas.",
  videoOverflow: "Só cabem 3 vídeos por observação. Os primeiros foram adicionados.",
};

function ChosenPhoto({ file }: { file: File }) {
  const url = useBlobUrl(file);
  return url ? <img src={url} alt="" className="size-20 rounded-md object-cover" /> : null;
}

export function MediaChooser({
  items,
  saved = [],
  waitingText,
  onFiles,
  onRetry,
  onRemove,
  onAsking,
}: {
  items: readonly ChosenMedia[];
  saved?: readonly { kind: MediaKind }[];
  waitingText?: Record<MediaKind, string>;
  onFiles: (files: File[]) => void;
  onRetry: (key: number) => void;
  onRemove: (key: number) => unknown;
  onAsking?: (asking: boolean) => void;
}) {
  const counted = [...saved, ...items.filter(({ view }) => view.status !== "refused")];
  const photos = ofKind(counted, "photo").length;
  const videos = ofKind(counted, "video").length;
  return (
    <div data-upload-host="" className="flex flex-col gap-3">
      <p role="status" className="text-sm text-muted-foreground tabular-nums">
        {`Fotos: ${photos} de ${MAX_PHOTOS} · Vídeos: ${videos} de ${MAX_VIDEOS}`}
      </p>
      <FileInput
        multiple
        maxPhotos={MAX_PHOTOS}
        maxVideos={MAX_VIDEOS}
        existing={{ photos, videos }}
        onFiles={onFiles}
        messages={MESSAGES}
      />
      <p className="text-sm text-muted-foreground">{MEDIA_LIMITS}</p>
      <ul className="flex flex-col gap-2 empty:hidden">
        {items.map((item) => {
          const { key, kind, view } = item;
          const ready = kind && view.status === "waiting" ? waitingText?.[kind] : undefined;
          return (
            <UploadFileRow
              key={key}
              name={mediaName(item)}
              kindLabel={kind ? MEDIA_LABELS[kind] : UNKNOWN_LABEL}
              view={ready ? { ...view, message: ready } : view}
              onRetry={() => onRetry(key)}
              onRestart={() => onRetry(key)}
              onCancel={() => onRemove(key)}
              onRemove={() => onRemove(key)}
              onAsking={onAsking}
            >
              {kind === "photo" && item.reduced ? <ChosenPhoto file={item.file} /> : null}
            </UploadFileRow>
          );
        })}
      </ul>
    </div>
  );
}
