import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse } from "msw";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { aMovement, aMovementLine } from "@/test/factories";
import { seriousAxeViolations } from "@/test/axe";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import { renderPage } from "../test/helpers";
import { MovementPage } from "./movement-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 60_000 });
configure({ asyncUtilTimeout: 8_000 });

const nb = (text: string) => text.replace(/ (sc|kg|L)\b/g, " $1");

const HARVEST = "01960000-0000-7000-8000-0000000000f1";
const COMPANY_MESSAGE =
  "O estoque da companhia não tem essa quantidade nesta safra. Se lançar assim, o saldo dele fica negativo.";

const companyIncrease = aMovement({
  id: "m3",
  kind: "adjustment",
  origin: "manual",
  origin_id: null,
  transfer_purpose: null,
  lines: [
    aMovementLine({
      owner_id: null,
      owner_name: null,
      harvest_id: HARVEST,
      harvest_name: "Soja 2025/26",
      quantity: 10_000_000,
    }),
  ],
});

type Sent = { bodies: string[] };

function serveCompanyReverse(current: number | null, resulting: number | null, after: number | null): Sent {
  const sent: Sent = { bodies: [] };
  server.use(
    http.get("/movements/{id}", ({ response }) => response(200).json({ data: companyIncrease })),
    http.post("/movements/{id}/reverse", async ({ request }) => {
      const body = String(await request.text());
      sent.bodies.push(body);
      if (body.includes("confirm_negative_balance")) {
        return HttpResponse.json({
          data: { ...companyIncrease, reversed_by_id: "r1" },
          negative_balances: [{ product_id: "p", owner_id: null, harvest_id: HARVEST, quantity: after }],
        });
      }
      return HttpResponse.json(
        {
          error: {
            code: "negative_balance_unconfirmed",
            field: "lines.0.quantity",
            message: COMPANY_MESSAGE,
            balance: {
              index: 0,
              line: 0,
              product_id: "p",
              owner_id: null,
              harvest_id: HARVEST,
              unit: "kilogram",
              current,
              resulting,
            },
          },
        },
        { status: 422 },
      );
    }),
  );
  return sent;
}

async function reverseWithReason(reason: string | null) {
  await userEvent.click(await screen.findByRole("button", { name: "Estornar" }));
  const dialog = await screen.findByRole("dialog", { name: "Estornar o ajuste de Soja?" });
  if (reason) {
    await userEvent.type(within(dialog).getByRole("textbox", { name: /Motivo do estorno/ }), reason);
  }
  await userEvent.click(within(dialog).getByRole("button", { name: "Estornar" }));
}

describe("MovementPage, estorno of an increase that takes the company's grain below zero (#145, AC-4)", () => {
  beforeEach(() => resetNavigation());

  it("confirms with the company's numbers, resends with the flag and the reason, and toasts the balance", async () => {
    const sent = serveCompanyReverse(4_000_000, -6_000_000, -6_000_000);
    const success = vi.spyOn(notify, "success").mockImplementation(() => 1);
    renderPage(<MovementPage id="m3" />);

    await reverseWithReason("Contagem errada");

    const step = await screen.findByRole("dialog", { name: "O estoque da companhia vai ficar negativo" });
    expect(step).toHaveAccessibleDescription(
      nb(
        "Estoque da companhia em Soja, safra Soja 2025/26: hoje 66,67 sc (4.000 kg); depois do estorno, −100,00 sc (−6.000 kg). Estornar assim? Cubra depois com uma entrada ou um ajuste de «Aumentar o saldo».",
      ),
    );
    await waitFor(() => expect(within(step).getByRole("button", { name: "Voltar" })).toHaveFocus());
    expect(await seriousAxeViolations(document, { modalOpen: true })).toEqual([]);

    await userEvent.click(within(step).getByRole("button", { name: "Estornar assim" }));

    await waitFor(() =>
      expect(success).toHaveBeenCalledWith(nb("Ajuste estornado. O estoque da companhia ficou em −100,00 sc.")),
    );
    expect(JSON.parse(sent.bodies[0] ?? "")).toEqual({ reason: "Contagem errada" });
    expect(JSON.parse(sent.bodies[1] ?? "")).toEqual({
      reason: "Contagem errada",
      confirm_negative_balance: true,
    });
  });

  it("says 'mais negativo' with today's balance signed when the company is already below zero (AC-9)", async () => {
    serveCompanyReverse(-1_000_000, -11_000_000, -11_000_000);
    renderPage(<MovementPage id="m3" />);

    await reverseWithReason(null);

    const step = await screen.findByRole("dialog", {
      name: "O estoque da companhia vai ficar mais negativo",
    });
    expect(step).toHaveAccessibleDescription(
      nb(
        "Estoque da companhia em Soja, safra Soja 2025/26: hoje −16,67 sc (−1.000 kg); depois do estorno, −183,33 sc (−11.000 kg). Estornar assim? Cubra depois com uma entrada ou um ajuste de «Aumentar o saldo».",
      ),
    );
  });

  it("asks with the API's message when the numbers are hidden, and says only that it went negative", async () => {
    serveCompanyReverse(null, null, null);
    const success = vi.spyOn(notify, "success").mockImplementation(() => 1);
    renderPage(<MovementPage id="m3" />, { membership: restrictedTo("movement:read", "movement:create") });

    await reverseWithReason(null);

    const step = await screen.findByRole("dialog", { name: "O estoque da companhia vai ficar negativo" });
    expect(step).toHaveAccessibleDescription(`${COMPANY_MESSAGE} Estornar assim?`);
    await userEvent.click(within(step).getByRole("button", { name: "Estornar assim" }));
    await waitFor(() =>
      expect(success).toHaveBeenCalledWith("Ajuste estornado. O estoque da companhia ficou negativo."),
    );
  });

  it("keeps insufficient_stock in the dialog for a product that is not grain, with no confirmation (AC-5)", async () => {
    const dieselIncrease = aMovement({
      ...companyIncrease,
      lines: [
        aMovementLine({
          owner_id: null,
          owner_name: null,
          product_name: "Diesel S10",
          category: "fuel",
          subcategory: "diesel_s10",
          unit: "liter",
          harvest_id: null,
          harvest_name: null,
          quantity: 10_000_000,
        }),
      ],
    });
    server.use(
      http.get("/movements/{id}", ({ response }) => response(200).json({ data: dieselIncrease })),
      http.post("/movements/{id}/reverse", () =>
        HttpResponse.json(
          {
            error: {
              code: "insufficient_stock",
              field: "lines.0.quantity",
              message: "Saldo insuficiente no estoque da companhia.",
              balance: {
                index: 0,
                line: 0,
                product_id: "p",
                owner_id: null,
                harvest_id: null,
                unit: "liter",
                current: 4_000_000,
                resulting: -6_000_000,
              },
            },
          },
          { status: 422 },
        ),
      ),
    );
    renderPage(<MovementPage id="m3" />);

    await userEvent.click(await screen.findByRole("button", { name: "Estornar" }));
    const dialog = await screen.findByRole("dialog", { name: "Estornar o ajuste de Diesel S10?" });
    await userEvent.click(within(dialog).getByRole("button", { name: "Estornar" }));

    const alert = await within(dialog).findByRole("alert");
    expect(alert).toHaveTextContent("Saldo insuficiente no estoque da companhia.");
    expect(screen.queryByRole("button", { name: "Estornar assim" })).toBeNull();
    expect(screen.queryByRole("dialog", { name: /O estoque da companhia vai ficar/ })).toBeNull();
  });
});
