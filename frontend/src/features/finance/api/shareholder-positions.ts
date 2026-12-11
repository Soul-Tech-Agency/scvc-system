import { queryOptions, useMutation, useQuery, useQueryClient, type QueryClient } from "@tanstack/react-query";

import { useActiveCompany, useCan, useIsOwner } from "@/lib/account/active-company-context";
import { refreshPermissionsOnForbidden } from "@/lib/account/refresh-permissions";
import { API_BASE_URL, createApiClient, dataOf } from "@/lib/api/client";
import { SHAREHOLDER_ACCOUNT_POST, SHAREHOLDER_ACCOUNT_READ } from "@/lib/permissions";

import { FINANCE_SCOPE, titleKeys } from "./keys";
import type { components, paths } from "./shareholder-schema";
import type { TitleWithPaymentAccount } from "./titles";

type Schemas = components["schemas"];

export type ShareholderPositionSummary = Schemas["ShareholderPositionSummary"];
export type ShareholderPosition = Schemas["ShareholderPosition"];
export type ShareholderPayableLine = Schemas["PayableLine"];
export type ShareholderTitleLine = Schemas["TitleLine"];
export type ShareholderPaidBillLine = Schemas["PaidBillLine"];
export type ShareholderGrainDebtLine = Schemas["GrainDebtLine"];
export type ShareholderNotChargedLine = Schemas["NotChargedLine"];
export type ReferencePriceInput = Schemas["ReferencePriceInput"];
export type ReferencePrice = Schemas["ReferencePrice"];
export type BillMarkInput = Schemas["BillMarkInput"];
export type BillMark = Schemas["BillMark"];
export type TitleShareholderMark = NonNullable<Schemas["TitleShareholderMark"]>;

export const shareholderApi = createApiClient<paths>(API_BASE_URL);

export const shareholderKeys = {
  all: [FINANCE_SCOPE, "shareholder-positions"] as const,
  list: () => [...shareholderKeys.all, "list"] as const,
  detail: (partnerId: string) => [...shareholderKeys.all, "detail", partnerId] as const,
};

export async function fetchShareholderPositions(signal?: AbortSignal): Promise<ShareholderPositionSummary[]> {
  return dataOf(await shareholderApi.GET("/shareholder-positions", { signal })).data;
}

export async function fetchShareholderPosition(partnerId: string, signal?: AbortSignal): Promise<ShareholderPosition> {
  return dataOf(
    await shareholderApi.GET("/shareholder-positions/{partner_id}", {
      params: { path: { partner_id: partnerId } },
      signal,
    }),
  ).data;
}

export async function setReferencePrice(body: ReferencePriceInput): Promise<ReferencePrice> {
  return dataOf(await shareholderApi.POST("/shareholder-reference-prices", { body })).data;
}

export async function markBill(body: BillMarkInput): Promise<BillMark> {
  return dataOf(await shareholderApi.POST("/shareholder-bill-marks", { body })).data;
}

export async function unmarkBill(id: string, reason: string): Promise<BillMark> {
  return dataOf(
    await shareholderApi.POST("/shareholder-bill-marks/{id}/unmark", {
      params: { path: { id } },
      body: { reason },
    }),
  ).data;
}

export function shareholderPositionsQueryOptions() {
  return queryOptions({
    queryKey: shareholderKeys.list(),
    queryFn: ({ signal }) => fetchShareholderPositions(signal),
  });
}

export function shareholderPositionQueryOptions(partnerId: string) {
  return queryOptions({
    queryKey: shareholderKeys.detail(partnerId),
    queryFn: ({ signal }) => fetchShareholderPosition(partnerId, signal),
  });
}

export function useShareholderPositions({ enabled = true }: { enabled?: boolean } = {}) {
  return useQuery({ ...shareholderPositionsQueryOptions(), enabled });
}

export function useShareholderPosition(partnerId: string, { enabled = true }: { enabled?: boolean } = {}) {
  return useQuery({ ...shareholderPositionQueryOptions(partnerId), enabled });
}

function refreshAfterWrite(queryClient: QueryClient, titleId?: string) {
  return Promise.all([
    queryClient.invalidateQueries({ queryKey: shareholderKeys.all }),
    titleId ? queryClient.invalidateQueries({ queryKey: titleKeys.detail(titleId) }) : null,
  ]);
}

export function useSetReferencePrice() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: setReferencePrice,
    onSuccess: () => refreshAfterWrite(queryClient),
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
  });
}

export function useMarkBill() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: markBill,
    onSuccess: (mark) => refreshAfterWrite(queryClient, mark.title_id),
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
  });
}

export function useUnmarkBill() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: ({ id, reason }: { id: string; reason: string; titleId: string }) => unmarkBill(id, reason),
    onSuccess: (_mark, { titleId }) => refreshAfterWrite(queryClient, titleId),
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
  });
}

export function shareholderMarkOf(title: TitleWithPaymentAccount): TitleShareholderMark | null {
  const candidate: unknown = (title as { shareholder_mark?: unknown }).shareholder_mark;
  if (typeof candidate !== "object" || candidate === null) return null;
  return candidate as TitleShareholderMark;
}

export function useShareholderAccess() {
  const isOwner = useIsOwner();
  const isGrainMerchant = useActiveCompany()?.company.kind === "grain_merchant";
  const canRead = useCan(SHAREHOLDER_ACCOUNT_READ);
  const canPost = useCan(SHAREHOLDER_ACCOUNT_POST);
  const canReadTitles = useCan("title:read");
  return {
    isGrainMerchant,
    isOwner,
    canRead,
    canMark: isOwner || (canRead && canPost && canReadTitles),
    canSetPrice: isOwner,
    canReadTitles,
  };
}
