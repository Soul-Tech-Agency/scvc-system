import { dataOf } from "@/lib/api/client";
import { pendingApi, type MemberNameData, type MemberNameListBody } from "@/lib/api/pending";

import { companyHeader, scopeKey, type RecordScope, type RequestScope } from "./scope";

export type MemberName = MemberNameData;
export type MemberNamePage = MemberNameListBody;
export type MemberNameListParams = { page?: number; per_page?: number; search?: string };

export const memberNameKeys = {
  all: ["member-names"] as const,
  lists: () => [...memberNameKeys.all, "list"] as const,
  list: (params: MemberNameListParams, scope?: RecordScope) =>
    [...memberNameKeys.lists(), { ...params, ...scopeKey(scope) }] as const,
};

export async function fetchMemberNames(
  params: MemberNameListParams,
  { signal, ...scope }: RequestScope = {},
): Promise<MemberNamePage> {
  const result = await pendingApi.GET("/member-names", {
    params: { query: params, header: companyHeader(scope) },
    signal,
  });
  return dataOf(result);
}
