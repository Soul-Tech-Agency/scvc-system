import {
  keepPreviousData,
  useMutation,
  useQuery,
  useQueryClient,
  type QueryClient,
} from "@tanstack/react-query";

import { refreshPermissionsOnForbidden } from "@/lib/account/refresh-permissions";
import { API_BASE_URL, createApiClient, dataOf } from "@/lib/api/client";

import { createDocument } from "../documents/api/documents";
import { documentKeys } from "../documents/api/keys";
import type {
  Encontro,
  EncontroAuthor,
  EncontroCandidate,
  EncontroCreate,
  EncontroListPage,
  EncontroListParams,
  EncontroPaths,
  EncontroReviewItem,
  ReverseEncontroBody,
  ReviewCheckBody,
  ReviewStatusFilter,
  SettlementEncontroOffset,
  TitleEncontroFields,
} from "./encontro-paths";
import { encontroKeys } from "./keys";
import { CHANGE_RECORDS_KEY } from "./not-charged";
import { refreshAfterSettlement, type Settlement } from "./settlements";
import type { TitleDetail } from "./titles";

export type * from "./encontro-paths";

const encontroApi = createApiClient<EncontroPaths>(API_BASE_URL);

export async function fetchEncontroCandidates(titleId: string, signal?: AbortSignal): Promise<EncontroCandidate[]> {
  return dataOf(
    await encontroApi.GET("/titles/{id}/encontro-candidates", { params: { path: { id: titleId } }, signal }),
  ).data;
}

export async function registerEncontro(body: EncontroCreate): Promise<Encontro> {
  return dataOf(await encontroApi.POST("/offsets", { body })).data;
}

export async function reverseEncontro(offsetId: string, body: ReverseEncontroBody): Promise<TitleDetail> {
  return dataOf(await encontroApi.POST("/offsets/{id}/reverse", { params: { path: { id: offsetId } }, body })).data;
}

export async function fetchEncontros(params: EncontroListParams, signal?: AbortSignal): Promise<EncontroListPage> {
  return dataOf(await encontroApi.GET("/offsets", { params: { query: params }, signal }));
}

export async function fetchEncontrosCsv(params: Omit<EncontroListParams, "page" | "per_page">): Promise<Blob> {
  return dataOf(await encontroApi.GET("/offsets/export.csv", { params: { query: params }, parseAs: "blob" }));
}

export async function fetchEncontroAuthors(signal?: AbortSignal): Promise<EncontroAuthor[]> {
  return dataOf(await encontroApi.GET("/offsets/encontro-authors", { signal })).data;
}

export async function fetchEncontroReviews(
  status: ReviewStatusFilter,
  signal?: AbortSignal,
): Promise<EncontroReviewItem[]> {
  return dataOf(await encontroApi.GET("/offsets/encontro-reviews", { params: { query: { status } }, signal })).data;
}

export async function checkEncontroReview(body: ReviewCheckBody): Promise<void> {
  await encontroApi.POST("/offsets/encontro-reviews/checks", { body, parseAs: "text" });
}

export async function uploadAgreement(
  settlementIds: readonly string[],
  file: File,
  idempotencyKey: string,
  { signal, capturedAt = null }: { signal?: AbortSignal; capturedAt?: string | null } = {},
) {
  return createDocument(
    {
      type: "contrato",
      fields: {},
      links: settlementIds.map((id) => ({ target: "settlement" as const, id })),
      file,
      capturedAt,
      idempotencyKey,
    },
    { signal },
  );
}

export function refreshAfterEncontro(queryClient: QueryClient) {
  return Promise.all([
    refreshAfterSettlement(queryClient),
    queryClient.invalidateQueries({ queryKey: encontroKeys.all }),
    queryClient.invalidateQueries({ queryKey: documentKeys.all }),
    queryClient.invalidateQueries({ queryKey: CHANGE_RECORDS_KEY }),
  ]);
}

