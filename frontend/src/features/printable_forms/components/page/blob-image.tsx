"use client";

import type { SyntheticEvent } from "react";

import { useBlobUrl } from "@/components/shared/media-viewer";

export function BlobImage({ blob, alt, className }: { blob: Blob | undefined; alt: string; className?: string }) {
  const url = useBlobUrl(blob);
  const keepRatio = ({ currentTarget: image }: SyntheticEvent<HTMLImageElement>) =>
    image.style.setProperty("--logo-ratio", String(image.naturalWidth / image.naturalHeight));
  return url ? <img src={url} alt={alt} className={className} onLoad={keepRatio} /> : null;
}
