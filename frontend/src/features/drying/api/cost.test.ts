import { describe, expect, it } from "vitest";

import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";

import { aCategory } from "../test/factories";
import { CATEGORIES_PAGE_SIZE, fetchExpenseCategories } from "./cost";

describe("fetchExpenseCategories", () => {
  it("fetches every page of expense categories", async () => {
    const all = Array.from({ length: CATEGORIES_PAGE_SIZE + 5 }, (_, index) => aCategory({ id: `c${index}`, name: `Categoria ${index}` }));
    const pages: string[] = [];
    server.use(
      http.get("/categories", ({ request, response }) => {
        const query = new URL(request.url).searchParams;
        const page = Number(query.get("page"));
        pages.push(`${query.get("kind")}:${page}`);
        const data = all.slice((page - 1) * CATEGORIES_PAGE_SIZE, page * CATEGORIES_PAGE_SIZE);
        return response(200).json({ data, meta: { page, per_page: CATEGORIES_PAGE_SIZE, total: all.length } });
      }),
    );

    expect(await fetchExpenseCategories()).toEqual(all);
    expect(pages).toEqual(["expense:1", "expense:2"]);
  });
});
