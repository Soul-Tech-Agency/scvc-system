import { useQuery } from "@tanstack/react-query";

import { api, dataOf } from "@/lib/api/client";

import { weighingKeys } from "./keys";

export function useRefusedBill(id: string | null, { enabled }: { enabled: boolean }) {
  return useQuery({
    queryKey: [...weighingKeys.all, "refused-bill", id],
    queryFn: async ({ signal }) => {
      const result = await api.GET("/titles/{id}", { params: { path: { id: id ?? "" } }, signal });
      return dataOf(result).data;
    },
    enabled: enabled && id !== null,
  });
}
