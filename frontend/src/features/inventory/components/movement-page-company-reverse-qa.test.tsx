import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse } from "msw";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { seriousAxeViolations } from "@/test/axe";
import type { ErrorBalance } from "../lib/error-balance";
import { aMovement, aMovementLine } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";

import { renderPage } from "../test/helpers";
import { MovementPage } from "./movement-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 60_000 });
configure({ asyncUtilTimeout: 8_000 });

const nb = (text: string) => text.replace(/ (sc|kg)\b/g, " $1");
const N13 =
  "O estoque da companhia não tem essa quantidade no saldo sem safra. Se lançar assim, o saldo dele fica negativo.";
const SHORT = "Saldo insuficiente no estoque da companhia.";

const grainWithoutHarvest = aMovement({
  id: "m4",
  kind: "adjustment",
  origin: "manual",
  origin_id: null,
  transfer_purpose: null,
  lines: [
    aMovementLine({
      product_name: "Milho",
      subcategory: "corn",
      owner_id: null,
      owner_name: null,
      harvest_id: null,
      harvest_name: null,
      quantity: 136_912_440,
    }),
  ],
});

const fuel = aMovement({
  id: "m5",
  kind: "adjustment",
  origin: "manual",
  origin_id: null,
  transfer_purpose: null,
  lines: [
    aMovementLine({
      product_name: "Diesel",
      category: "fuel",
      subcategory: null,
      unit: "liter",
      owner_id: null,
      owner_name: null,
      harvest_id: null,
      harvest_name: null,
      quantity: 3_000_000,
    }),
  ],
});

type Refusal = { code: string; message: string; field: string; balance?: ErrorBalance };

function serve(movement: typeof grainWithoutHarvest, refusal: Refusal) {
  const bodies: string[] = [];
  server.use(
    http.get("/movements/{id}", ({ response }) => response(200).json({ data: movement })),
    http.post("/movements/{id}/reverse", async ({ request }) => {
      bodies.push(await request.text());
      return HttpResponse.json({ error: refusal }, { status: 422 });
    }),
  );
  return bodies;
}

async function reverse(name: string) {
  await userEvent.click(await screen.findByRole("button", { name: "Estornar" }));
  const dialog = await screen.findByRole("dialog", { name });
  await userEvent.click(within(dialog).getByRole("button", { name: "Estornar" }));
}

describe("MovementPage, QA of the company's estorno below zero (#145 AC-4, AC-5, N15)", () => {
  beforeEach(() => resetNavigation());

  it("writes «sem safra» in the confirmation for a balance with no harvest, and Voltar closes it", async () => {
    serve(grainWithoutHarvest, {
      code: "negative_balance_unconfirmed",
      field: "lines.0.quantity",
      message: N13,
      balance: {
        index: 0,
        line: 0,
        product_id: "p",
        owner_id: null,
        harvest_id: null,
        unit: "kilogram",
        current: 500_000,
        resulting: -500_000,
      },
    });
    renderPage(<MovementPage id="m4" />);

    await reverse("Estornar o ajuste de Milho?");

    const step = await screen.findByRole("dialog", { name: "O estoque da companhia vai ficar negativo" });
    expect(step).toHaveAccessibleDescription(
      nb(
        "Estoque da companhia em Milho, sem safra: hoje 8,33 sc (500 kg); depois do estorno, −8,33 sc (−500 kg). Estornar assim? Cubra depois com uma entrada ou um ajuste de «Aumentar o saldo».",
      ),
    );
    expect(await seriousAxeViolations(document, { modalOpen: true })).toEqual([]);
    await userEvent.click(within(step).getByRole("button", { name: "Voltar" }));
    await waitFor(() =>
      expect(screen.queryByRole("dialog", { name: "O estoque da companhia vai ficar negativo" })).toBeNull(),
    );
  });

  it("keeps refusing the estorno of a company adjustment of a product that is not grain, with no confirmation (AC-5)", async () => {
    const bodies = serve(fuel, {
      code: "insufficient_stock",
      field: "lines.0.quantity",
      message: SHORT,
    });
    renderPage(<MovementPage id="m5" />);

    await reverse("Estornar o ajuste de Diesel?");

    expect(await screen.findByText(new RegExp(SHORT))).toBeInTheDocument();
    expect(screen.queryByRole("dialog", { name: /vai ficar (mais )?negativo/ })).toBeNull();
    expect(bodies).toHaveLength(1);
    expect(bodies[0]).not.toContain("confirm_negative_balance");
  });
});
