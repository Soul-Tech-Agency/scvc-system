import { queryOptions, useMutation, useQuery, useQueryClient, type QueryClient } from "@tanstack/react-query";

import { useActiveCompany, useCan, useIsOwner } from "@/lib/account/active-company-context";
import { refreshPermissionsOnForbidden } from "@/lib/account/refresh-permissions";
import { api, companyHeaders, dataOf } from "@/lib/api/client";
import { mayHaveBeenSaved, refuseUnexpectedRepeat, useRegisterKeys } from "@/lib/api/register-key";
import type { components } from "@/lib/api/schema";
import { SHAREHOLDER_ACCOUNT_POST, SHAREHOLDER_ACCOUNT_READ } from "@/lib/permissions";
import { fetchShareholderPositions, shareholderListKey } from "@/lib/records/shareholders";

import { FINANCE_SCOPE, titleKeys } from "./keys";
import type { TitleWithPaymentAccount } from "./titles";

export const REFERENCE_PRICE_PATH = "/shareholder-reference-prices";

type Schemas = components["schemas"];

export type ShareholderPositionSummary = Schemas["ShareholderPositionSummary"];
export type ShareholderPosition = Schemas["ShareholderPosition"];
export type ShareholderPayableLine = Schemas["PayableLine"];
export type ShareholderTitleLine = Schemas["TitleLine"];
export type ShareholderPaidBillLine = Schemas["PaidBillLine"];
export type ShareholderAdvanceLine = Schemas["ShareholderAdvanceLine"];
export type ShareholderReturns = Schemas["PositionReturns"];
export type ShareholderGrainDebtLine = Schemas["GrainDebtLine"];
export type ShareholderFarmDebtLine = Schemas["FarmDebtLine"];
export type ShareholderNotChargedLine = Schemas["NotChargedLine"];
export type ReferencePriceInput = Schemas["ReferencePriceInput"];
export type ReferencePrice = Schemas["ReferencePrice"];
export type BillMarkInput = Schemas["BillMarkInput"];
export type BillMark = Schemas["BillMark"];
export type TitleShareholderMark = Schemas["TitleShareholderMark"];
export type ShareholderFarm = Schemas["ShareholderFarm"];
export type ShareholderFarmInput = Schemas["ShareholderFarmInput"];

export const shareholderKeys = {
  all: [FINANCE_SCOPE, "shareholder-positions"] as const,
  list: () => shareholderListKey,
  detail: (partnerId: string) => [...shareholderKeys.all, "detail", partnerId] as const,
  farms: () => [...shareholderKeys.all, "farms"] as const,
};

export { fetchShareholderPositions };

export async function fetchShareholderPosition(partnerId: string, signal?: AbortSignal): Promise<ShareholderPosition> {
  return dataOf(
    await api.GET("/shareholder-positions/{partner_id}", {
      params: { path: { partner_id: partnerId } },
      signal,
    }),
  ).data;
}

export async function setReferencePrice(body: ReferencePriceInput, key: string, companyId?: string) {
  const result = await api.POST(REFERENCE_PRICE_PATH, {
    body,
    params: { header: { "Idempotency-Key": key } },
    headers: companyHeaders(companyId),
  });
  return { price: dataOf(result).data, alreadySaved: result.response.status === 200 };
}

export function referencePriceForm(partnerId: string, productId: string): string {
  return `${partnerId}:${productId}`;
}

export async function markBill(body: BillMarkInput): Promise<BillMark> {
  return dataOf(await api.POST("/shareholder-bill-marks", { body })).data;
}

export async function unmarkBill(id: string, reason: string): Promise<BillMark> {
  return dataOf(
    await api.POST("/shareholder-bill-marks/{id}/unmark", {
      params: { path: { id } },
      body: { reason },
    }),
  ).data;
}

export async function fetchShareholderFarms(signal?: AbortSignal): Promise<ShareholderFarm[]> {
  return dataOf(await api.GET("/shareholder-farms", { signal })).data;
}

export async function setShareholderFarm(body: ShareholderFarmInput): Promise<ShareholderFarm> {
  return dataOf(await api.PUT("/shareholder-farms", { body })).data;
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

export function useShareholderFarms() {
  return useQuery({ queryKey: shareholderKeys.farms(), queryFn: ({ signal }) => fetchShareholderFarms(signal) });
}

function refreshAfterWrite(queryClient: QueryClient, titleId?: string) {
  return Promise.all([
    queryClient.invalidateQueries({ queryKey: shareholderKeys.all }),
    titleId ? queryClient.invalidateQueries({ queryKey: titleKeys.detail(titleId) }) : null,
  ]);
}

export function useSetReferencePrice() {
  const queryClient = useQueryClient();
  const keyOf = useRegisterKeys(REFERENCE_PRICE_PATH);
  return useMutation({
    mutationFn: ({ answerLost, ...body }: ReferencePriceInput & { answerLost?: boolean }) => {
      const { companyId, send } = keyOf(referencePriceForm(body.partner_id, body.product_id));
      return send(async (key) => refuseUnexpectedRepeat(await setReferencePrice(body, key, companyId), answerLost));
    },
    onSuccess: () => refreshAfterWrite(queryClient),
    onError: (error) => {
      if (mayHaveBeenSaved(error)) void refreshAfterWrite(queryClient);
      return refreshPermissionsOnForbidden(queryClient, error);
    },
  });
}

export function useSetShareholderFarm() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: setShareholderFarm,
    onSuccess: (saved) => {
      queryClient.setQueryData<ShareholderFarm[]>(shareholderKeys.farms(), (farms) =>
        farms?.map((farm) => (farm.farm_company_id === saved.farm_company_id ? saved : farm)),
      );
    },
    onError: (error) => refreshPermissionsOnForbidden(queryClient, error),
    onSettled: () => refreshAfterWrite(queryClient),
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
  return title.shareholder_mark ?? null;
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
