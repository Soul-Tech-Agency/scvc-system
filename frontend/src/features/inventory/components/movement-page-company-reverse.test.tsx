import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse } from "msw";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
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

const HARVEST = "01960000-0000-7000-8000-0000000000f1";
const N12 =
  "O estoque da companhia não tem essa quantidade nesta safra. Se lançar assim, o saldo dele fica negativo.";

const companyIncrease = aMovement({
  id: "m3",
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
      harvest_id: HARVEST,
      harvest_name: "Milho safrinha 2026",
      quantity: 136_912_440,
    }),
  ],
});

function serveReverse(balance: { current: number | null; resulting: number | null }, quantity: number | null) {
  const bodies: string[] = [];
  server.use(
    http.get("/movements/{id}", ({ response }) => response(200).json({ data: companyIncrease })),
    http.post("/movements/{id}/reverse", async ({ request }) => {
      const body: string = await request.text();
      bodies.push(body);
      if (body.includes("confirm_negative_balance")) {
        return HttpResponse.json({
          data: { ...companyIncrease, reversed_by_id: "r1" },
          negative_balances: [{ product_id: "p", owner_id: null, harvest_id: HARVEST, quantity }],
        });
      }
      return HttpResponse.json(
        {
          error: {
            code: "negative_balance_unconfirmed",
            field: "lines.0.quantity",
            message: N12,
            balance: {
              index: 0,
              line: 0,
              product_id: "p",
              owner_id: null,
              harvest_id: HARVEST,
              unit: "kilogram",
              ...balance,
            },
          },
        },
        { status: 422 },
      );
    }),
  );
  return bodies;
}

async function reverse() {
  await userEvent.click(await screen.findByRole("button", { name: "Estornar" }));
  const dialog = await screen.findByRole("dialog", { name: "Estornar o ajuste de Milho?" });
  await userEvent.click(within(dialog).getByRole("button", { name: "Estornar" }));
}

describe("MovementPage, estorno that takes the company's own grain stock below zero (#145, AC-4)", () => {
  beforeEach(() => resetNavigation());

  it("confirms with N15, resends with the flag, and toasts the company's balance (N16)", async () => {
    const bodies = serveReverse({ current: 112_498_310, resulting: -24_414_130 }, -24_414_130);
    const success = vi.spyOn(notify, "success").mockImplementation(() => 1);
    renderPage(<MovementPage id="m3" />);

    await reverse();

    const step = await screen.findByRole("dialog", { name: "O estoque da companhia vai ficar negativo" });
    expect(step).toHaveAccessibleDescription(
      nb(
        "Estoque da companhia em Milho, safra Milho safrinha 2026: hoje 1.874,97 sc (112.498,31 kg); depois do estorno, −406,90 sc (−24.414,13 kg). Estornar assim? Cubra depois com uma entrada ou um ajuste de «Aumentar o saldo».",
      ),
    );
    await userEvent.click(within(step).getByRole("button", { name: "Estornar assim" }));

    await waitFor(() =>
      expect(success).toHaveBeenCalledWith(nb("Ajuste estornado. O estoque da companhia ficou em −406,90 sc.")),
    );
    expect(JSON.parse(bodies[1] ?? "")).toEqual({ confirm_negative_balance: true });
  });

  it("titles an already negative stock «mais negativo»", async () => {
    serveReverse({ current: -1_000_000, resulting: -2_000_000 }, -2_000_000);
    renderPage(<MovementPage id="m3" />);

    await reverse();

    expect(
      await screen.findByRole("dialog", { name: "O estoque da companhia vai ficar mais negativo" }),
    ).toBeInTheDocument();
  });

  it("shows the API's message and «Estornar assim?» without the numbers, and says only that it went negative", async () => {
    serveReverse({ current: null, resulting: null }, null);
    const success = vi.spyOn(notify, "success").mockImplementation(() => 1);
    renderPage(<MovementPage id="m3" />);

    await reverse();

    const step = await screen.findByRole("dialog", { name: "O estoque da companhia vai ficar negativo" });
    expect(step).toHaveAccessibleDescription(`${N12} Estornar assim?`);
    await userEvent.click(within(step).getByRole("button", { name: "Estornar assim" }));

    await waitFor(() =>
      expect(success).toHaveBeenCalledWith("Ajuste estornado. O estoque da companhia ficou negativo."),
    );
  });
});
