import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http as mswHttp, HttpResponse } from "msw";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { seriousAxeViolations } from "@/test/axe";
import { API_URL } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { DECIMAL_QUANTITY_MESSAGES } from "@/lib/units";

import { aChoice, aRequest, quoting } from "../test/factories";
import { BUYER, errorJson, renderPage, serveMe, serveNames, serveRequest } from "../test/helpers";
import { EditPurchaseRequestPage, NewPurchaseRequestPage } from "./purchase-request-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const media = vi.hoisted(() => ({ desktop: true }));
vi.mock("@/lib/use-media-query", () => ({ useMediaQuery: () => media.desktop }));
vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

function serveWrite(method: "post" | "patch", answer: unknown, status = 200) {
  const bodies: unknown[] = [];
  const path = method === "post" ? `${API_URL}/purchase-requests` : `${API_URL}/purchase-requests/:id`;
  server.use(
    mswHttp[method](path, async ({ request }) => {
      bodies.push(await request.json());
      return HttpResponse.json(answer as object, { status });
    }),
  );
  return bodies;
}

async function chooseUnit(user: ReturnType<typeof userEvent.setup>, unit: string) {
  await user.click(screen.getByRole("combobox", { name: "Unidade" }));
  await user.click(await screen.findByRole("option", { name: unit }));
}

