import {
  keepPreviousData,
  useInfiniteQuery,
  useMutation,
  useQuery,
  useQueryClient,
  type QueryClient,
} from "@tanstack/react-query";

import { refreshPermissionsOnForbidden } from "@/lib/account/refresh-permissions";
import { api, dataOf } from "@/lib/api/client";
import { mayHaveBeenSaved, refuseUnexpectedRepeat, useRegisterKeys } from "@/lib/api/register-key";
import type { components } from "@/lib/api/schema";

import { CHANGE_RECORDS_KEY } from "./not-charged";
import { refreshAfterSettlement } from "./settlements";
import { encontroKeys, titleKeys, type EncontroListParams } from "./keys";

type Schemas = components["schemas"];

export type RegisterEncontroBody = Schemas["RegisterEncontroBody"];
export type EncontroCandidate = Schemas["EncontroCandidateData"];
export type TitleEncontro = Schemas["TitleEncontroData"];
export type ReverseEncontroBody = Schemas["ReverseOffsetBody"];

export const REGISTER_ENCONTRO_PATH = "/offsets";

const candidatesKey = (titleId: string, installmentNumber: number) =>
  [...titleKeys.all, "encontro-candidates", titleId, installmentNumber] as const;

function refreshAfterEncontro(queryClient: QueryClient) {
  return Promise.all([
    refreshAfterSettlement(queryClient),
    queryClient.invalidateQueries({ queryKey: encontroKeys.all }),
    queryClient.invalidateQueries({ queryKey: CHANGE_RECORDS_KEY }),
  ]);
}

export function useEncontroCandidates(titleId: string, installmentNumber: number) {
  return useInfiniteQuery({
    queryKey: candidatesKey(titleId, installmentNumber),
    queryFn: async ({ signal, pageParam }) =>
      dataOf(
        await api.GET("/titles/{id}/encontro-candidates", {
          params: { path: { id: titleId }, query: { page: pageParam, installment_number: installmentNumber } },
          signal,
        }),
      ),
    initialPageParam: 1,
    getNextPageParam: ({ meta }) => (meta.page * meta.per_page < meta.total ? meta.page + 1 : undefined),
    staleTime: 0,
    retry: false,
  });
}

export function useRegisterEncontro(titleId: string) {
  const queryClient = useQueryClient();
  const keyOf = useRegisterKeys(REGISTER_ENCONTRO_PATH);
  const mutation = useMutation({
    mutationFn: ({ answerLost, ...body }: RegisterEncontroBody & { answerLost?: boolean }) =>
      keyOf(titleId).send(async (key) => {
        const result = await api.POST(REGISTER_ENCONTRO_PATH, {
          params: { header: { "Idempotency-Key": key } },
          body,
        });
        dataOf(result);
        return refuseUnexpectedRepeat({ alreadySaved: result.response.status === 200 }, answerLost);
      }),
    onSuccess: () => refreshAfterEncontro(queryClient),
    onError: (error) => {
      if (mayHaveBeenSaved(error)) void refreshAfterEncontro(queryClient);
      return refreshPermissionsOnForbidden(queryClient, error);
    },
  });
  return { ...mutation, renew: () => keyOf(titleId).renew() };
}

export function useReverseEncontro() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: async ({ offsetId, ...body }: ReverseEncontroBody & { offsetId: string }) =>
      dataOf(await api.POST("/offsets/{id}/reverse", { params: { path: { id: offsetId } }, body })).data,
    onSuccess: () => refreshAfterEncontro(queryClient),
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
  });
}

export type EncontroRow = Schemas["EncontroListItemData"];

export async function fetchEncontrosCsv(params: EncontroListParams): Promise<Blob> {
  return dataOf(await api.GET("/offsets/export.csv", { params: { query: params }, parseAs: "blob" })) as unknown as Blob;
}

export function useEncontros(params: EncontroListParams) {
  return useQuery({
    queryKey: encontroKeys.list(params),
    queryFn: async ({ signal }) => dataOf(await api.GET("/offsets", { params: { query: params }, signal })),
    placeholderData: keepPreviousData,
  });
}

export function useEncontroAuthors() {
  return useQuery({
    queryKey: [...encontroKeys.all, "authors"],
    queryFn: async ({ signal }) => dataOf(await api.GET("/offsets/encontro-authors", { signal })).data,
  });
}
