import { screen } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import type { Membership } from "@/lib/permissions";
import { SCALE_REVIEW_SUMMARY_KEY } from "@/lib/records/scale-review-summary";
import { aCompany } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, setLocation } from "@/test/navigation";
import { renderInCompany } from "@/test/render";

import {
  ScaleReviewBanners,
  changesSentence,
  reasonsSentence,
  removalsSentence,
} from "./scale-review-banners";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const OWNER: Membership = { role: "owner", permissions: [] };
const CLERK: Membership = { role: "restricted", permissions: ["ticket:read", "ticket:update"] };
const READER: Membership = { role: "restricted", permissions: ["ticket:read"] };

function serveSummary(summary: { removals: number; changes: number; reasons_pending: number; months_closed?: number; can_decide?: boolean }) {
  let calls = 0;
  server.use(
    http.get("/scale-reviews/summary", ({ response }) => {
      calls += 1;
      return response(200).json({ data: { can_decide: true, months_closed: 0, ...summary } });
    }),
  );
  return () => calls;
}

function renderBanners(membership: Membership = OWNER, kind: "farm" | "grain_merchant" = "grain_merchant") {
  return renderInCompany(<ScaleReviewBanners kind={kind} membership={membership} />, {
    company: aCompany({ kind }),
  });
}

describe("scale review sentences", () => {
  it("counts in the singular and the plural", () => {
    expect(removalsSentence(1)).toBe("Há 1 exclusão da balança para revisar.");
    expect(removalsSentence(3)).toBe("Há 3 exclusões da balança para revisar.");
    expect(changesSentence(1)).toBe("Há 1 alteração da balança para revisar.");
    expect(changesSentence(2)).toBe("Há 2 alterações da balança para revisar.");
    expect(reasonsSentence(1)).toBe("Há 1 ticket excluído na balança sem motivo.");
    expect(reasonsSentence(2)).toBe("Há 2 tickets excluídos na balança sem motivo.");
  });
});

describe("ScaleReviewBanners", () => {
  beforeEach(() => resetNavigation());

  it("shows both banners, without live regions, with one action each", async () => {
    serveSummary({ removals: 3, changes: 1, reasons_pending: 2, months_closed: 0 });
    renderBanners(CLERK);

    const group = await screen.findByRole("group", { name: "Avisos da balança" });
    expect(group).toHaveTextContent("Há 3 exclusões da balança para revisar.");
    expect(group).toHaveTextContent("Há 1 alteração da balança para revisar.");
    expect(group).toHaveTextContent("Há 2 tickets excluídos na balança sem motivo.");
    expect(screen.getByRole("link", { name: "Revisar" })).toHaveAttribute("href", "/balanca/revisao?aba=exclusoes");
    expect(screen.getByRole("link", { name: "Informar motivo" })).toHaveAttribute(
      "href",
      "/balanca/revisao?aba=exclusoes&mostrar=sem-motivo",
    );
    expect(screen.queryByRole("status")).not.toBeInTheDocument();
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
  });

  it("leads to the Alterações tab when only changes wait", async () => {
    serveSummary({ removals: 0, changes: 2, reasons_pending: 0, months_closed: 0 });
    renderBanners();

    expect(await screen.findByRole("link", { name: "Revisar" })).toHaveAttribute(
      "href",
      "/balanca/revisao?aba=alteracoes",
    );
    expect(screen.queryByText(/exclus/)).not.toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Informar motivo" })).not.toBeInTheDocument();
  });

  it("draws nothing when every count is zero", async () => {
    const calls = serveSummary({ removals: 0, changes: 0, reasons_pending: 0, months_closed: 0 });
    renderBanners();

    await vi.waitFor(() => expect(calls()).toBe(1));
    expect(screen.queryByRole("group", { name: "Avisos da balança" })).not.toBeInTheDocument();
  });

  it("is hidden on the review page", async () => {
    setLocation("/balanca/revisao");
    const calls = serveSummary({ removals: 1, changes: 0, reasons_pending: 1, months_closed: 0 });
    renderBanners();

    await vi.waitFor(() => expect(calls()).toBe(1));
    expect(screen.queryByRole("link", { name: "Revisar" })).not.toBeInTheDocument();
  });

  it("makes no call for a read-only member or a farm", async () => {
    const calls = serveSummary({ removals: 1, changes: 1, reasons_pending: 1, months_closed: 0 });
    const reader = renderBanners(READER);
    expect(reader.queryClient.getQueryState(SCALE_REVIEW_SUMMARY_KEY)?.fetchStatus ?? "idle").toBe("idle");
    reader.unmount();
    const farm = renderBanners(OWNER, "farm");
    expect(farm.queryClient.getQueryState(SCALE_REVIEW_SUMMARY_KEY)?.fetchStatus ?? "idle").toBe("idle");

    expect(calls()).toBe(0);
    expect(screen.queryByRole("link", { name: "Revisar" })).not.toBeInTheDocument();
  });

  it("draws nothing when the summary says the caller cannot decide", async () => {
    const calls = serveSummary({ removals: 1, changes: 0, reasons_pending: 0, months_closed: 0, can_decide: false });
    renderBanners(CLERK);

    await vi.waitFor(() => expect(calls()).toBe(1));
    expect(screen.queryByRole("link", { name: "Revisar" })).not.toBeInTheDocument();
  });

  it("draws nothing when the summary fails", async () => {
    let calls = 0;
    server.use(
      http.get("/scale-reviews/summary", ({ response }) => {
        calls += 1;
        return response(500).json({ error: { code: "internal", message: "Erro.", field: null } });
      }),
    );
    renderBanners();

    await vi.waitFor(() => expect(calls).toBe(1));
    expect(screen.queryByRole("group", { name: "Avisos da balança" })).not.toBeInTheDocument();
  });
});