describe("NewPurchaseRequestPage", () => {
  beforeEach(() => {
    media.desktop = true;
    resetNavigation();
    vi.useFakeTimers({ toFake: ["Date"] });
    vi.setSystemTime(new Date("2026-10-14T10:00:00-03:00"));
    serveMe("Zé (oficina)");
    serveNames();
  });

  it("renders on a phone with the 'another' button in the header and registers with it", async () => {
    media.desktop = false;
    const bodies = serveWrite("post", { data: aRequest({ number: "014/2026" }) }, 201);
    const user = userEvent.setup();
    renderPage(<NewPurchaseRequestPage />, { membership: BUYER });
    const item = await screen.findByRole("textbox", { name: "Item ou serviço" });
    expect(screen.getAllByRole("button", { name: "Registrar e pedir outro" })).toHaveLength(1);
    await user.type(item, "Disco de corte");
    await user.type(screen.getByRole("textbox", { name: "Quantidade" }), "5");
    await chooseUnit(user, "Peça");
    await user.click(screen.getByRole("button", { name: "Registrar e pedir outro" }));
    expect(await screen.findByText("Pedido 014/2026 registrado. Formulário limpo.")).toBeInTheDocument();
    expect(bodies).toHaveLength(1);
  });

  it("validates and registers the request (AC-1, AC-2)", async () => {
    const bodies = serveWrite("post", { data: aRequest({ id: "new-id" }) }, 201);
    const user = userEvent.setup();
    renderPage(<NewPurchaseRequestPage />, { membership: BUYER });

    const item = await screen.findByRole("textbox", { name: "Item ou serviço" });
    expect(screen.getByRole("combobox", { name: "Solicitado por" })).toHaveValue("Zé (oficina)");
    expect(await seriousAxeViolations()).toEqual([]);

    await user.click(screen.getByRole("button", { name: "Registrar pedido" }));
    expect(await screen.findByText("Informe o item ou o serviço.")).toBeInTheDocument();
    expect(screen.getByText("Informe uma quantidade maior que zero.")).toBeInTheDocument();

    await user.type(item, "Cimento CP-II 50 kg");
    await user.type(screen.getByRole("textbox", { name: "Quantidade" }), "10");
    await chooseUnit(user, "Saco");
    await user.click(screen.getByRole("button", { name: "Registrar pedido" }));

    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/comercial/compras/pedidos/new-id"));
    expect(bodies[0]).toEqual({ item: "Cimento CP-II 50 kg", quantity: "10", unit: "bag", requested_by: "Zé (oficina)" });
  });

  it("lists the 22 units in the user's order (AC-4)", async () => {
    const user = userEvent.setup();
    renderPage(<NewPurchaseRequestPage />, { membership: BUYER });
    await screen.findByRole("textbox", { name: "Item ou serviço" });
    await user.click(screen.getByRole("combobox", { name: "Unidade" }));
    const options = (await screen.findAllByRole("option")).map((option) => option.textContent);
    expect(options).toEqual([
      "Unidade", "Peça", "Par", "Jogo", "Caixa", "Pacote", "Fardo", "Saco", "Rolo", "Barra", "Lata",
      "Galão", "Balde", "Metro linear", "m²", "m³", "Litro", "Quilo", "Tonelada", "Hora", "Diária", "Serviço",
    ]);
  });

  it.each([
    ["m³", "cubic_meter"],
    ["Tonelada", "ton"],
  ])("registers Lenha without a stock product in %s (firewood AC-1, AC-2)", async (label, unit) => {
    const bodies = serveWrite("post", { data: aRequest({ id: "new-id" }) }, 201);
    const user = userEvent.setup();
    renderPage(<NewPurchaseRequestPage />, { membership: BUYER });
    await user.type(await screen.findByRole("textbox", { name: "Item ou serviço" }), "Lenha");
    await user.type(screen.getByRole("textbox", { name: "Quantidade" }), "12,5");
    await chooseUnit(user, label);
    await user.click(screen.getByRole("button", { name: "Registrar pedido" }));
    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/comercial/compras/pedidos/new-id"));
    expect(bodies[0]).toEqual({ item: "Lenha", quantity: "12.5", unit, requested_by: "Zé (oficina)" });
  });

  it("starts with no unit chosen, so each purchase picks m³ or Tonelada (firewood AC-2)", async () => {
    const user = userEvent.setup();
    renderPage(<NewPurchaseRequestPage />, { membership: BUYER });
    await user.type(await screen.findByRole("textbox", { name: "Item ou serviço" }), "Lenha");
    await user.type(screen.getByRole("textbox", { name: "Quantidade" }), "3");
    await user.click(screen.getByRole("button", { name: "Registrar pedido" }));
    expect(await screen.findByText(DECIMAL_QUANTITY_MESSAGES.unit)).toBeInTheDocument();
    expect(router.push).not.toHaveBeenCalled();
  });

  it("refuses a fourth decimal and a future date", async () => {
    const user = userEvent.setup();
    renderPage(<NewPurchaseRequestPage />, { membership: BUYER });
    await user.type(await screen.findByRole("textbox", { name: "Quantidade" }), "2,5555");
    await user.click(screen.getByRole("button", { name: "Mais detalhes (opcional)" }));
    const date = screen.getByRole("textbox", { name: "Data do pedido" });
    await user.clear(date);
    await user.type(date, "15/10/2026");
    await user.click(screen.getByRole("button", { name: "Registrar pedido" }));
    expect(await screen.findByText("Use no máximo 3 casas decimais.")).toBeInTheDocument();
    expect(screen.getByText("A data do pedido não pode ser futura.")).toBeInTheDocument();
  });

  it("shows the API's message under the field", async () => {
    serveWrite("post", errorJson("invalid", "Informe quem pediu.", "requested_by"), 422);
    const user = userEvent.setup();
    renderPage(<NewPurchaseRequestPage />, { membership: BUYER });
    await user.type(await screen.findByRole("textbox", { name: "Item ou serviço" }), "Cimento");
    await user.type(screen.getByRole("textbox", { name: "Quantidade" }), "1");
    await chooseUnit(user, "Saco");
    await user.click(screen.getByRole("button", { name: "Registrar pedido" }));
    expect(await screen.findByText("Informe quem pediu.")).toBeInTheDocument();
  });

  it("registers and clears the form for another request", async () => {
    const bodies = serveWrite("post", { data: aRequest({ number: "013/2026" }) }, 201);
    const user = userEvent.setup();
    renderPage(<NewPurchaseRequestPage />, { membership: BUYER });
    const item = await screen.findByRole("textbox", { name: "Item ou serviço" });
    await user.type(item, "Disco de corte");
    await user.type(screen.getByRole("textbox", { name: "Quantidade" }), "5");
    await chooseUnit(user, "Peça");
    await user.click(screen.getByRole("button", { name: "Registrar e pedir outro" }));

    expect(await screen.findByText("Pedido 013/2026 registrado. Formulário limpo.")).toBeInTheDocument();
    expect(item).toHaveValue("");
    expect(screen.getByRole("combobox", { name: "Solicitado por" })).toHaveValue("Zé (oficina)");
    expect(router.push).not.toHaveBeenCalled();
    expect(bodies).toHaveLength(1);
  });
});

