import { act, configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http as mswHttp, HttpResponse } from "msw";
import { useState } from "react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { EXPENSE_ID, PARTNER_ID, aCategory, aTitle } from "@/features/finance/test/factories";
import { serveCategories, servePartners } from "@/features/finance/test/helpers";
import type { PurchaseRequest } from "@/features/procurement/api/purchase-requests";
import { aChoice, cameras, quoting } from "@/features/procurement/test/factories";
import { errorJson, member, renderPage, serveRequest, serveSettings } from "@/features/procurement/test/helpers";
import { ActiveCompanyProvider } from "@/lib/account/active-company-context";
import { seriousAxeViolations } from "@/test/axe";
import { aCompany, aPartner } from "@/test/factories";
import { purchaseRequestKeys } from "@/features/procurement/api/keys";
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
  serveSettings();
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
    const description = "Pedido 020/2026: 8 unidades Câmera externa, Modelo 1";
    expect(screen.getByRole("textbox", { name: "Descrição" })).toHaveValue(description);
    expect(screen.getByRole("textbox", { name: "Valor total" })).toHaveValue("2.080,00");
    expect(screen.getByText("Na compra, a loja foi “Loja A”. Procure o fornecedor com esse nome ou cadastre um novo.")).toBeInTheDocument();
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
        purchase_request_version: bought().version,
      },
    ]);
  });

  it("warns, without blocking, when an expense bought without approval reaches the limit", async () => {
    serveRequest(bought());
    setup();
    serveSettings(true, 100_000);
    open();

    expect(await screen.findByText(/^Comprado sem aprovação: a despesa de/)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Registrar conta a pagar" })).toBeEnabled();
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

  const recorded = (origin: string) =>
    ({ origin, origin_id: "expense-1", amount: 208000, recorded: true, payment: "open" }) as const;
  it.each([
    ["who can remove the bill", recorded("title"), "title:delete", "desfaça-a e lance de novo."],
    ["who can't remove the bill", recorded("title"), "movement:create", "peça a quem pode desfazê-la e lançar de novo."],
    ["who can reverse the purchase", recorded("input_purchase"), "movement:create", "desfaça-a e lance de novo."],
    ["who can't reverse the purchase", recorded("input_purchase"), "title:delete", "peça a quem pode desfazê-la e lançar de novo."],
    ["who can't see which expense it is", null, "title:delete", "peça a quem pode desfazê-la e lançar de novo."],
  ])("tells %s what to do about a wrong expense", async (_who, expense, permission, way) => {
    serveRequest(bought({ pending_expense: false, expense }));
    open(["purchase_request:read", "title:create", permission]);
    expect(await screen.findByText(`Só pode haver uma despesa por pedido. Se ela foi lançada errado, ${way}`)).toBeInTheDocument();
  });

  it.each([
    ["the same purchase in another version", () => HttpResponse.json({ data: bought({ version: 9 }) }), null],
    ["the expense recorded by someone else", () => HttpResponse.json({ data: bought({ version: 9, pending_expense: false }) }), "Este pedido já tem despesa lançada"],
    ["the purchase undone", () => HttpResponse.json({ data: cameras({ version: 9 }) }), "O pedido ainda não foi comprado"],
    ["no permission any more", () => HttpResponse.json(errorJson("forbidden", "Você não tem permissão para esta ação."), { status: 403 }), null],
  ])("keeps what was typed and the link to the request when a new read brings %s", async (_name, answer, warning) => {
    serveRequest(bought());
    const bodies = setup();
    const { queryClient } = open();
    await fill();
    const description = screen.getByRole("textbox", { name: "Descrição" });
    await userEvent.clear(description);
    await userEvent.type(description, "Câmeras do pátio");
    let reads = 0;
    server.use(
      mswHttp.get(`${API_URL}/purchase-requests/request-20`, () => {
        reads += 1;
        return answer();
      }),
    );
    await act(async () => {
      await queryClient.refetchQueries({ queryKey: purchaseRequestKeys.detail("request-20") });
      await new Promise((resolve) => setTimeout(resolve, 50));
    });

    expect(reads).toBe(1);
    if (warning) expect(await screen.findByText(warning)).toBeInTheDocument();
    else expect(screen.queryByText(/^Este pedido já tem despesa|^O pedido ainda não foi/)).not.toBeInTheDocument();
    expect(description).toBeInTheDocument();
    expect(description).toHaveValue("Câmeras do pátio");
    expect(screen.getByRole("textbox", { name: "Valor total" })).toHaveValue("2.080,00");
    expect(screen.getByText(/Comprado: Loja A, R\$ 2\.080,00/)).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Registrar conta a pagar" }));
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).toMatchObject({ purchase_request_id: "request-20", description: "Câmeras do pátio" });
  });

  const again = (overrides: Partial<PurchaseRequest> = {}) =>
    bought({
      version: 9,
      choice: aChoice({ quote_id: "cam-b", store_name: "Loja B", amount: 999900 }),
      bought: { bought_on: "2026-10-20", bought_by: "Ana" },
      ...overrides,
    });
  const CHANGED = "O pedido mudou enquanto você preenchia";
  const submit = () => screen.getByRole("button", { name: "Registrar conta a pagar" });

  async function openChanged(next: PurchaseRequest) {
    serveRequest(bought());
    const bodies = setup();
    const { queryClient } = open();
    const read = async (request: PurchaseRequest) => {
      serveRequest(request);
      await act(async () => {
        await queryClient.refetchQueries({ queryKey: purchaseRequestKeys.detail("request-20") });
        await new Promise((resolve) => setTimeout(resolve, 50));
      });
    };
    await fill();
    await read(next);
    return { bodies, read };
  }

  it.each([
    ["amount", again({ choice: aChoice({ quote_id: "cam-a", store_name: "Loja A", amount: 999900 }), bought: bought().bought }), /Comprado: Loja A, R\$ 9\.999,00, em 14\/10\/2026\.$/],
    ["store", again({ choice: aChoice({ quote_id: "cam-b", store_name: "Loja B", amount: 208000 }), bought: bought().bought }), /Comprado: Loja B, R\$ 2\.080,00, em 14\/10\/2026\.$/],
    ["date", again({ choice: bought().choice }), /Comprado: Loja A, R\$ 2\.080,00, em 20\/10\/2026\.$/],
    ["model", again({ choice: bought().choice, bought: bought().bought, quotes: bought().quotes?.map((quote) => ({ ...quote, model: "Modelo 9" })) }), /Comprado: Loja A, R\$ 2\.080,00, em 14\/10\/2026\.$/],
  ])("warns and holds the registration when the purchase was redone with another %s", async (_name, next, now) => {
    const { bodies } = await openChanged(next);
    const alert = within((await screen.findByText(CHANGED)).closest("[role=alert]") as HTMLElement);
    expect(alert.getByText(now)).toBeInTheDocument();
    expect(submit()).toBeDisabled();
    await userEvent.type(screen.getByRole("textbox", { name: "Descrição" }), "{Enter}");
    expect(bodies).toEqual([]);
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("takes the new amount, store and date into the fields", async () => {
    const { bodies } = await openChanged(again());
    await userEvent.click(await screen.findByRole("button", { name: "Usar os valores novos" }));
    expect(screen.queryByText(CHANGED)).not.toBeInTheDocument();
    expect(screen.getByRole("textbox", { name: "Valor total" })).toHaveFocus();
    expect(screen.getByRole("textbox", { name: "Valor total" })).toHaveValue("9.999,00");
    expect(screen.getByText(/a loja foi “Loja B”/)).toBeInTheDocument();
    await userEvent.click(submit());
    expect(await screen.findByText("Escolha o parceiro.")).toBeInTheDocument();
    expect(bodies).toEqual([]);
    await fill();
    await userEvent.click(submit());
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).toMatchObject({
      purchase_request_id: "request-20",
      partner_id: PARTNER_ID,
      installments: [{ due_on: "2026-10-20", amount: 999900 }],
    });
  });

  it("keeps the due date the clerk typed, and says at once that several installments no longer add up", async () => {
    serveRequest(bought());
    setup();
    const { queryClient } = open();
    const due = await screen.findByRole("textbox", { name: "Vencimento da parcela 1" });
    await userEvent.clear(due);
    await userEvent.type(due, "25/11/2026");
    await userEvent.click(screen.getByRole("button", { name: "Adicionar parcela" }));
    const amount = screen.getByRole("textbox", { name: "Valor da parcela 1" });
    await userEvent.clear(amount);
    await userEvent.type(amount, "108000");
    const second = screen.getByRole("textbox", { name: "Valor da parcela 2" });
    await userEvent.clear(second);
    await userEvent.type(second, "100000");
    const mismatch = /^A soma das parcelas deve ser igual a/;
    expect(screen.queryByText(mismatch)).not.toBeInTheDocument();
    serveRequest(again());
    await act(async () => {
      await queryClient.refetchQueries({ queryKey: purchaseRequestKeys.detail("request-20") });
    });
    await userEvent.click(await screen.findByRole("button", { name: "Usar os valores novos" }));
    expect(screen.getByRole("textbox", { name: "Vencimento da parcela 1" })).toHaveValue("25/11/2026");
    expect(screen.getByRole("textbox", { name: "Valor da parcela 1" })).toHaveValue("1.080,00");
    expect(screen.getByText(mismatch)).toHaveTextContent("R$ 9.999,00");
    expect(screen.getByRole("textbox", { name: "Valor total" })).toHaveFocus();
  });

  it("keeps the due date the clerk typed on a single installment, with the new amount", async () => {
    serveRequest(bought());
    setup();
    const { queryClient } = open();
    const due = await screen.findByRole("textbox", { name: "Vencimento da parcela 1" });
    await userEvent.clear(due);
    await userEvent.type(due, "25/11/2026");
    serveRequest(again());
    await act(async () => {
      await queryClient.refetchQueries({ queryKey: purchaseRequestKeys.detail("request-20") });
    });
    await userEvent.click(await screen.findByRole("button", { name: "Usar os valores novos" }));
    expect(due).toHaveValue("25/11/2026");
    expect(screen.getByRole("textbox", { name: "Valor da parcela 1" })).toHaveValue("9.999,00");
  });

  const STALE = "Atualize o pedido e tente de novo.";
  const refusing = (now: PurchaseRequest, reread = () => serveRequest(now)) => {
    const answers = [
      () => HttpResponse.json(errorJson("purchase_request_changed", STALE), { status: 422 }),
      () => HttpResponse.json({ data: aTitle() }, { status: 201 }),
    ];
    return setup(() => {
      reread();
      return (answers.shift() as () => Response)();
    });
  };

  it("rereads the request when the API says it changed, and the next press goes through when the purchase is the same", async () => {
    serveRequest(bought());
    const bodies = refusing(bought({ version: 9 }));
    open();
    await fill();
    await userEvent.click(submit());
    await waitFor(() => expect(submit()).toBeEnabled());
    expect(router.push).not.toHaveBeenCalled();
    expect(screen.queryByText(CHANGED)).not.toBeInTheDocument();
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
    await userEvent.click(submit());
    await waitFor(() => expect(router.push).toHaveBeenCalledWith(`${REQUEST}?despesa=lancada`));
    expect(bodies).toMatchObject([{ purchase_request_version: bought().version }, { purchase_request_version: 9 }]);
  });

  it("sends no version once the request can no longer be read, so the next press goes through", async () => {
    serveRequest(bought());
    const bodies = refusing(bought(), () =>
      server.use(
        mswHttp.get(`${API_URL}/purchase-requests/request-20`, () =>
          HttpResponse.json(errorJson("forbidden", "Você não tem permissão para esta ação."), { status: 403 }),
        ),
      ),
    );
    open();
    await fill();
    await userEvent.click(submit());
    await waitFor(() => expect(submit()).toBeEnabled());
    await userEvent.click(submit());
    await waitFor(() => expect(bodies).toHaveLength(2));
    expect(bodies).toMatchObject([{ purchase_request_version: bought().version }, { purchase_request_version: null }]);
  });

  it("shows the purchase the page had not seen when the API says it changed", async () => {
    serveRequest(bought());
    const bodies = refusing(again());
    open();
    await fill();
    await userEvent.click(submit());
    expect(await screen.findByText(CHANGED)).toBeInTheDocument();
    expect(submit()).toBeDisabled();
    await userEvent.click(screen.getByRole("button", { name: "Manter o que digitei" }));
    await userEvent.click(submit());
    await waitFor(() => expect(bodies).toHaveLength(2));
    expect(bodies[1]).toMatchObject({ purchase_request_version: 9, installments: [{ due_on: "2026-10-14", amount: 208000 }] });
  });

  it("registers the old values only after the choice to keep them, and asks again at another change", async () => {
    const { bodies, read } = await openChanged(again());
    await userEvent.click(await screen.findByRole("button", { name: "Manter o que digitei" }));
    expect(screen.getByText("Você manteve o que está no formulário.")).toBeInTheDocument();
    expect(submit()).toBeEnabled();
    await read(again({ version: 11, bought: { bought_on: "2026-10-21", bought_by: "Ana" } }));
    expect(submit()).toBeDisabled();
    await userEvent.click(screen.getByRole("button", { name: "Manter o que digitei" }));
    await userEvent.click(submit());
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).toMatchObject({ partner_id: PARTNER_ID, installments: [{ due_on: "2026-10-14", amount: 208000 }] });
  });

  it("keeps the form and the link when the permission to read the request is taken away", async () => {
    serveRequest(bought());
    const bodies = setup();
    const launch = ["title:create", "category:read", "partner:read"];
    function Page() {
      const [permissions, setPermissions] = useState([...launch, "purchase_request:read"]);
      return (
        <ActiveCompanyProvider value={{ company: aCompany(), membership: member(permissions) }}>
          <PayableCreateView />
          <button type="button" onClick={() => setPermissions(launch)}>
            Tirar
          </button>
        </ActiveCompanyProvider>
      );
    }
    renderPage(<Page />, { searchParams: "?pedido=request-20" });
    await fill();
    await userEvent.click(screen.getByRole("button", { name: "Tirar" }));
    expect(screen.queryByText(/o formulário abriu vazio/)).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Registrar conta a pagar" }));
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).toMatchObject({ purchase_request_id: "request-20", partner_id: PARTNER_ID });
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
