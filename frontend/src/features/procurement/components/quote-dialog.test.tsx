import { configure, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { seriousAxeViolations } from "@/test/axe";
import { resetNavigation } from "@/test/navigation";
import { server } from "@/test/msw/server";

import type { Quote } from "../api/purchase-requests";
import { aQuote, quoting } from "../test/factories";
import { BUYER, renderPage, serveMe, serveNames } from "../test/helpers";
import { QuoteDialog } from "./quote-dialog";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);
vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const BLANK = "Este campo ficou em branco e será salvo como R$ 0,00.";

function renderDialog(quote: Quote | null) {
  renderPage(<QuoteDialog request={quoting(quote ? { quotes: [quote] } : {})} quote={quote} open onOpenChange={() => {}} onRefresh={() => {}} />, {
    membership: BUYER,
  });
}

const product = () => screen.findByRole("textbox", { name: "Preço por unidade, por saco" });
const service = () => screen.findByRole("textbox", { name: "Preço da mão de obra, por saco" });

describe("QuoteDialog", () => {
  beforeEach(() => {
    resetNavigation();
    serveMe();
    serveNames();
  });

  it("warns under a saved price left blank and still saves it as zero", async () => {
    const quote = aQuote({ product_unit_price: 3800, service_unit_price: 500 });
    const bodies: unknown[] = [];
    server.use(
      http.patch("*/purchase-requests/:id/quotes/:quote", async ({ request }) => {
        bodies.push(await request.json());
        return HttpResponse.json({ data: quoting() });
      }),
    );
    const user = userEvent.setup();
    renderDialog(quote);
    expect(await product()).not.toHaveAccessibleDescription(expect.stringContaining(BLANK));

    await user.clear(await product());
    expect(await product()).toHaveAccessibleDescription(expect.stringContaining(BLANK));
    expect(await service()).not.toHaveAccessibleDescription(expect.stringContaining(BLANK));
    expect(await seriousAxeViolations(document, { modalOpen: true })).toEqual([]);

    await user.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(bodies).toEqual([{ product_unit_price: 0, version: quoting().version }]));
  });

  it("warns under the labor too, and stops when a price is typed again", async () => {
    const user = userEvent.setup();
    renderDialog(aQuote({ product_unit_price: 3800, service_unit_price: 500 }));

    await user.clear(await service());
    expect(await service()).toHaveAccessibleDescription(expect.stringContaining(BLANK));
    await user.type(await service(), "0");
    expect(screen.queryByText(BLANK)).not.toBeInTheDocument();
  });

  it("says nothing when saving would be refused without a price", async () => {
    const user = userEvent.setup();
    renderDialog(aQuote({ product_unit_price: 3800, service_unit_price: 500 }));
    await user.clear(await service());
    expect(screen.getByText(BLANK)).toBeInTheDocument();
    await user.clear(await product());
    expect(screen.queryByText(BLANK)).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Salvar" }));
    expect(await screen.findByText("Informe o preço do produto ou do serviço.")).toBeInTheDocument();
    expect(screen.queryByText(BLANK)).not.toBeInTheDocument();
  });

  it("says nothing for a price saved as zero", async () => {
    const user = userEvent.setup();
    renderDialog(aQuote({ product_unit_price: 3800, service_unit_price: 0 }));
    await user.clear(await service());
    expect(screen.queryByText(BLANK)).not.toBeInTheDocument();
  });

  it("says nothing on a new quote", async () => {
    const user = userEvent.setup();
    renderDialog(null);
    await user.type(await product(), "3800");
    await user.clear(await product());
    expect(screen.queryByText(BLANK)).not.toBeInTheDocument();
  });
});
