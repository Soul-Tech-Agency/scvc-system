import { useEffect, useEffectEvent } from "react";

import { HeicLoadError } from "@/lib/heic";
import {
  MEDIA_MESSAGES,
  mediaKind,
  mediaProblem,
  reducePhoto,
  reducedPhotoProblem,
  type MediaKind,
} from "@/lib/media";
import { failedView, plainView, type UploadView } from "@/lib/upload-view";
import { withoutPlace } from "@/lib/video-place";

export type ChosenMedia = {
  key: number;
  kind: MediaKind | null;
  number: number;
  file: File;
  reduced: boolean;
  view: UploadView;
};

export const MEDIA_LABELS: Record<MediaKind, string> = { photo: "Foto", video: "Vídeo" };
export const UNKNOWN_LABEL = "Arquivo";

let lastKey = 0;

export function ofKind<T extends { kind: MediaKind | null }>(files: readonly T[], kind: MediaKind | null): T[] {
  return files.filter((file) => file.kind === kind);
}

export function mediaName({ kind, number }: Pick<ChosenMedia, "kind" | "number">): string {
  return `${kind ? MEDIA_LABELS[kind] : UNKNOWN_LABEL} ${number}`;
}

export function chosenMedia(
  files: readonly File[],
  listed: readonly ChosenMedia[],
  saved: readonly { kind: MediaKind }[] = [],
): ChosenMedia[] {
  const added: ChosenMedia[] = [];
  for (const file of files) {
    const kind = mediaKind(file);
    const problem = mediaProblem(file);
    const taken = ofKind([...listed, ...added], kind).map(({ number }) => number);
    added.push({
      key: (lastKey += 1),
      kind,
      number: 1 + Math.max(ofKind(saved, kind).length, ...taken),
      file,
      reduced: false,
      view: plainView(problem ? "refused" : "preparing", file.size, problem),
    });
  }
  return added;
}

export async function reducedMedia(media: ChosenMedia, signal: AbortSignal): Promise<ChosenMedia> {
  const { size } = media.file;
  const isVideo = media.kind === "video";
  try {
    const file = isVideo ? await withoutPlace(media.file) : await reducePhoto(media.file, signal);
    const problem = isVideo ? null : reducedPhotoProblem(file);
    if (problem) return { ...media, view: plainView("refused", size, problem) };
    return { ...media, file, reduced: true, view: plainView("waiting", file.size) };
  } catch (error) {
    const view =
      error instanceof HeicLoadError
        ? failedView(size, error.message, true)
        : plainView("refused", size, isVideo ? MEDIA_MESSAGES.unreadableVideo : MEDIA_MESSAGES.unreadablePhoto);
    return { ...media, view };
  }
}

export function useReducedPhotos(files: readonly ChosenMedia[], onReduced: (photo: ChosenMedia) => void): void {
  const next = files.find(({ view }) => view.status === "preparing");
  const key = next?.key;
  const reduce = useEffectEvent(async (signal: AbortSignal) => {
    if (!next) return;
    const photo = await reducedMedia(next, signal);
    if (!signal.aborted) onReduced(photo);
  });
  useEffect(() => {
    if (key === undefined) return;
    const controller = new AbortController();
    void reduce(controller.signal);
    return () => controller.abort();
  }, [key]);
}
