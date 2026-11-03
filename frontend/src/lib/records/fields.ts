import { queryOptions } from "@tanstack/react-query";

import { api, dataOf } from "@/lib/api/client";
import type { components, operations } from "@/lib/api/schema";

export type Field = components["schemas"]["FieldData"];
export type Property = components["schemas"]["PropertyData"];
export type FieldListParams = NonNullable<operations["farming_field_list"]["parameters"]["query"]>;
export type PropertyListParams = NonNullable<operations["farming_property_list"]["parameters"]["query"]>;

export const FILTER_PAGE_SIZE = 100;

export const fieldKeys = {
  all: ["fields"] as const,
  lists: () => [...fieldKeys.all, "list"] as const,
  list: (params: FieldListParams) => [...fieldKeys.lists(), params] as const,
  options: () => [...fieldKeys.all, "options"] as const,
  detail: (id: string) => [...fieldKeys.all, "detail", id] as const,
};

export const propertyKeys = {
  all: ["properties"] as const,
  lists: () => [...propertyKeys.all, "list"] as const,
  list: (params: PropertyListParams) => [...propertyKeys.lists(), params] as const,
  options: () => [...propertyKeys.all, "options"] as const,
};

export function fieldOptionsQueryOptions() {
  return queryOptions({
    queryKey: fieldKeys.options(),
    queryFn: async ({ signal }) =>
      dataOf(await api.GET("/fields", { params: { query: { per_page: FILTER_PAGE_SIZE } }, signal })),
  });
}
