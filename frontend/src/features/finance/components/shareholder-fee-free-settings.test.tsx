import { configure, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";

import { aCompany } from "@/test/factories";
import { restrictedTo } from "@/test/render";

import { someSettings } from "../test/factories";
import { renderPage, serveSettings } from "../test/helpers";
import { FinanceSettingsPage } from "./settings-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const MAGNO = { partner_id: "01960000-0000-7000-8000-0000000004a1", partner_name: "Magno Antonio Moreira Lemos" };
const SWITCH = "Retiradas de sócios sem taxa";
const NOTE =
  "As retiradas dos sócios saem sem a taxa de secagem e limpeza. Para cobrar em uma retirada, abra a retirada e defina a taxa.";

describe("FinanceSettingsPage: the shareholders' withdrawals", () => {
  it.each([
    ["an owner", undefined],
    ["a reader", restrictedTo("partner:read")],
  ])("tells %s the rule, with no switch, whatever the old setting says", async (_who, membership) => {
    serveSettings(someSettings({ shareholders: [MAGNO], shareholder_withdrawals_fee_free: false }));
    renderPage(<FinanceSettingsPage />, { membership });
    expect(await screen.findByText(NOTE)).toBeInTheDocument();
    expect(screen.queryByRole("switch", { name: SWITCH })).not.toBeInTheDocument();
    expect(screen.queryByText(SWITCH)).not.toBeInTheDocument();
  });

  it("is not told to a company that is not a grain merchant", async () => {
    serveSettings(someSettings({ shareholders: [MAGNO] }));
    renderPage(<FinanceSettingsPage />, { company: aCompany({ kind: "farm" }) });
    expect(await screen.findByRole("heading", { level: 2, name: "Sócios" })).toBeInTheDocument();
    expect(screen.queryByText(NOTE)).not.toBeInTheDocument();
  });
});
