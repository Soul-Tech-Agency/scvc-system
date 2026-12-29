import { screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import type { Membership } from "@/lib/permissions";
import { aCompany } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { renderInCompany } from "@/test/render";

import { NoticeBell } from "./notice-bell";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const OWNER: Membership = { role: "owner", permissions: [] };

function member(...permissions: string[]): Membership {
  return { role: "restricted", permissions };
}

function servePending(read: () => number) {
  const queries: URLSearchParams[] = [];
  server.use(
    http.get("/purchase-requests", ({ request, response }) => {
      queries.push(new URL(request.url).searchParams);
      return response(200).json({ data: [], meta: { page: 1, per_page: 1, total: read() } });
    }),
  );
  return queries;
}

function renderBell(membership: Membership, kind: "farm" | "grain_merchant" = "farm") {
  return renderInCompany(<NoticeBell kind={kind} membership={membership} />, { company: aCompany({ kind }) });
}

describe("the bought orders without an expense in the bell", () => {
  beforeEach(() => resetNavigation());

  it.each([
    ["the owner of a farm", OWNER, "farm"],
    ["the owner of a grain merchant", OWNER, "grain_merchant"],
    ["who records payables", member("purchase_request:read", "title:create"), "farm"],
    ["who records purchases of supplies", member("purchase_request:read", "input_purchase:create"), "farm"],
  ] as const)("shows one card, with the count and the way to the list, to %s", async (_who, membership, kind) => {
    const queries = servePending(() => 3);
    renderBell(membership, kind);

    await userEvent.click(await screen.findByRole("button", { name: "Avisos: 1" }));

    expect(
      screen.getByRole("link", { name: /^Compras: ?Falta lançar a despesa, 3\. ?3 pedidos comprados$/ }),
    ).toHaveAttribute("href", "/comercial/compras/pedidos?situacao=falta-lancar&periodo=todos");
    expect(queries[0].get("pending_expense")).toBe("true");
    expect(queries[0].get("per_page")).toBe("1");
  });

  it("writes one order in the singular", async () => {
    servePending(() => 1);
    renderBell(OWNER);

    await userEvent.click(await screen.findByRole("button", { name: "Avisos: 1" }));

    expect(screen.getByText("1 pedido comprado")).toBeInTheDocument();
  });

  it("leaves the bell when the expense of the last one is recorded", async () => {
    let total = 1;
    servePending(() => total);
    const { queryClient } = renderBell(OWNER);
    await screen.findByRole("button", { name: "Avisos: 1" });

    total = 0;
    await queryClient.invalidateQueries({ queryKey: ["procurement", "purchase-requests", "list"] });

    await waitFor(() => expect(screen.getByRole("button", { name: "Avisos" })).toBeInTheDocument());
  });

  it.each([
    ["cannot record an expense", member("purchase_request:read", "purchase_request:create")],
    ["cannot read the orders", member("title:create", "input_purchase:create")],
  ])("asks for nothing and shows nothing to who %s", async (_who, membership) => {
    const queries = servePending(() => 3);
    renderBell(membership);

    await userEvent.click(screen.getByRole("button", { name: "Avisos" }));

    expect(await screen.findByText("Nenhum aviso.")).toBeInTheDocument();
    expect(queries).toHaveLength(0);
  });
});
