import { queryOptions, useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import createClient from "openapi-fetch";

import { apiMiddleware, API_BASE_URL, COMPANY_HEADER, dataOf } from "@/lib/api/client";

export type ApprovalState = "awaiting" | "approved" | "refused" | "expired" | "used";

export type Approval = {
  id: string;
  company_name: string;
  client_name: string;
  created_at: string;
  expires_at: string;
  state: ApprovalState;
  summary: string[][];
};

export type Decision = { id: string; state: ApprovalState };

type Envelope<T> = { data: T };

type ApprovalPaths = {
  "/assistant/confirmations/{id}": {
    get: {
      parameters: { path: { id: string } };
      responses: { 200: { content: { "application/json": Envelope<Approval> } } };
    };
  };
  "/assistant/confirmations/{id}/approve": {
    post: {
      parameters: { path: { id: string } };
      responses: { 200: { content: { "application/json": Envelope<Decision> } } };
    };
  };
  "/assistant/confirmations/{id}/refuse": {
    post: {
      parameters: { path: { id: string } };
      responses: { 200: { content: { "application/json": Envelope<Decision> } } };
    };
  };
};

const client = createClient<ApprovalPaths>({ baseUrl: API_BASE_URL, credentials: "include" });
client.use(apiMiddleware);
client.use({
  onRequest({ request }) {
    request.headers.delete(COMPANY_HEADER);
    return request;
  },
});

export const approvalKeys = {
  detail: (id: string) => ["assistant-approval", id] as const,
};

export const NOT_AWAITING_CODE = "confirmation_not_awaiting";

export async function fetchApproval(id: string, signal?: AbortSignal): Promise<Approval> {
  const result = await client.GET("/assistant/confirmations/{id}", {
    params: { path: { id } },
    signal,
  });
  return dataOf(result).data;
}

export async function approveConfirmation(id: string): Promise<void> {
  await client.POST("/assistant/confirmations/{id}/approve", { params: { path: { id } } });
}

export async function refuseConfirmation(id: string): Promise<void> {
  await client.POST("/assistant/confirmations/{id}/refuse", { params: { path: { id } } });
}

export function approvalQueryOptions(id: string) {
  return queryOptions({
    queryKey: approvalKeys.detail(id),
    queryFn: ({ signal }) => fetchApproval(id, signal),
    staleTime: 0,
    retry: false,
  });
}

export function useApproval(id: string) {
  return useQuery(approvalQueryOptions(id));
}

export function useDecideApproval(id: string) {
  const queryClient = useQueryClient();
  const refresh = () => queryClient.invalidateQueries({ queryKey: approvalKeys.detail(id) });
  const approve = useMutation({ mutationFn: () => approveConfirmation(id) });
  const refuse = useMutation({ mutationFn: () => refuseConfirmation(id) });
  return { approve, refuse, refresh };
}
