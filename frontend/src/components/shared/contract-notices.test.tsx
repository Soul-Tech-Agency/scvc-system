import { screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import type { components } from "@/lib/api/schema";
import { aCompany } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { renderInCompany } from "@/test/render";

import { NoticeBell } from "./notice-bell";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

type ContractNotice = components["schemas"]["ContractNoticeData"];

const CONTRACT_ID = "01960000-0000-7000-8000-0000000000c4";

async function openBellWith(overrides: Partial<ContractNotice>) {
  const removal: ContractNotice = {
    contract_id: CONTRACT_ID,
    kind: "removed",
    contract_kind: "sale",
    number: "902/2026",
    partner_name: "Empresa B",
    on: "2027-01-10",
    removed_by_name: "Maria",
    ...overrides,
  };
  server.use(http.get("/contracts/notices", ({ response }) => response(200).json({ data: [removal] })));
  renderInCompany(<NoticeBell kind="grain_merchant" membership={{ role: "owner", permissions: [] }} />, {
    company: aCompany({ kind: "grain_merchant" }),
  });
  await userEvent.click(await screen.findByRole("button", { name: "Avisos: 1" }));
}

describe("a removed contract in the bell", () => {
  beforeEach(() => resetNavigation());

  it("says who removed it, when and why, and opens its page", async () => {
    await openBellWith({ removal_reason: "Digitado duas vezes." });

    expect(
      screen.getByText("Venda · 902/2026 · Empresa B, por Maria em 10/01/2027. Motivo: Digitado duas vezes."),
    ).toHaveClass("line-clamp-3");
    expect(screen.getByRole("link", { name: /Contrato removido/ })).toHaveAttribute(
      "href",
      `/comercial/contratos/${CONTRACT_ID}`,
    );
  });

  it("leaves out what the server doesn't know", async () => {
    await openBellWith({ removed_by_name: null });

    expect(screen.getByText("Venda · 902/2026 · Empresa B, em 10/01/2027")).not.toHaveClass("line-clamp-3");
  });
});
