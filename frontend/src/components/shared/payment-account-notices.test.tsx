import { act, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { toast } from "sonner";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { Toaster } from "@/components/ui/sonner";
import { forgetNoticeSounds } from "@/lib/notice-sound";
import { addDays, todayInBrasilia } from "@/lib/period";
import type { Membership } from "@/lib/permissions";
import { aCompany } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { renderInCompany } from "@/test/render";

import { NoticeBell } from "./notice-bell";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

function serveChanges(total = 3) {
  let calls = 0;
  const change = {
    account_id: "c1",
    partner_id: "p1",
    partner_name: "João" as string | null,
    partner_removed: false,
    method: "pix" as const,
    added: false,
    changed_by_name: "Ana" as string | null,
    by_integration: false,
    by_you: false,
    changed_at: "2026-05-02T12:00:00Z",
  };
  server.use(
    http.get("/payment-account-changes", ({ response }) => {
      calls += 1;
      return response(200).json({
        data: [
          change,
          { ...change, account_id: "c2", partner_name: "Maria", added: true, method: "bank_account", by_you: true },
          {
            ...change,
            account_id: "c3",
            partner_name: null,
            partner_removed: true,
            changed_by_name: null,
            by_integration: true,
          },
        ],
        total,
      });
    }),
  );
  return () => calls;
}

function renderBell(membership: Membership) {
  return renderInCompany(<NoticeBell kind="farm" membership={membership} />, { company: aCompany({ kind: "farm" }) });
}

describe("changes of payment accounts in the bell", () => {
  beforeEach(() => resetNavigation());
  afterEach(() => {
    act(() => void toast.dismiss());
    forgetNoticeSounds();
  });

  it("tells an owner whose account changed, how and by whom, with the way to the partner's accounts", async () => {
    serveChanges();
    renderBell({ role: "owner", permissions: [] });

    await userEvent.click(await screen.findByRole("button", { name: "Avisos: 3" }));

    expect(screen.getByRole("link", { name: /Conta de pagamento alterada: João/ })).toHaveAttribute(
      "href",
      "/parceiros/p1/contas-para-pagamento",
    );
    expect(
      screen.getByText("PIX, conta alterada por Ana em 02/05/2026. Confira antes de pagar."),
    ).toBeInTheDocument();
    expect(
      screen.getByText("Conta bancária (TED), nova conta por você em 02/05/2026. Confira antes de pagar."),
    ).toBeInTheDocument();
    expect(screen.getByRole("link", { name: /Conta de pagamento alterada: parceiro removido/ })).toHaveAttribute(
      "href",
      "/parceiros",
    );
    expect(
      screen.getByText("PIX, conta alterada por uma integração em 02/05/2026. Confira antes de pagar."),
    ).toBeInTheDocument();
    expect(screen.queryByText(/mudanças em contas de pagamento/)).not.toBeInTheDocument();
  });

  it("says first how many there are when it does not show them all, with the way to every one", async () => {
    serveChanges(23);
    renderBell({ role: "owner", permissions: [] });

    await userEvent.click(await screen.findByRole("button", { name: "Avisos: 4" }));

    const today = todayInBrasilia();
    const [first] = screen.getAllByRole("link");
    expect(first).toHaveAccessibleName(/23 mudanças em contas de pagamento.*só as 3 mais novas/);
    expect(first).toHaveAttribute(
      "href",
      `/auditoria/alteracoes?entidade=partner_payment_account&periodo=personalizado&de=${addDays(today, -30)}&ate=${today}`,
    );
  });

  it("tells with a toast a change the owner made, and another one of the same account", async () => {
    const change = {
      account_id: "c1",
      partner_id: "p1",
      partner_name: "João",
      partner_removed: false,
      method: "pix" as const,
      added: false,
      changed_by_name: "Bruno",
      by_integration: false,
      by_you: true,
    };
    const { queryClient } = renderInCompany(
      <>
        <NoticeBell kind="farm" membership={{ role: "owner", permissions: [] }} />
        <Toaster customAriaLabel="Notificações" />
      </>,
      { company: aCompany({ kind: "farm" }) },
    );
    const key = ["party", "payment-account-changes"];
    await waitFor(() => expect(queryClient.getQueryData(key)).toBeDefined());
    const changedAt = (changed_at: string) =>
      act(() => void queryClient.setQueryData(key, { data: [{ ...change, changed_at }], total: 1 }));

    changedAt("2026-05-02T12:00:00Z");
    expect(await screen.findByText("Conta de pagamento alterada: João.")).toBeInTheDocument();
    act(() => void toast.dismiss());
    await waitFor(() => expect(screen.queryByText("Conta de pagamento alterada: João.")).not.toBeInTheDocument());

    changedAt("2026-05-02T12:05:00Z");
    expect(await screen.findByText("Conta de pagamento alterada: João.")).toBeInTheDocument();
  });

  it("asks for nothing to who is not an owner, even with every permission of the accounts", async () => {
    const calls = serveChanges();
    renderBell({ role: "restricted", permissions: ["partner_payment_account:read", "partner_payment_account:update"] });

    await userEvent.click(screen.getByRole("button", { name: "Avisos" }));

    expect(await screen.findByText("Nenhum aviso.")).toBeInTheDocument();
    expect(calls()).toBe(0);
  });
});
