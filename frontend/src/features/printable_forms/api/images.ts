import { queryOptions, useMutation, useQuery, useQueryClient, type QueryClient } from "@tanstack/react-query";

import { isApiError } from "@/lib/api/api-error";
import { dataOf } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import { uploadWithProgress, type UploadProgress } from "@/lib/api/upload";

import { formsApi, page } from "./client";
import { formsKeys } from "./keys";

export type TemplateImage = components["schemas"]["TemplateImageData"];
export type ImagePurpose = TemplateImage["purpose"];
type TemplateImageBody = components["schemas"]["TemplateImageBody"];

export type SentImage = { file: File; name: string; signal: AbortSignal; onProgress: (progress: UploadProgress) => void };

const PER_PAGE = 100;

export async function fetchImages(purpose: ImagePurpose, signal?: AbortSignal): Promise<TemplateImage[]> {
  const images: TemplateImage[] = [];
  for (let number = 1; ; number += 1) {
    const { items, total } = page<TemplateImage>(
      await formsApi.GET("/printable-forms/images", { params: { query: { purpose, page: number, per_page: PER_PAGE } }, signal }),
    );
    images.push(...items);
    if (items.length === 0 || images.length >= total) return images;
  }
}

export function useImages(purpose: ImagePurpose, { enabled = true }: { enabled?: boolean } = {}) {
  return useQuery({ queryKey: formsKeys.imageList(purpose), queryFn: ({ signal }) => fetchImages(purpose, signal), enabled });
}

export function thumbnailQueryOptions(id: string) {
  return queryOptions({
    queryKey: formsKeys.imageThumbnail(id),
    queryFn: async ({ signal }): Promise<Blob> =>
      dataOf(await formsApi.GET("/printable-forms/images/{id}/thumbnail", { params: { path: { id } }, parseAs: "blob", signal })),
    staleTime: Infinity,
  });
}

function refreshImages(queryClient: QueryClient) {
  return queryClient.invalidateQueries({ queryKey: formsKeys.imageLists() });
}

export function useSendImage(purpose: ImagePurpose, companyId?: string) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: async ({ file, name, signal, onProgress }: SentImage) => {
      const body = await uploadWithProgress<TemplateImageBody>("/printable-forms/images", file, {
        parts: [
          ["name", name],
          ["purpose", purpose],
        ],
        signal,
        onProgress,
        companyId,
      });
      return body.data;
    },
    onSuccess: (image) => {
      if (companyId) return;
      queryClient.setQueryData<TemplateImage[]>(formsKeys.imageList(purpose), (images) => images && [image, ...images.filter(({ id }) => id !== image.id)]);
      void refreshImages(queryClient);
    },
  });
}

export function useDeleteImage() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: async (id: string) => {
      await formsApi.DELETE("/printable-forms/images/{id}", { params: { path: { id } } });
    },
    onSettled: (_data, error, id) => {
      if (!error || (isApiError(error) && error.status === 404)) queryClient.removeQueries({ queryKey: formsKeys.imageThumbnail(id) });
      return refreshImages(queryClient);
    },
  });
}