export function useEncontroCandidates(titleId: string, { enabled = true }: { enabled?: boolean } = {}) {
  return useQuery({
    queryKey: encontroKeys.candidates(titleId),
    queryFn: ({ signal }) => fetchEncontroCandidates(titleId, signal),
    enabled,
    staleTime: 0,
    retry: false,
  });
}

export function useRegisterEncontro() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: registerEncontro,
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
  });
}

export function useReverseEncontro() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: ({ offsetId, ...body }: ReverseEncontroBody & { offsetId: string }) => reverseEncontro(offsetId, body),
    onSuccess: () => refreshAfterEncontro(queryClient),
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
  });
}

export function useEncontros(params: EncontroListParams, { enabled = true }: { enabled?: boolean } = {}) {
  return useQuery({
    queryKey: encontroKeys.list(params),
    queryFn: ({ signal }) => fetchEncontros(params, signal),
    placeholderData: keepPreviousData,
    enabled,
  });
}

export function useEncontroAuthors({ enabled = true }: { enabled?: boolean } = {}) {
  return useQuery({
    queryKey: encontroKeys.authors(),
    queryFn: ({ signal }) => fetchEncontroAuthors(signal),
    enabled,
  });
}

export function useEncontroReviews(status: ReviewStatusFilter, { enabled = true }: { enabled?: boolean } = {}) {
  return useQuery({
    queryKey: encontroKeys.reviews(status),
    queryFn: ({ signal }) => fetchEncontroReviews(status, signal),
    enabled,
  });
}

export function useCheckEncontroReview() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: checkEncontroReview,
    onSettled: () =>
      Promise.all([
        queryClient.invalidateQueries({ queryKey: encontroKeys.all }),
        queryClient.invalidateQueries({ queryKey: CHANGE_RECORDS_KEY }),
      ]),
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
  });
}

export type EncontroSettlement = Omit<Settlement, "offset"> & { offset: SettlementEncontroOffset | null };

export type EncontroTitle = Omit<TitleDetail, "settlements"> &
  TitleEncontroFields & { settlements: (TitleDetail["settlements"][number] & EncontroSettlement)[] };

export function encontroOffsetOf(settlement: { kind: string; offset: unknown }): SettlementEncontroOffset | null {
  if (settlement.kind !== "offset" || settlement.offset === null || typeof settlement.offset !== "object") return null;
  const offset = settlement.offset as SettlementEncontroOffset;
  return offset.purpose === "encontro" ? offset : null;
}

export function isEncontroSettlement(settlement: { kind: string; offset: unknown }): boolean {
  return encontroOffsetOf(settlement) !== null;
}

export function isLiveEncontro(settlement: { kind: string; offset: unknown; deleted_at: string | null }): boolean {
  const offset = encontroOffsetOf(settlement);
  return offset !== null && !offset.reversed && settlement.deleted_at === null;
}

type AmountSettlement = { kind: string; offset: unknown; deleted_at: string | null; amount: number; installment_number: number };

export function liveEncontroAmount(settlements: readonly AmountSettlement[], installment?: number): number {
  return settlements
    .filter((settlement) => isLiveEncontro(settlement))
    .filter((settlement) => installment === undefined || settlement.installment_number === installment)
    .reduce((sum, settlement) => sum + settlement.amount, 0);
}

const EXCLUDED_ORIGINS = ["employee_payment", "monthly_withholding", "intercompany_receivable", "intercompany_payable"];

export function canOfferEncontro(
  title: Pick<TitleDetail, "open_amount" | "origin" | "partner_id" | "partner_name"> & {
    payroll?: boolean;
  } & Pick<TitleEncontroFields, "can_encontro">,
  { canCreate, isOwner }: { canCreate: boolean; isOwner: boolean },
): boolean {
  if (!isOwner && !canCreate) return false;
  if (title.can_encontro !== undefined) return title.can_encontro;
  return (
    title.open_amount > 0 &&
    title.partner_id !== null &&
    title.partner_name !== null &&
    title.payroll !== true &&
    !EXCLUDED_ORIGINS.includes(title.origin)
  );
}
