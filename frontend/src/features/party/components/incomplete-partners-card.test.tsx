import { screen, waitFor } from "@testing-library/react";
import { describe, expect, it } from "vitest";

import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { renderInCompany, restrictedTo } from "@/test/render";

import { IncompletePartnersCard } from "./incomplete-partners-card";

function serveCount(total: number | "error") {
  const queries: URLSearchParams[] = [];
  server.use(
    http.get("/partners", ({ request, response }) => {
      queries.push(new URL(request.url).searchParams);
      if (total === "error") return response(500).json({ error: { code: "internal", message: "Erro." } });
      return response(200).json({ data: [], meta: { page: 1, per_page: 1, total } });
    }),
  );
  return queries;
}

describe("IncompletePartnersCard", () => {
  it("counts through incomplete=true&per_page=1 and links to the filtered list", async () => {
    const queries = serveCount(3);
    renderInCompany(<IncompletePartnersCard />);
    expect(await screen.findByText("3 parceiros com cadastro incompleto")).toBeVisible();
    expect(screen.getByRole("heading", { name: "Cadastros incompletos" })).toBeVisible();
    expect(screen.getByRole("link", { name: "Ver parceiros" })).toHaveAttribute(
      "href",
      "/parceiros?incompletos=sim",
    );
    expect(queries[0]?.get("incomplete")).toBe("true");
    expect(queries[0]?.get("per_page")).toBe("1");
  });

  it("uses the singular for one", async () => {
    serveCount(1);
    renderInCompany(<IncompletePartnersCard />);
    expect(await screen.findByText("1 parceiro com cadastro incompleto")).toBeVisible();
  });

  it("shows nothing with zero", async () => {
    const queries = serveCount(0);
    const { container } = renderInCompany(<IncompletePartnersCard />);
    await waitFor(() => expect(queries).toHaveLength(1));
    await waitFor(() => expect(container).toBeEmptyDOMElement());
  });

  it("shows nothing on error", async () => {
    const queries = serveCount("error");
    const { container } = renderInCompany(<IncompletePartnersCard />);
    await waitFor(() => expect(queries.length).toBeGreaterThan(0));
    expect(screen.queryByRole("heading")).toBeNull();
    expect(container.querySelector("section")).toBeNull();
  });

  it("does not ask without partner:read", () => {
    const queries = serveCount(5);
    renderInCompany(<IncompletePartnersCard />, { membership: restrictedTo("contract:read") });
    expect(screen.queryByRole("heading")).toBeNull();
    expect(queries).toHaveLength(0);
  });
});
