import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

import { setActiveCompanyId } from "@/lib/active-company";
import { ALREADY_SAVED_MESSAGE } from "@/lib/api/register-key";
import { errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { choose, describeRegisterRetries, finished, formAlert, lose, open, press, serveRegister, type } from "@/test/register-retries";

import { purchaseRequestKeys } from "../api/keys";
import type { PurchaseRequest } from "../api/purchase-requests";
import { aQuote, aRequest, quoting } from "../test/factories";
import { serveMe, serveNames } from "../test/helpers";
import { NewPurchaseRequestPage } from "./purchase-request-form";
import { QuoteDialog } from "./quote-dialog";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 60_000 });
configure({ asyncUtilTimeout: 8_000 });

const bare = quoting({ quotes: [], version: 0 });

function OpenQuote({ request = bare, task = null }: { request?: PurchaseRequest | null; task?: { id: string; title: string } | null }) {
  const [isOpen, setOpen] = useState(true);
  return <QuoteDialog request={request} task={task} open={isOpen} onOpenChange={setOpen} onRefresh={() => undefined} />;
}

const fillStore = async () => {
  await screen.findByRole("dialog");
  await userEvent.clear(screen.getByRole("combobox", { name: "Loja" }));
  await userEvent.type(screen.getByRole("combobox", { name: "Loja" }), "Loja B");
  await type("Preço por unidade, por saco", "4100");
};

const edit = () => type("Preço por unidade, por saco", "4200");

beforeEach(() => {
  resetNavigation();
  window.sessionStorage.clear();
  setActiveCompanyId("c1");
});

afterEach(() => vi.restoreAllMocks());

const serve = () => {
  serveMe("Ana");
  serveNames([]);
};

describeRegisterRetries([
  {
    path: "/purchase-requests",
    data: { data: aRequest({ id: "new-id", number: "014/2026" }) },
    page: <NewPurchaseRequestPage />,
    submit: "Registrar pedido",
    done: "Pedido 014/2026 registrado.",
    link: { name: "Ver pedidos de compra (abre em outra aba)", href: "/comercial/compras/pedidos" },
    detail: "/comercial/compras/pedidos/new-id",
    list: "/comercial/compras/pedidos",
    another: "Registrar e pedir outro",
    refreshed: [purchaseRequestKeys.all],
    serve,
    fill: async () => {
      await screen.findByRole("textbox", { name: "Item ou serviço" });
      await type("Item ou serviço", "Cimento");
      await type("Quantidade", "10");
      await choose("Unidade", "Saco");
    },
    edit: () => type("Quantidade", "11"),
  },
  {
    path: "/purchase-requests/{id}/quotes",
    data: { data: quoting({ quotes: [aQuote()] }) },
    page: <OpenQuote />,
    submit: "Salvar cotação",
    done: "Cotação registrada.",
    link: null,
    detail: null,
    list: null,
    another: null,
    refreshed: [purchaseRequestKeys.all],
    serve,
    fill: fillStore,
    edit,
  },
]);

it("keeps the choice of another quote in Registrar outro, and the next quote has its own key", async () => {
  serve();
  const world = serveRegister("/purchase-requests/{id}/quotes", { data: quoting({ quotes: [aQuote()] }) });
  open(<OpenQuote />);
  await fillStore();
  await lose(world, "Salvar cotação");
  await edit();
  await press("Salvar e adicionar outra");
  await press("Registrar outro");
  expect(await screen.findByText(/^Cotação da Loja B registrada\. Formulário limpo\./)).toBeInTheDocument();
  expect(screen.getByRole("dialog")).toBeInTheDocument();

  await fillStore();
  await press("Salvar cotação");
  await finished({ detail: null } as never);
  expect(new Set(world.sent.map((sent) => sent.key)).size).toBe(3);
});

it("takes the request as it is now before registering another quote", async () => {
  serve();
  const world = serveRegister("/purchase-requests/{id}/quotes", { data: quoting({ quotes: [aQuote()] }) });
  function Live() {
    const [request, setRequest] = useState(bare);
    const newer = () => setRequest(quoting({ quotes: [aQuote()], version: 7 }));
    return <QuoteDialog request={request} open onOpenChange={() => undefined} onRefresh={newer} />;
  }
  open(<Live />);
  await fillStore();
  await lose(world, "Salvar cotação");
  await edit();
  await press("Salvar cotação");
  await press("Registrar outro");
  await waitFor(() => expect(world.saved.size).toBe(2));
  expect(world.sent.map(({ body }) => body.version)).toEqual([0, 0, 7]);
});

it("sends the version of the first try when the quote is typed again over a newer request", async () => {
  serve();
  const world = serveRegister("/purchase-requests/{id}/quotes", { data: quoting({ quotes: [aQuote()] }) });
  const first = open(<OpenQuote />);
  await fillStore();
  await lose(world, "Salvar cotação");
  first.unmount();

  open(<OpenQuote request={quoting({ quotes: [aQuote()], version: 7 })} />);
  await fillStore();
  await press("Salvar cotação");
  await waitFor(() => expect(formAlert()).toHaveTextContent(ALREADY_SAVED_MESSAGE));
  expect(world.sent[1]).toEqual(world.sent[0]);
  expect(world.saved.size).toBe(1);
});

it("takes a new key and the version of now after the conflict of a quote that never arrived", async () => {
  serve();
  const path = "/purchase-requests/{id}/quotes";
  const world = serveRegister(path, { data: quoting({ quotes: [aQuote()] }) });
  const first = open(<OpenQuote />);
  await fillStore();
  await lose(world, "Salvar cotação");
  first.unmount();

  const sent: { key: string | null; version?: number | null }[] = [];
  server.use(
    http.post(path, async ({ request, response }) => {
      const { version } = await request.json();
      sent.push({ key: request.headers.get("Idempotency-Key"), version });
      return version === 7
        ? response(201).json({ data: quoting({ quotes: [aQuote()], version: 8 }) })
        : response.untyped(Response.json(errorBody("conflict", "O pedido mudou."), { status: 409 }));
    }),
  );
  open(<OpenQuote request={quoting({ quotes: [], version: 7 })} />);
  await fillStore();
  await press("Salvar cotação");
  expect(await screen.findByText("O pedido mudou.")).toBeInTheDocument();
  expect(sent).toEqual([{ key: world.sent[0].key, version: 0 }]);
  await press("Atualizar");
  expect(screen.queryByText("O pedido mudou.")).not.toBeInTheDocument();

  await press("Salvar cotação");
  await finished({ detail: null } as never);
  expect(sent[1].version).toBe(7);
  expect(sent[1].key).not.toBe(sent[0].key);
});

it("keeps one key per task for the first quote", async () => {
  serve();
  const world = serveRegister("/purchase-requests", { data: quoting() });
  const quoteOf = (id: string) => <OpenQuote request={null} task={{ id, title: "Cimento" }} />;
  const fill = async () => {
    await type("Quantidade", "10");
    await choose("Unidade", "Saco");
    await fillStore();
  };
  const first = open(quoteOf("t1"));
  const dialog = within(await screen.findByRole("dialog"));
  expect(dialog.getByRole("textbox", { name: "O que comprar" })).toHaveValue("Cimento");
  await fill();
  await lose(world, "Salvar cotação");
  first.unmount();
  open(quoteOf("t2"));
  await fill();
  await press("Salvar cotação");
  await waitFor(() => expect(world.sent).toHaveLength(2));
  expect(world.sent[1].key).not.toBe(world.sent[0].key);
});
