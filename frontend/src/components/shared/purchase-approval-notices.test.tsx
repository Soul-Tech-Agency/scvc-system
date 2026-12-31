import { act, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { toast } from "sonner";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { Toaster } from "@/components/ui/sonner";
import type { PurchaseRequestListItem } from "@/features/procurement/api/purchase-requests";
import { ANA_ID, ME_ID, aChoice, aListItem, anApproval } from "@/features/procurement/test/factories";
import { serveSettings } from "@/features/procurement/test/helpers";
import { GATHER_MS, forgetNoticeSounds } from "@/lib/notice-sound";
import type { Membership } from "@/lib/permissions";
import { PURCHASE_APPROVALS_KEY } from "@/lib/records/purchase-approvals";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { renderInCompany } from "@/test/render";

import { NoticeBell } from "./notice-bell";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const OWNER: Membership = { role: "owner", permissions: [] };

const WAITING = "Pedido espera aprovação";
const APPROVED = "Pedido aprovado, já pode comprar";
const REJECTED = "Pedido não aprovado, escolha outra loja";

const waiting = aListItem({ status: "awaiting_approval", choice: aChoice() });
const approved = aListItem({
  id: "request-13",
  number: "013/2026",
  status: "approved",
  choice: aChoice(),
  approval: anApproval({ decided_by: ANA_ID }),
});
const rejected = aListItem({
  id: "request-14",
  number: "014/2026",
  status: "rejected",
  choice: aChoice(),
  approval: anApproval({ decision: "rejected", decided_by: ANA_ID }),
});

function member(...permissions: string[]): Membership {
  return { role: "restricted", permissions };
}

function serve(read: () => PurchaseRequestListItem[], isRequired = true) {
  const asked = { settings: 0, lists: [] as unknown[] };
  server.use(
    http.get("/procurement/settings", ({ response }) => {
      asked.settings += 1;
      return response(200).json({ data: { approval_required: isRequired, approval_from: null } });
    }),
    http.get("/purchase-requests", ({ request, response }) => {
      const query = new URL(request.url).searchParams;
      if (query.has("pending_expense")) return response(200).json({ data: [], meta: { page: 1, per_page: 100, total: 0 } });
      asked.lists.push(Object.fromEntries(query));
      const data = read();
      return response(200).json({ data, meta: { page: 1, per_page: 100, total: data.length } });
    }),
  );
  return asked;
}

function renderBell(membership: Membership) {
  return renderInCompany(
    <>
      <NoticeBell kind="farm" membership={membership} />
      <Toaster customAriaLabel="Notificações" />
    </>,
    { userId: ME_ID },
  );
}

async function renderEmptyBell() {
  vi.useFakeTimers({ toFake: ["Date"] });
  let listed: PurchaseRequestListItem[] = [];
  serve(() => listed);
  const { queryClient } = renderBell(OWNER);
  await waitFor(() => expect(queryClient.getQueryData(PURCHASE_APPROVALS_KEY)).toBeDefined());
  return (next: PurchaseRequestListItem[]) => {
    listed = next;
    vi.setSystemTime(Date.now() + 60_000);
    return act(async () => {
      await queryClient.invalidateQueries({ queryKey: PURCHASE_APPROVALS_KEY });
      await new Promise((resolve) => setTimeout(resolve, GATHER_MS + 200));
    });
  };
}

describe("the approval of the purchases in the bell", () => {
  beforeEach(() => resetNavigation());

  afterEach(() => {
    act(() => void toast.dismiss());
    forgetNoticeSounds();
    vi.useRealTimers();
  });

  it.each([
    ["the owner", OWNER, [WAITING, APPROVED, REJECTED]],
    ["who approves", member("purchase_request:read", "purchase_approval:create"), [WAITING]],
    ["who buys", member("purchase_request:read", "quote:update"), [APPROVED, REJECTED]],
  ])("shows %s only what he can act on, from one list", async (_who, membership, titles) => {
    const asked = serve(() => [waiting, approved, rejected]);
    renderBell(membership);

    await userEvent.click(await screen.findByRole("button", { name: `Avisos: ${titles.length}` }));

    for (const title of [WAITING, APPROVED, REJECTED]) {
      expect(screen.queryAllByText(title)).toHaveLength(titles.includes(title) ? 1 : 0);
    }
    expect(asked).toEqual({ settings: 1, lists: [{ status: "awaiting_approval,approved,rejected", per_page: "100" }] });
  });

  it("names the only order of a card, and leads to the list of that situation", async () => {
    serve(() => [waiting, approved, rejected]);
    renderBell(OWNER);

    await userEvent.click(await screen.findByRole("button", { name: "Avisos: 3" }));

    for (const [title, number, situation] of [
      [WAITING, "012/2026", "awaiting_approval"],
      [APPROVED, "013/2026", "approved"],
      [REJECTED, "014/2026", "rejected"],
    ]) {
      expect(
        screen.getByRole("link", { name: new RegExp(`^Compras: ?${title}, 1\\. ?Pedido ${number}: Cimento CP-II 50 kg$`) }),
      ).toHaveAttribute("href", `/comercial/compras/pedidos?situacao=${situation}&periodo=todos`);
    }
  });

  it("puts several orders of a situation in one card, with the count", async () => {
    serve(() => [waiting, { ...waiting, id: "request-15", number: "015/2026" }]);
    renderBell(OWNER);

    await userEvent.click(await screen.findByRole("button", { name: "Avisos: 1" }));

    expect(
      screen.getByRole("link", { name: /^Compras: ?Pedidos esperam aprovação, 2\. ?2 pedidos de compra$/ }),
    ).toBeInTheDocument();
  });

  it("leaves out the order whose store the person chose himself", async () => {
    const mine = { ...waiting, id: "request-11", number: "011/2026", choice: aChoice({ chosen_by: ME_ID }) };
    serve(() => [waiting, mine]);
    renderBell(OWNER);

    await userEvent.click(await screen.findByRole("button", { name: "Avisos: 1" }));

    expect(screen.getByText(WAITING)).toBeInTheDocument();
    expect(screen.getByText("Pedido 012/2026: Cimento CP-II 50 kg")).toBeInTheDocument();
  });

  it("tells of the order that waits and of its approval by someone else, and forgets it once it is bought", async () => {
    const read = await renderEmptyBell();

    await read([waiting]);
    expect(screen.getByText(`${WAITING}.`)).toBeInTheDocument();
    expect(screen.queryByText(`${APPROVED}.`)).not.toBeInTheDocument();

    await read([{ ...approved, id: waiting.id }]);
    expect(screen.getByText(`${APPROVED}.`)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Avisos: 1" })).toBeInTheDocument();

    await read([]);
    expect(screen.getByRole("button", { name: "Avisos" })).toBeInTheDocument();
  });

  it("keeps the order in the bell of who approved it himself, with no toast", async () => {
    const read = await renderEmptyBell();

    await read([{ ...approved, approval: anApproval({ decided_by: ME_ID }) }]);

    expect(screen.getByRole("button", { name: "Avisos: 1" })).toBeInTheDocument();
    expect(screen.queryByText(`${APPROVED}.`)).not.toBeInTheDocument();
  });

  it("never asks for the orders in a company that doesn't require approval", async () => {
    const asked = serve(() => [waiting], false);
    renderBell(OWNER);
    await waitFor(() => expect(asked.settings).toBe(1));

    await userEvent.click(screen.getByRole("button", { name: "Avisos" }));

    expect(await screen.findByText("Nenhum aviso.")).toBeInTheDocument();
    expect(asked.lists).toHaveLength(0);
  });

  it.each([
    ["cannot read the orders", member("purchase_approval:create", "quote:update")],
    ["neither approves nor buys", member("purchase_request:read", "purchase_request:create")],
  ])("asks for nothing and shows nothing to who %s", async (_who, membership) => {
    const asked = serve(() => [waiting, approved, rejected]);
    renderBell(membership);

    await userEvent.click(screen.getByRole("button", { name: "Avisos" }));

    expect(await screen.findByText("Nenhum aviso.")).toBeInTheDocument();
    expect(asked).toEqual({ settings: 0, lists: [] });
  });

  it("says that it could not load when the company's rule can't be read", async () => {
    serveSettings("error");
    renderBell(OWNER);

    await userEvent.click(screen.getByRole("button", { name: "Avisos" }));

    expect(await screen.findByRole("button", { name: "Não foi possível carregar. Tentar de novo." })).toBeInTheDocument();
  });
});
