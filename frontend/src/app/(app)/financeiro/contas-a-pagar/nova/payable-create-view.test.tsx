import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http as mswHttp, HttpResponse } from "msw";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { EXPENSE_ID, PARTNER_ID, aCategory, aTitle } from "@/features/finance/test/factories";
import { serveCategories, servePartners } from "@/features/finance/test/helpers";
import type { PurchaseRequest } from "@/features/procurement/api/purchase-requests";
import { aChoice, cameras, quoting } from "@/features/procurement/test/factories";
import { errorJson, member, renderPage, serveRequest } from "@/features/procurement/test/helpers";
import { seriousAxeViolations } from "@/test/axe";
import { aPartner } from "@/test/factories";
import { API_URL } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";

import { PayableCreateView } from "./payable-create-view";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);
vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const REQUEST = "/comercial/compras/pedidos/request-20";

function bought(overrides: Partial<PurchaseRequest> = {}): PurchaseRequest {
  return cameras({
    status: "bought",
    pending_expense: true,
    choice: aChoice({ quote_id: "cam-a", store_name: "Loja A", amount: 208000 }),
    bought: { bought_on: "2026-10-14", bought_by: "Ana" },
    ...overrides,
  });
}

function setup(answer: () => Response = () => HttpResponse.json({ data: aTitle() }, { status: 201 })) {
  servePartners([aPartner({ id: PARTNER_ID, name: "Loja A Eletrônicos", types: ["supplier"] })]);
  serveCategories([aCategory()]);
  const bodies: unknown[] = [];
  server.use(
    mswHttp.post(`${API_URL}/titles`, async ({ request }) => {
      bodies.push(await request.json());
      return answer();
    }),
  );
  return bodies;
}

const open = (membership?: string[]) =>
  renderPage(<PayableCreateView />, { searchParams: "?pedido=request-20", membership: membership && member(membership) });

async function fill() {
  await userEvent.click(await screen.findByRole("combobox", { name: "Pagar a" }));
  await userEvent.click(await screen.findByRole("option", { name: /^Loja A Eletrônicos/ }));
  await userEvent.click(screen.getByRole("combobox", { name: "Categoria" }));
  await userEvent.click(await screen.findByRole("option", { name: /^Energia/ }));
}

describe("PayableCreateView", () => {
  beforeEach(() => resetNavigation());

  it("fills the form from the bought request and goes back to it (AC-11)", async () => {
    serveRequest(bought());
    const bodies = setup();
    open();

    expect(await screen.findByText("Despesa do pedido 020/2026")).toBeInTheDocument();
    expect(screen.getByText(/Comprado: Loja A, R\$ 2\.080,00, em 14\/10\/2026\. Já preenchido com a cotação escolhida\.$/)).toBeInTheDocument();
    const description = "Pedido 020/2026: 8 Unidade Câmera externa, Modelo 1";
    expect(screen.getByRole("textbox", { name: "Descrição" })).toHaveValue(description);
    expect(screen.getByRole("textbox", { name: "Valor total" })).toHaveValue("2.080,00");
    expect(screen.getByText("Na compra, a loja foi «Loja A». Procure o fornecedor com esse nome ou cadastre um novo.")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Registrar e cadastrar outra" })).not.toBeInTheDocument();
    expect(await seriousAxeViolations()).toEqual([]);

    await userEvent.click(screen.getByRole("button", { name: "Registrar conta a pagar" }));
    expect(await screen.findByText("Escolha o parceiro.")).toBeInTheDocument();
    expect(bodies).toEqual([]);
    await fill();
    await userEvent.click(screen.getByRole("button", { name: "Registrar conta a pagar" }));
    await waitFor(() => expect(router.push).toHaveBeenCalledWith(`${REQUEST}?despesa=lancada`));
    expect(bodies).toEqual([
      {
        kind: "payable",
        partner_id: PARTNER_ID,
        description,
        category_id: EXPENSE_ID,
        installments: [{ due_on: "2026-10-14", amount: 208000 }],
        purchase_request_id: "request-20",
      },
    ]);
  });

  it("shows the API's refusal with the way back to the request, keeping what was typed", async () => {
    serveRequest(bought());
    setup(() => HttpResponse.json(errorJson("purchase_request_has_expense", "O pedido 020/2026 já tem despesa lançada."), { status: 422 }));
    open();
    await fill();
    await userEvent.click(screen.getByRole("button", { name: "Registrar conta a pagar" }));
    const alert = await screen.findByText("O pedido 020/2026 já tem despesa lançada.");
    expect(within(alert.closest("[role=alert]") as HTMLElement).getByRole("link", { name: "Ver o pedido" })).toHaveAttribute("href", REQUEST);
    expect(screen.getByRole("textbox", { name: "Valor total" })).toHaveValue("2.080,00");
  });

  it.each([
    ["O pedido ainda não foi comprado", quoting({ id: "request-20" })],
    ["Este pedido já tem despesa lançada", bought({ pending_expense: false })],
  ])("blocks the form: %s", async (title, request) => {
    serveRequest(request);
    open();
    expect(await screen.findByText(title)).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ver o pedido" })).toHaveAttribute("href", REQUEST);
    expect(screen.queryByRole("textbox", { name: "Descrição" })).not.toBeInTheDocument();
  });

  it("points to the other form when the request names a stock product", async () => {
    serveRequest(bought({ product_id: "p1", product_name: "Câmera" }));
    setup();
    open();
    expect(await screen.findByRole("link", { name: "Lançar a compra de insumos" })).toHaveAttribute(
      "href",
      "/financeiro/compras-de-insumos/nova?pedido=request-20",
    );
  });

  it("opens empty to who can't read the request, and without the link", async () => {
    const bodies = setup();
    open(["title:create", "category:read", "partner:read"]);
    expect(await screen.findByText("Você não tem permissão para ver o pedido, então o formulário abriu vazio.")).toBeInTheDocument();
    expect(screen.getByRole("textbox", { name: "Descrição" })).toHaveValue("");
    expect(bodies).toEqual([]);
  });
});
