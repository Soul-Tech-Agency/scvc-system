"use client";

import { useQueries } from "@tanstack/react-query";

import { isApiError } from "@/lib/api/api-error";

import { thumbnailQueryOptions, useImages, type ImagePurpose } from "../../api/images";
import type { EditorImage, EditorImages } from "../editor/prose-editor";

export function useEditorImages(used: readonly string[], messages: Readonly<Record<string, string>>, purpose: ImagePurpose = "image"): EditorImages {
  const ids = [...new Set(used)];
  const library = useImages(purpose, { enabled: ids.length > 0 });
  const thumbnails = useQueries({ queries: ids.map((id) => thumbnailQueryOptions(id)) });
  const images: Record<string, EditorImage> = {};
  ids.forEach((id, index) => {
    const { data, error } = thumbnails[index];
    images[id] = {
      name: library.data?.find((image) => image.id === id)?.name ?? null,
      blob: data ?? null,
      missing: isApiError(error) && error.status === 404,
      failed: error !== null,
      message: messages[id] ?? null,
    };
  });
  return images;
}
