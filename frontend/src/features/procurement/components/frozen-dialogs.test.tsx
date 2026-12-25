import { act, configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http as mswHttp, HttpResponse } from "msw";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { API_URL } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";

import type { PurchaseRequest } from "../api/purchase-requests";
import { CAMERA_QUOTES, aMark, cameras } from "../test/factories";
import { BUYER, errorJson, renderPage, serveMe, serveNames, servePost, serveSettings } from "../test/helpers";
import { PurchaseRequestPage } from "./purchase-request-page";
import { TaskQuotes } from "./task-quotes";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);
vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const dearer = (overrides: Partial<PurchaseRequest> = {}) =>
  cameras({
    version: 9,
    quotes: CAMERA_QUOTES.map((quote) => (quote.id === "cam-a" ? { ...quote, product_unit_price: 50000, total: 408000 } : quote)),
    ...overrides,
  });

function serve(read: () => PurchaseRequest) {
  server.use(
    mswHttp.get(`${API_URL}/purchase-requests/request-20`, () => HttpResponse.json({ data: read() })),
    mswHttp.get(`${API_URL}/purchase-requests`, () =>
      HttpResponse.json({ data: [{ ...read(), quotes_count: 3 }], meta: { page: 1, per_page: 100, total: 1 } }),
    ),
  );
}

const CONFLICT = { status: 409, body: errorJson("conflict", "Este registro foi alterado por outra pessoa.") };
const TASK = <TaskQuotes task={{ id: "task-1", title: "Cotação das câmeras" }} isOpen responsible={false} />;
const REQUEST = <PurchaseRequestPage id="request-20" />;
const text = (element: HTMLElement) => (element.textContent ?? "").replaceAll("\u00a0", " ");

