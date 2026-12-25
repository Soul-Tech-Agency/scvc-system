import { QueryClient } from "@tanstack/react-query";
import { describe, expect, it } from "vitest";

import { ApiError } from "@/lib/api/api-error";
import { missingChoices } from "@/lib/missing-choices";

const ID = "01960000-0000-7000-8000-000000000001";
const OTHER = "01960000-0000-7000-8000-000000000002";

function clientWithError(status: number): Promise<QueryClient> {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return client
    .fetchQuery({
      queryKey: ["products", "detail", ID],
      queryFn: () => Promise.reject(new ApiError({ status, code: "x", message: "x" })),
    })
    .then(
      () => client,
      () => client,
    );
}

function clientWithList(key: unknown[], ids: string[], total = ids.length): QueryClient {
  const client = new QueryClient();
  client.setQueryData(key, { data: ids.map((id) => ({ id })), meta: { page: 1, per_page: 100, total } });
  return client;
}

describe("missingChoices", () => {
  it("finds the record the server no longer has", async () => {
    const client = await clientWithError(404);

    expect(missingChoices({ produto: ID, situacao: "open" }, client.getQueryCache().getAll())).toEqual(["produto"]);
  });

  it.each([403, 500])("keeps the choice when the server answers %i", async (status) => {
    const client = await clientWithError(status);

    expect(missingChoices({ produto: ID }, client.getQueryCache().getAll())).toEqual([]);
  });

  it("finds the choice that left a list read in full", () => {
    const client = clientWithList(["properties", "list", { per_page: 100 }], [OTHER]);

    expect(missingChoices({ propriedade: ID }, client.getQueryCache().getAll())).toEqual(["propriedade"]);
    expect(missingChoices({ propriedade: OTHER }, client.getQueryCache().getAll())).toEqual([]);
  });

  it("does not trust a searched list or one page of a longer list", () => {
    const searched = clientWithList(["properties", "list", { per_page: 100, search: "a" }], [OTHER]);
    const partial = clientWithList(["properties", "list", { per_page: 1 }], [OTHER], 2);

    expect(missingChoices({ propriedade: ID }, searched.getQueryCache().getAll())).toEqual([]);
    expect(missingChoices({ propriedade: ID }, partial.getQueryCache().getAll())).toEqual([]);
  });
});
