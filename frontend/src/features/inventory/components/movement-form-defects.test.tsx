import { configure, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { draftKey } from "@/lib/drafts";
import { aUser } from "@/test/factories";
import { resetNavigation } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import { activeCompany, renderPage } from "../test/helpers";
import {
  freezeClock,
  meQueryClient,
  quantityBox,
  serveMovementForm,
  stepHeading,
  type FormHarness,
} from "../test/movement-form-harness";
import { MovementFormPage } from "./movement-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 90_000 });
configure({ asyncUtilTimeout: 8_000 });

const PRODUCT_STEP = "Produto e quantidade";
const KEY = draftKey(aUser().id, activeCompany.id, "movimento");

let harness: FormHarness;

beforeEach(() => {
  resetNavigation();
  harness = serveMovementForm();
});

describe("MovementFormPage, a member who cannot read the products", () => {
  it("does not register a movement of a product it cannot read, even when the link names it", async () => {
    renderPage(<MovementFormPage />, {
      membership: restrictedTo("movement:create", "stock_balance:read", "harvest:read"),
      searchParams: "?tipo=exit&produto=p1",
    });

    await stepHeading(PRODUCT_STEP);
    expect(screen.getAllByText("Você não tem permissão para ver os produtos.").length).toBeGreaterThan(0);
    await userEvent.type(quantityBox(), "5");
    await userEvent.click(screen.getByRole("button", { name: "Registrar saída" }));

    await new Promise((resolve) => setTimeout(resolve, 300));
    expect(harness.sent).toEqual([]);
  });
});

describe("MovementFormPage, a restored draft", () => {
  beforeEach(() => freezeClock());
  afterEach(() => vi.useRealTimers());

  it("keeps an optional 'Usado na safra' the person had cleared empty", async () => {
    window.sessionStorage.setItem(
      KEY,
      JSON.stringify({
        version: 1,
        savedAt: new Date().toISOString(),
        step: "produto",
        furthest: "produto",
        values: { kind: "exit", product: "d1", productCategory: "fuel", usedInHarvest: null, quantity: 5_000 },
        omitted: [],
      }),
    );
    renderPage(<MovementFormPage />, { queryClient: meQueryClient() });

    await stepHeading(PRODUCT_STEP);
    await screen.findByText("Recuperamos o que você digitou.");
    await new Promise((resolve) => setTimeout(resolve, 400));

    expect(screen.getByRole("combobox", { name: "Usado na safra (opcional)" })).not.toHaveTextContent(
      "Soja 2026/27",
    );
  });
});
