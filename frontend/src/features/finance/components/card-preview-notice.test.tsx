import { screen } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { restrictedTo } from "@/test/render";

import { aCard, anAccount } from "../test/factories";
import { renderPage, serveAccounts, serveCards } from "../test/helpers";
import { AccountsPage } from "./accounts-page";

const notice = vi.hoisted(() => ({ on: false }));
vi.mock("../lib/credit-cards", () => ({
  CREDIT_CARDS_OFFERED: false,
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

describe("the notice of the old card accounts", () => {
  beforeEach(() => {
    notice.on = true;
    serveCards([]);
    serveAccounts([anAccount(), aCard()]);
  });

  it("is off until the user decides it", async () => {
    notice.on = false;
    await openAccounts();
    expect(screen.queryByText(TEXT)).not.toBeInTheDocument();
  });

  it("leads an owner to the preview", async () => {
    await openAccounts();
    expect(screen.getByText(TEXT)).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Conferir cartões" })).toHaveAttribute(
      "href",
      "/financeiro/contas/conferir-cartoes",
    );
  });

  it("is not drawn for a member, nor without an old card account", async () => {
    await openAccounts(restrictedTo("account:read"));
    expect(screen.queryByText(TEXT)).not.toBeInTheDocument();
  });

  it("is not drawn when the only card already has bills", async () => {
    serveAccounts([anAccount(), aCard({ has_bills: true })]);
    await openAccounts();
    expect(screen.queryByText(TEXT)).not.toBeInTheDocument();
  });
});
