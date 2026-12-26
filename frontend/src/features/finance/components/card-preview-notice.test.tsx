import { screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { restrictedTo } from "@/test/render";

import { aCard, accountPageOf, anAccount } from "../test/factories";
import { renderPage, serveAccounts, serveCards } from "../test/helpers";
import { AccountsPage } from "./accounts-page";

const notice = vi.hoisted(() => ({ on: false }));
vi.mock("../lib/card-preview-notice", () => ({
  get CARD_PREVIEW_NOTICE() {
    return notice.on;
  },
}));
vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const TEXT = "Você tem contas de cartão no formato antigo. Veja como ficariam com faturas.";

async function openAccounts(membership?: ReturnType<typeof restrictedTo>) {
  renderPage(<AccountsPage />, membership ? { membership } : {});
  await screen.findByRole("table", { name: "Lista de contas e caixa" });
}

function serveByKind(cards: ReturnType<typeof aCard>[]) {
  const kinds: (string | null)[] = [];
  server.use(
    http.get("/accounts", ({ request, response }) => {
      const query = new URL(request.url).searchParams;
      kinds.push(query.get("kind"));
      return response(200).json(accountPageOf(query.get("kind") === "card" ? cards : [anAccount()]));
    }),
  );
  return kinds;
}

describe("the notice of the old card accounts", () => {
  beforeEach(() => {
    notice.on = true;
    serveCards([]);
    serveAccounts([anAccount(), aCard()]);
  });

  it("is off until the user decides it", async () => {
    notice.on = false;
    const kinds = serveByKind([aCard()]);
    await openAccounts();
    expect(screen.queryByText(TEXT)).not.toBeInTheDocument();
    expect(kinds).not.toContain("card");
  });

  it("leads an owner to the preview", async () => {
    await openAccounts();
    expect(await screen.findByText(TEXT)).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Conferir cartões" })).toHaveAttribute(
      "href",
      "/financeiro/contas/conferir-cartoes",
    );
  });

  it("finds a card account that is not on the first page", async () => {
    serveByKind([aCard()]);
    await openAccounts();
    expect(await screen.findByText(TEXT)).toBeInTheDocument();
  });

  it("is not drawn for a member, who asks for no cards", async () => {
    const kinds = serveByKind([aCard()]);
    await openAccounts(restrictedTo("account:read"));
    expect(screen.queryByText(TEXT)).not.toBeInTheDocument();
    expect(kinds).not.toContain("card");
  });

  it("is not drawn when the only card already has bills", async () => {
    const kinds = serveByKind([aCard({ has_bills: true })]);
    await openAccounts();
    await waitFor(() => expect(kinds).toContain("card"));
    expect(screen.queryByText(TEXT)).not.toBeInTheDocument();
  });
});
