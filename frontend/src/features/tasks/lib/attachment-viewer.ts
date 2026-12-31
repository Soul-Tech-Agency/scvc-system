import type { MediaViewerItem } from "@/components/shared/media-viewer";
import { formatCalendarDate, formatDateTimeText } from "@/lib/formatters";

import { fetchPhoto, fetchVideo, type Attachment } from "../api/attachments";
import { ofKind } from "./chosen-media";
import { personName } from "./labels";

export function numberOf(attachment: Attachment, files: readonly Attachment[]): number {
  return ofKind(files, attachment.kind).indexOf(attachment) + 1;
}

export function viewerItems(
  observation: { id: string; date: string; sector?: string; point: string | null },
  files: readonly Attachment[],
): MediaViewerItem[] {
  const place = [formatCalendarDate(observation.date), observation.sector, observation.point].filter(Boolean).join(", ");
  return files.map((attachment): MediaViewerItem => {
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
      alt: `Foto ${numberOf(attachment, files)} de ${ofKind(files, "photo").length} da observação de ${place}`,
      load: (signal) => fetchPhoto(observation.id, attachment.id, { signal }),
      loadPreview: (signal) => fetchPhoto(observation.id, attachment.id, { preview: true, signal }),
    };
  });
}