describe("a dialog open while someone else changes the request", () => {
  let current: PurchaseRequest;

  beforeEach(() => {
    resetNavigation();
    vi.spyOn(notify, "success");
    vi.spyOn(notify, "error");
    serveMe("Ana");
    serveNames();
    serveSettings(false);
    current = cameras({ mark: aMark() });
    serve(() => current);
  });

  it.each([
    ["the task page", TASK, "Transformar em compra"],
    ["the request page", REQUEST, "Marcar compra na Loja A"],
  ])("confirms the version of the total it shows, in the purchase of %s", async (_name, ui, button) => {
    const { queryClient } = renderPage(ui, { membership: BUYER });
    await userEvent.click(await screen.findByRole("button", { name: button }));
    const dialog = await screen.findByRole("dialog", { name: "Marcar compra na Loja A?" });
    const recorded = servePost("buy", CONFLICT);
    current = dearer({ mark: aMark() });
    await act(() => queryClient.refetchQueries());

    expect(text(dialog)).toContain("R$ 2.080,00");
    expect(text(dialog)).not.toContain("R$ 4.080,00");
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Por que não escolheu o menor preço?" }), "Entrega antes");
    await waitFor(() => expect(within(dialog).getByRole("combobox", { name: "Quem comprou" })).toHaveValue("Ana"));
    await userEvent.click(within(dialog).getByRole("button", { name: "Marcar compra" }));
    await waitFor(() => expect(recorded.bodies).toHaveLength(1));
    expect(recorded.bodies[0]).toMatchObject({ quote_id: "cam-a", version: 3 });
  });

  it("chooses the total it shows, and keeps the reason after Atualizar", async () => {
    current = cameras();
    const { queryClient } = renderPage(TASK, { membership: BUYER });
    await userEvent.click(await screen.findByRole("button", { name: "Escolher Loja A" }));
    const dialog = await screen.findByRole("dialog", { name: "Escolher Loja A?" });
    const refused = servePost("mark", CONFLICT);
    current = dearer();
    await act(() => queryClient.refetchQueries());
    expect(text(dialog)).toContain("R$ 2.080,00");
    await userEvent.type(within(dialog).getByRole("textbox"), "Entrega antes");
    await userEvent.click(within(dialog).getByRole("button", { name: "Escolher esta" }));
    await userEvent.click(await within(dialog).findByRole("button", { name: "Atualizar" }));
    expect(refused.bodies).toEqual([{ quote_id: "cam-a", reason: "Entrega antes", version: 3 }]);

    expect(await within(dialog).findByText("O pedido mudou. O que você digitou continua aqui.")).toBeInTheDocument();
    expect(text(dialog)).toContain("R$ 4.080,00");
    expect(within(dialog).getByRole("textbox")).toHaveValue("Entrega antes");
    const accepted = servePost("mark", dearer({ version: 10, mark: aMark() }));
    await userEvent.click(within(dialog).getByRole("button", { name: "Escolher esta" }));
    await waitFor(() => expect(accepted.bodies).toEqual([{ quote_id: "cam-a", reason: "Entrega antes", version: 9 }]));
  });

  it("uses the quote as it is now when the dialog opens from an open sheet", async () => {
    current = cameras();
    const { queryClient } = renderPage(TASK, { membership: BUYER });
    await userEvent.click(await screen.findByRole("button", { name: "Loja A" }));
    const sheet = await screen.findByRole("dialog", { name: "Loja A" });
    current = dearer();
    await act(() => queryClient.refetchQueries());
    expect(text(sheet)).toContain("R$ 4.080,00");
    await userEvent.click(within(sheet).getByRole("button", { name: "Escolher esta" }));
    expect(text(await screen.findByRole("dialog", { name: "Escolher Loja A?" }))).toContain("R$ 4.080,00");
  });

  it("leaves the focus where the member types a quote", async () => {
    const { queryClient } = renderPage(TASK, { membership: BUYER });
    await userEvent.click(await screen.findByRole("button", { name: "Adicionar cotação" }));
    const dialog = within(await screen.findByRole("dialog", { name: "Adicionar cotação" }));
    const model = dialog.getByRole("textbox", { name: /^Produto ou modelo/ });
    await userEvent.type(model, "Mode");
    current = dearer();
    await act(() => queryClient.refetchQueries());
    expect(model).toHaveFocus();
    await userEvent.keyboard("lo 9");
    expect(model).toHaveValue("Modelo 9");
    expect(dialog.getByRole("combobox", { name: "Loja" })).toHaveValue("");
  });

  it("keeps the typed quote after Atualizar, takes the other changes and shows them", async () => {
    renderPage(TASK, { membership: BUYER });
    await userEvent.click(await screen.findByRole("button", { name: "Loja A" }));
    await userEvent.click(await screen.findByRole("button", { name: "Corrigir cotação" }));
    const element = await screen.findByRole("dialog", { name: "Corrigir cotação" });
    const dialog = within(element);
    const sent: unknown[] = [];
    server.use(
      mswHttp.patch(`${API_URL}/purchase-requests/request-20/quotes/cam-a`, async ({ request }) => {
        sent.push(await request.json());
        return sent.length === 1
          ? HttpResponse.json(CONFLICT.body, { status: 409 })
          : HttpResponse.json({ data: dearer({ version: 10 }) });
      }),
    );
    const model = dialog.getByRole("textbox", { name: /^Produto ou modelo/ });
    await userEvent.clear(model);
    await userEvent.type(model, "Modelo 7");
    current = dearer();
    await userEvent.click(dialog.getByRole("button", { name: "Salvar" }));
    await userEvent.click(await dialog.findByRole("button", { name: "Atualizar" }));

    expect(await dialog.findByText("O pedido mudou. O que você digitou continua aqui.")).toBeInTheDocument();
    expect(text(element)).toContain("Preço por unidadeR$ 500,00");
    expect(model).toHaveValue("Modelo 7");
    expect(dialog.getByRole("textbox", { name: /^Preço por unidade/ })).toHaveValue("500,00");
    await userEvent.click(dialog.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(sent).toHaveLength(2));
    expect(sent).toEqual([
      { model: "Modelo 7", version: 3 },
      { model: "Modelo 7", version: 9 },
    ]);
  });

  it("ends a removal refused by a conflict, and the next one sends the new version", async () => {
    renderPage(REQUEST, { membership: BUYER });
    const versions: (string | null)[] = [];
    server.use(
      mswHttp.delete(`${API_URL}/purchase-requests/request-20/quotes/cam-a`, ({ request }) => {
        versions.push(new URL(request.url).searchParams.get("version"));
        return versions.length === 1
          ? HttpResponse.json(CONFLICT.body, { status: 409 })
          : HttpResponse.json({ data: dearer({ version: 10 }) });
      }),
    );
    const remove = async () => {
      await userEvent.click(await screen.findByRole("button", { name: "Ações da cotação Loja A" }));
      await userEvent.click(await screen.findByRole("menuitem", { name: "Remover cotação" }));
      return within(await screen.findByRole("alertdialog", { name: "Remover a cotação da Loja A?" }));
    };
    const dialog = await remove();
    current = dearer();
    await userEvent.click(dialog.getByRole("button", { name: "Remover" }));
    expect(await dialog.findByText("Este registro foi alterado por outra pessoa.")).toBeInTheDocument();
    expect(dialog.queryByRole("button", { name: "Remover" })).not.toBeInTheDocument();
    await userEvent.click(dialog.getByRole("button", { name: "Fechar" }));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    await waitFor(() => expect(text(document.body)).toContain("R$ 4.080,00"));
    await userEvent.click((await remove()).getByRole("button", { name: "Remover" }));
    await waitFor(() => expect(versions).toEqual(["3", "9"]));
  });
});