describe("EditPurchaseRequestPage", () => {
  beforeEach(() => {
    resetNavigation();
    vi.useFakeTimers({ toFake: ["Date"] });
    vi.setSystemTime(new Date("2026-10-14T10:00:00-03:00"));
    serveMe();
    serveNames();
  });

  it("sends only what changed, with the version", async () => {
    serveRequest(aRequest());
    const bodies = serveWrite("patch", { data: aRequest({ requested_by: "Zé", version: 4 }) });
    const user = userEvent.setup();
    renderPage(<EditPurchaseRequestPage id="request-12" />, { membership: BUYER });

    expect(await screen.findByRole("heading", { level: 1, name: "Editar pedido 012/2026" })).toBeInTheDocument();
    const who = screen.getByRole("combobox", { name: "Solicitado por" });
    await user.clear(who);
    await user.type(who, "Zé");
    await user.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(bodies[0]).toEqual({ requested_by: "Zé", version: 3 }));
    expect(router.push).toHaveBeenCalledWith("/comercial/compras/pedidos/request-12");
  });

  it("locks the item once a store is chosen and fixes who bought after the purchase (AC-12)", async () => {
    serveRequest(
      quoting({ status: "bought", choice: aChoice(), bought: { bought_on: "2026-10-14", bought_by: "Marquinho" } }),
    );
    renderPage(<EditPurchaseRequestPage id="request-12" />, { membership: BUYER });
    expect(
      await screen.findByText("O pedido já foi comprado. Desfaça a compra no pedido para mudar o item e a quantidade."),
    ).toBeInTheDocument();
    expect(screen.queryByRole("textbox", { name: "Item ou serviço" })).not.toBeInTheDocument();
    expect(screen.getByRole("heading", { name: "A compra" })).toBeInTheDocument();
    expect(screen.getByRole("combobox", { name: "Quem comprou" })).toHaveValue("Marquinho");
  });

  it("shows a conflict with Atualizar", async () => {
    serveRequest(aRequest());
    serveWrite("patch", errorJson("conflict", "O pedido mudou enquanto você editava."), 409);
    const user = userEvent.setup();
    renderPage(<EditPurchaseRequestPage id="request-12" />, { membership: BUYER });
    const notes = await screen.findByRole("textbox", { name: /Observações/ });
    await user.type(notes, "Urgente");
    await user.click(screen.getByRole("button", { name: "Salvar" }));
    const alert = await screen.findByRole("alert");
    expect(within(alert).getByText("O pedido mudou enquanto você editava.")).toBeInTheDocument();
    expect(within(alert).getByText("Ao atualizar, o que você digitou se perde.")).toBeInTheDocument();
    expect(within(alert).getByRole("button", { name: "Atualizar" })).toBeInTheDocument();
  });

  it("shows a canceled request read-only", async () => {
    serveRequest(aRequest({ status: "canceled" }));
    renderPage(<EditPurchaseRequestPage id="request-12" />, { membership: BUYER });
    expect(await screen.findByText("O pedido está cancelado e não pode mais mudar.")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Salvar" })).not.toBeInTheDocument();
  });
});
