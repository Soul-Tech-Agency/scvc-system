"use client";

import { useQuery } from "@tanstack/react-query";
import { ImageOff, Play } from "lucide-react";
import { useEffect, useRef, useState, type RefObject } from "react";

import { useBlobUrl } from "@/components/shared/media-viewer";
import type { MediaKind } from "@/lib/media";
import { cn } from "@/lib/utils";

import { fetchPhoto } from "../api/attachments";
import { attachmentPreviewKey } from "../api/keys";

export function useAttachmentPreview(observationId: string, { id, kind }: { id: string; kind: MediaKind }) {
  const holder = useRef<HTMLSpanElement>(null);
  const [seen, setSeen] = useState(typeof IntersectionObserver === "undefined");
  useEffect(() => {
    const element = holder.current;
    if (seen || !element) return;
    const observer = new IntersectionObserver((entries) => {
      if (entries.some(({ isIntersecting }) => isIntersecting)) setSeen(true);
    });
    observer.observe(element);
    return () => observer.disconnect();
  }, [seen]);
  const preview = useQuery({
    queryKey: attachmentPreviewKey(observationId, id),
    queryFn: ({ signal }) => fetchPhoto(observationId, id, { preview: true, signal }),
    enabled: seen && kind === "photo",
    staleTime: Number.POSITIVE_INFINITY,
    gcTime: 0,
    retry: false,
  });
  return { holder, kind, url: useBlobUrl(preview.data), isFailed: preview.isError, retry: () => void preview.refetch() };
}

export function PreviewSquare({
  holder,
  kind,
  url,
  isFailed,
  className,
}: {
  holder: RefObject<HTMLSpanElement | null>;
  kind: MediaKind;
  url: string | null;
  isFailed: boolean;
  className: string;
}) {
  const isLoading = kind === "photo" && !url && !isFailed;
  return (
    <span
      ref={holder}
      className={cn(
        "flex items-center justify-center overflow-hidden rounded-md border bg-muted text-muted-foreground",
        isLoading && "animate-pulse",
        className,
      )}
    >
      {kind === "video" ? <Play aria-hidden="true" className="size-6" /> : null}
      {url ? <img src={url} alt="" className="size-full object-cover" /> : null}
      {isFailed ? <ImageOff aria-hidden="true" className="size-6" /> : null}
    </span>
  );
}

export function SmallPreview({
  observationId,
  attachment,
}: {
  observationId: string;
  attachment: { id: string; kind: MediaKind };
}) {
  const { holder, kind, url, isFailed } = useAttachmentPreview(observationId, attachment);
  return <PreviewSquare holder={holder} kind={kind} url={url} isFailed={isFailed} className="size-14 shrink-0" />;
}
