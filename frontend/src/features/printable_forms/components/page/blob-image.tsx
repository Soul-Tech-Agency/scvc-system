"use client";

import { useBlobUrl } from "@/components/shared/media-viewer";

export function BlobImage({ blob, alt, className }: { blob: Blob | undefined; alt: string; className?: string }) {
  const url = useBlobUrl(blob);
  return url ? <img src={url} alt={alt} className={className} /> : null;
}
