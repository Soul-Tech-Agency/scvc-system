import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import type { OnUrlUpdateFunction } from "nuqs/adapters/testing";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { formatCalendarDate } from "@/lib/formatters";
import { notify } from "@/lib/notify";
import { todayInBrasilia } from "@/lib/period";
import { invoiceKeys } from "@/lib/records/invoices";
import { seriousAxeViolations } from "@/test/axe";
import { aCompany, aPartner, aProduct, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { ALREADY_SAVED, LOST, formAlert, serveRegister } from "@/test/register-retries";
import { restrictedTo } from "@/test/render";

import type { InputPurchaseDraft } from "../api/input-purchases";
import {
  DIESEL_ID,
  EXPENSE_ID,
  INPUT_PURCHASE_ID,
  PARTNER_ID,
  PURCHASE_ID,
  aCategory,
  anAccount,
  anInputPurchase,
  someSettings,
} from "../test/factories";
import { renderPage, serveAccounts, serveCategories, servePartners, serveProducts } from "../test/helpers";
import {
  FERTILIZER_ID,
  NOTE_ID,
  aDieselItem,
  aSuppliesItem,
  anInputPurchaseDraft,
} from "../test/input-purchase-draft";
import { InputPurchaseFormPage } from "./input-purchase-form";
import { InputPurchaseFromNotePage } from "./input-purchase-from-note";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 60_000 });
configure({ asyncUtilTimeout: 5_000 });

const FILLED = "Preenchido pela nota 5120. Confira antes de registrar: nada foi salvo ainda.";
const WEIGHED =
  "Se esta carga passou na balança e o ticket já entrou no estoque, tire o ticket do estoque antes: senão ela entra duas vezes.";
const NOTE_PAGE = `/fiscal/notas/${NOTE_ID}`;
const SAVED_PAGE = `/financeiro/compras-de-insumos/${INPUT_PURCHASE_ID}`;
const SUBMIT = "Registrar compra de insumos";
const OTHER_PARTNER_ID = "01960000-0000-7000-8000-0000000000ba";
const TICKET_ID = "01960000-0000-7000-8000-000000000801";
const SEED_ID = "01960000-0000-7000-8000-0000000000da";
const USED = "Esta nota já tem uma compra. Para usar a nota de novo, estorne a compra.";
const REPEATED = "Este parceiro já tem um registro com este valor, perto da data da nota. Confira antes de salvar.";
const CREATES_ONLY = ["input_purchase:create", "invoice:read", "partner:read", "product:read", "category:read"];

type Refusal = { status: 403 | 404 | 409 | 422 | 502; code: string; message: string } & Record<string, unknown>;

const isRefusal = (answer: InputPurchaseDraft | Refusal): answer is Refusal => "status" in answer;

function refusalJson({ status, code, message, ...extras }: Refusal) {
  return Response.json({ error: { ...errorBody(code, message).error, ...extras } }, { status });
}

function setup(
  read: InputPurchaseDraft | Refusal | (() => InputPurchaseDraft | Refusal) = anInputPurchaseDraft(),
  { receipts = false }: { receipts?: boolean } = {},
) {
  servePartners([
    aPartner({ id: PARTNER_ID, name: "Fornecedor Exemplo", types: ["supplier"] }),
    aPartner({ id: OTHER_PARTNER_ID, name: "Maria Exemplo", types: ["supplier"] }),
  ]);
  serveProducts([
    aProduct({ id: FERTILIZER_ID, name: "Fertilizante 04-14-08", category: "fertilizer", subcategory: null }),
    aProduct({ id: DIESEL_ID, name: "Diesel S10", category: "fuel", subcategory: "diesel_s10", unit: "liter" }),
    aProduct({ id: SEED_ID, name: "Semente Exemplo", category: "seed", subcategory: null, package_grams: 20_000 }),
  ]);
  serveCategories([aCategory({ name: "Insumos" })]);
  serveAccounts([anAccount()]);
  const world = { reads: 0, bodies: [] as Record<string, unknown>[] };
  server.use(
    http.get("/finance/settings", ({ response }) =>
      response.untyped(Response.json({ data: { ...someSettings(), input_receipts_active: receipts } })),
    ),
    http.get("/invoices/{id}/input-purchase-draft", ({ response }) => {
      world.reads += 1;
      const answer = typeof read === "function" ? read() : read;
      return isRefusal(answer) ? response.untyped(refusalJson(answer)) : response(200).json({ data: answer });
    }),
    http.post("/input-purchases", async ({ request, response }) => {
      const body = (await request.json()) as unknown as Record<string, unknown>;
      world.bodies.push(body);
      return response(201).json({ data: anInputPurchase({ awaits_delivery: body.awaits_delivery === true }) });
    }),
  );
  return world;
}

function refuseRegister(refusal: Refusal) {
  server.use(http.post("/input-purchases", ({ response }) => response.untyped(refusalJson(refusal))));
}

const open = (options: Parameters<typeof renderPage>[1] = {}) =>
  renderPage(<InputPurchaseFromNotePage noteId={NOTE_ID} />, options);

const plain = (element: Element | null) => (element?.textContent ?? "").replace(/\u00a0/g, " ");
const picker = (name: string) => screen.getByRole("combobox", { name });
const box = (name: string) => screen.getByRole("textbox", { name });
const press = (name: string) => userEvent.click(screen.getByRole("button", { name }));
const difference = () => screen.queryByText(/^O total da nota é/, { ignore: "[role=status]" });

async function choose(field: string, option: string) {
  await userEvent.click(picker(field));
  await userEvent.click(await screen.findByRole("option", { name: new RegExp(`^${option}`) }));
}

async function retype(name: string, text: string) {
  await userEvent.clear(box(name));
  await userEvent.type(box(name), text);
}

async function filled() {
  await screen.findByText(FILLED);
  await waitFor(() => expect(picker("Fornecedor")).toHaveTextContent("Fornecedor Exemplo"));
}

async function addFreight() {
  await userEvent.click(screen.getByRole("radio", { name: "Na mesma nota" }));
  await userEvent.type(box("Valor do frete"), "50000");
}

async function readyToRegister() {
  await filled();
  await choose("Categoria", "Insumos");
  await addFreight();
}

beforeEach(() => resetNavigation());

describe("Registrar compra de insumos opened from a note", () => {
  it("fills what the note says and leaves the category and the freight to the person (AC-2 to AC-5)", async () => {
    const world = setup();
    open();
    await filled();
    await waitFor(() => expect(picker("Produto do item 1")).toHaveTextContent("Fertilizante 04-14-08"));
    expect(picker("Produto do item 2")).toHaveTextContent("Diesel S10");
    expect(box("Data da compra")).toHaveValue("12/03/2026");
    expect(screen.getByText("5120")).toBeInTheDocument();
    expect(screen.queryByRole("textbox", { name: /^Nota/ })).not.toBeInTheDocument();
    expect(picker("Categoria")).toHaveTextContent("Escolha a categoria");
    expect(picker("Categoria")).toHaveFocus();
    expect(box("Quantidade do item 1")).toHaveValue("10000");
    expect(box("Quantidade do item 2")).toHaveValue("1000");
    expect(box("Custo total do item 1")).toHaveValue("25.000,00");
    expect(box("Custo total do item 2")).toHaveValue("6.000,00");
    expect(plain(screen.getByText(/^Na nota: FERTILIZANTE/))).toBe(
      "Na nota: FERTILIZANTE 04-14-08, 10 TON a R$ 2.500,00.",
    );
    expect(plain(screen.getByText(/^Na nota: OLEO/))).toBe("Na nota: OLEO DIESEL S10, 1.000 L a R$ 6,00.");
    for (const field of [picker("Produto do item 1"), box("Quantidade do item 1"), box("Custo total do item 1")]) {
      expect(field).toHaveAccessibleDescription(/Na nota: FERTILIZANTE 04-14-08/);
    }
    expect(screen.getByRole("radio", { name: "Sem frete" })).toBeChecked();
    expect(box("Vencimento da parcela 1")).toHaveValue("12/04/2026");
    expect(box("Valor da parcela 2")).toHaveValue("15.750,00");
    expect(screen.queryByRole("group", { name: "O insumo já chegou?" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Registrar e adicionar outra" })).not.toBeInTheDocument();
    expect(await seriousAxeViolations()).toEqual([]);
    expect(world.bodies).toEqual([]);
  });

  it("shows the difference, refuses parcelas that don't close, and registers once the freight is typed (AC-6)", async () => {
    const world = setup();
    open();
    await filled();
    await choose("Categoria", "Insumos");
    expect(plain(difference())).toBe(
      "O total da nota é R$ 31.500,00: R$ 500,00 a mais que esta compra. Confira frete, desconto e impostos.",
    );
    await press(SUBMIT);
    expect(await screen.findByText(/^A soma das parcelas deve ser igual a/)).toBeInTheDocument();
    expect(world.bodies).toEqual([]);

    await addFreight();
    expect(difference()).not.toBeInTheDocument();
    await press(SUBMIT);
    await waitFor(() => expect(router.replace).toHaveBeenCalledWith(SAVED_PAGE));
    expect(router.push).not.toHaveBeenCalled();
    expect(world.bodies).toEqual([
      {
        supplier_id: PARTNER_ID,
        purchased_on: "2026-03-12",
        category_id: EXPENSE_ID,
        invoice_number: "5120",
        items: [
          { product_id: FERTILIZER_ID, quantity: 10_000_000, cost: 2_500_000 },
          { product_id: DIESEL_ID, quantity: 1_000_000, cost: 600_000 },
        ],
        freight: { value: 50_000 },
        installments: [
          { due_on: "2026-04-12", amount: 1_575_000 },
          { due_on: "2026-05-12", amount: 1_575_000 },
        ],
        fiscal_invoice_id: NOTE_ID,
      },
    ]);
    expect(world.reads).toBe(1);
  });

  it("opens one parcela of the items' total for a note without duplicatas", async () => {
    setup(anInputPurchaseDraft({ installments: [] }));
    open();
    await filled();
    expect(box("Vencimento da parcela 1")).toHaveValue("12/03/2026");
    expect(box("Valor da parcela 1")).toHaveValue("31.000,00");
    await addFreight();
    await waitFor(() => expect(box("Valor da parcela 1")).toHaveValue("31.500,00"));
  });

  it("fills the quantity when the product is chosen, and again when it changes (AC-3, AC-4)", async () => {
    setup(
      anInputPurchaseDraft({
        items: [aSuppliesItem({ product: null, quantities: { kilogram: 10_000_000, liter: 9_000_000, unit: null } })],
      }),
    );
    open();
    await filled();
    expect(picker("Produto do item 1")).toHaveTextContent("Escolha o produto");
    expect(box("Quantidade do item 1")).toHaveValue("");
    expect(plain(screen.getByText(/^Na nota: FERTILIZANTE/))).toBe(
      "Na nota: FERTILIZANTE 04-14-08, 10 TON a R$ 2.500,00, NCM 3105.20.00.",
    );
    await choose("Produto do item 1", "Fertilizante");
    await waitFor(() => expect(box("Quantidade do item 1")).toHaveValue("10000"));
    await choose("Produto do item 1", "Diesel");
    await waitFor(() => expect(box("Quantidade do item 1")).toHaveValue("9000"));
  });

  it("keeps the quantity that was typed when the other product has the same unit", async () => {
    setup(anInputPurchaseDraft({ items: [aSuppliesItem()] }));
    open();
    await filled();
    await retype("Quantidade do item 1", "9500");
    await choose("Produto do item 1", "Semente");
    await waitFor(() => expect(picker("Produto do item 1")).toHaveTextContent("Semente Exemplo"));
    expect(box("Quantidade do item 1")).toHaveValue("9500");
  });

  it("never reads a saca of supplies as 60 kg, and says what the note has (AC-4)", async () => {
    setup(
      anInputPurchaseDraft({
        items: [
          aSuppliesItem({
            description: "SEMENTE DE SOJA",
            unit: "SC",
            quantity: "40",
            product: { id: SEED_ID, name: "Semente Exemplo", unit: "kilogram" },
            quantities: { kilogram: null, liter: null, unit: null },
          }),
        ],
      }),
    );
    open();
    await filled();
    expect(box("Quantidade do item 1")).toHaveValue("");
    expect(screen.getByText("A nota traz 40 SC. Digite a quantidade em kg.")).toBeInTheDocument();
    const packages = await screen.findByRole("textbox", { name: /^Embalagens de 20\skg do item 1/ });
    await userEvent.type(packages, "40");
    expect(box("Quantidade do item 1")).toHaveValue("800");
  });

  it("removes an item that isn't for the stock, and says so (AC-7)", async () => {
    const world = setup();
    open();
    await filled();
    await press("Remover o item 1");
    await waitFor(() => expect(picker("Produto do item 1")).toHaveTextContent("Diesel S10"));
    await waitFor(() => expect(picker("Produto do item 1")).toHaveFocus());
    expect(await screen.findByText("Item 1 removido.")).toHaveAttribute("role", "status");
    expect(screen.queryByText(/^Na nota: FERTILIZANTE/)).not.toBeInTheDocument();
    expect(screen.getByText(/^Na nota: OLEO DIESEL/)).toBeInTheDocument();
    expect(plain(difference())).toContain("R$ 25.500,00 a mais que esta compra");
    expect(screen.queryByRole("button", { name: /^Remover o item/ })).not.toBeInTheDocument();
    await press("Adicionar item");
    expect(screen.getAllByText(/^Na nota:/)).toHaveLength(1);
    expect(difference()).not.toBeInTheDocument();
    expect(world.bodies).toEqual([]);
  });

  it("keeps each line's values, note and error when one before it is removed", async () => {
    setup(
      anInputPurchaseDraft({
        items: [
          aSuppliesItem({ description: "ITEM A", cost: 100_000 }),
          aSuppliesItem({ description: "ITEM B", cost: 200_000 }),
          aDieselItem({ description: "ITEM C", cost: 300_000 }),
        ],
      }),
    );
    open();
    await filled();
    await userEvent.clear(box("Quantidade do item 3"));
    await press(SUBMIT);
    await waitFor(() => expect(box("Quantidade do item 3")).toHaveAccessibleDescription(/Informe a quantidade\./));
    await press("Remover o item 2");
    await waitFor(() => expect(picker("Produto do item 2")).toHaveTextContent("Diesel S10"));
    await waitFor(() => expect(picker("Produto do item 2")).toHaveFocus());
    await waitFor(() => expect(box("Quantidade do item 2")).toHaveAccessibleDescription(/Informe a quantidade\./));
    expect(box("Custo total do item 2")).toHaveAccessibleDescription(/Na nota: ITEM C/);
    expect(box("Custo total do item 2")).toHaveValue("3.000,00");
    expect(box("Custo total do item 1")).toHaveValue("1.000,00");
    expect(plain(screen.getByText(/^Total da compra/, { ignore: "[role=status]" }))).toBe("Total da compra: R$ 4.000,00");
  });

  it("says that an item of grain belongs to the grain purchase (AC-7)", async () => {
    setup(anInputPurchaseDraft({ items: [aSuppliesItem({ product: null, is_grain: true }), aDieselItem()] }));
    open();
    await filled();
    expect(screen.getByText("É grão: use a compra de grão.")).toBeInTheDocument();
    expect(picker("Produto do item 1")).toHaveTextContent("Escolha o produto");
  });

  it.each([
    ["none", "pdf_typed", "Sem XML"],
    ["unreadable", "xml", null],
  ])("opens one empty line when the items are %s (AC-8)", async (items_state, source, mark) => {
    setup(anInputPurchaseDraft({ items_state, items: [], note: { source } }));
    open();
    await filled();
    const notice = screen.getByText(FILLED).closest('[role="status"]');
    expect(plain(notice)).toContain("Os itens desta nota não puderam ser lidos. Total da nota: R$ 31.500,00.");
    expect(screen.queryAllByText("Sem XML")).toHaveLength(mark ? 1 : 0);
    expect(picker("Produto do item 1")).toHaveTextContent("Escolha o produto");
    expect(screen.queryByRole("combobox", { name: "Produto do item 2" })).not.toBeInTheDocument();
    expect(box("Valor da parcela 1")).toHaveValue("15.750,00");
    expect(difference()).not.toBeInTheDocument();
    await userEvent.type(box("Custo total do item 1"), "3100000");
    expect(plain(difference())).toContain("R$ 500,00 a mais que esta compra");
  });

  it("dates a note of a closed month today, and says why (AC-18)", async () => {
    setup(anInputPurchaseDraft({ note: { late: true } }));
    open();
    await filled();
    expect(box("Data da compra")).toHaveValue(formatCalendarDate(todayInBrasilia()));
    expect(
      screen.getByText("A nota é de 12/03/2026. O mês 03/2026 está fechado: a compra sai com a data de hoje."),
    ).toBeInTheDocument();
  });

  it.each([
    ["invoice", false, "A mercadoria desta nota vem depois, em outras notas. Registrada agora, ela entra inteira no estoque."],
    ["invoice", true, "A mercadoria desta nota vem depois, em outras notas."],
    [
      "trip",
      false,
      "Esta nota é uma entrega de uma venda para entrega futura: o valor já faz parte dessa venda. Para a dívida não entrar duas vezes, ela não vira conta. Se a compra ainda não está no sistema, registre a compra.",
    ],
  ])("warns about a future delivery: %s, receipts on: %s (AC-14)", async (future_delivery, receipts, text) => {
    setup(anInputPurchaseDraft({ future_delivery }), { receipts });
    open();
    await filled();
    expect(await screen.findByText(text)).toBeInTheDocument();
  });

  it("asks whether the goods came while the receipts are on, and sends the answer (AC-2)", async () => {
    const world = setup(undefined, { receipts: true });
    open();
    await readyToRegister();
    const group = await screen.findByRole("group", { name: "O insumo já chegou?" });
    for (const radio of within(group).getAllByRole("radio")) expect(radio).not.toBeChecked();
    await press(SUBMIT);
    expect(await screen.findByText("Informe se o insumo já chegou.")).toBeInTheDocument();
    expect(world.bodies).toEqual([]);
    await userEvent.click(within(group).getByRole("radio", { name: "Ainda não chegou" }));
    await press(SUBMIT);
    await waitFor(() => expect(router.replace).toHaveBeenCalledWith(SAVED_PAGE));
    expect(world.bodies[0]).toMatchObject({ awaits_delivery: true, fiscal_invoice_id: NOTE_ID });
  });

  it("warns about the scale in a grain merchant, and works without that in a farm (AC-12)", async () => {
    setup();
    const { unmount } = open();
    await filled();
    expect(screen.getByText(WEIGHED)).toBeInTheDocument();
    unmount();

    const world = setup();
    open({ company: aCompany({ kind: "farm" }) });
    await readyToRegister();
    expect(screen.queryByText(WEIGHED)).not.toBeInTheDocument();
    await press(SUBMIT);
    await waitFor(() => expect(world.bodies).toHaveLength(1));
  });

  it("brings nothing of a note to another note nor to a blank purchase", async () => {
    setup();
    const first = open();
    await readyToRegister();
    first.unmount();

    setup(anInputPurchaseDraft({ note: { number: "77" }, supplier: null, items: [aDieselItem()], installments: [] }));
    const second = open();
    await screen.findByText(/^Preenchido pela nota 77\./);
    expect(picker("Fornecedor")).toHaveTextContent("Escolha o parceiro");
    expect(picker("Categoria")).toHaveTextContent("Escolha a categoria");
    expect(screen.getByRole("radio", { name: "Sem frete" })).toBeChecked();
    second.unmount();

    renderPage(<InputPurchaseFormPage />);
    expect(screen.getByRole("textbox", { name: "Nota (opcional)" })).toHaveValue("");
    expect(picker("Fornecedor")).toHaveTextContent("Escolha o parceiro");
    expect(box("Custo total do item 1")).toHaveValue("");
    expect(screen.queryByText(/^Preenchido pela nota/)).not.toBeInTheDocument();
  });

  it("opens every item of a long note", async () => {
    const items = Array.from({ length: 60 }, (_, index) =>
      aDieselItem({ description: `ITEM ${index + 1}`, product: null, cost: 1_000 }),
    );
    setup(anInputPurchaseDraft({ items }));
    open();
    await filled();
    expect(screen.getAllByText(/^Na nota: ITEM \d+,/)).toHaveLength(60);
  });
});

describe("The supplier of a note that nobody registered", () => {
  it("says who issued it, and registers the partner in another tab, on the way back here (AC-2)", async () => {
    setup(anInputPurchaseDraft({ supplier: null }));
    open();
    await screen.findByText(FILLED);
    await waitFor(() => expect(picker("Fornecedor")).toHaveFocus());
    expect(screen.getByText("O emitente da nota não está cadastrado: Fornecedor Exemplo.")).toBeInTheDocument();
    const link = screen.getByRole("link", { name: "Cadastrar parceiro (abre em outra aba)" });
    const url = new URL(link.getAttribute("href") ?? "", "http://app.invalid");
    expect(Object.fromEntries(url.searchParams)).toEqual({
      nota: NOTE_ID,
      retorno: `/financeiro/compras-de-insumos/nova?nota=${NOTE_ID}`,
    });
  });

  it("doesn't offer it to who can't register a partner", async () => {
    setup(anInputPurchaseDraft({ supplier: null }));
    open({ membership: restrictedTo(...CREATES_ONLY) });
    await screen.findByText(FILLED);
    expect(screen.queryByRole("link", { name: /^Cadastrar parceiro/ })).not.toBeInTheDocument();
  });

  it("comes back with the partner chosen, takes it off the address, and keeps the note's name in sight", async () => {
    setup(anInputPurchaseDraft({ supplier: null }));
    const updates: string[] = [];
    const onUrlUpdate: OnUrlUpdateFunction = ({ queryString }) => updates.push(queryString);
    open({ searchParams: `?nota=${NOTE_ID}&parceiro=${OTHER_PARTNER_ID}`, onUrlUpdate });
    await waitFor(() => expect(picker("Fornecedor")).toHaveTextContent("Maria Exemplo"));
    await waitFor(() => expect(updates.at(-1)).toBe(`?nota=${NOTE_ID}`));
    expect(screen.getByText("Na nota: Fornecedor Exemplo.")).toBeInTheDocument();
  });
});

describe("The same value already registered (AC-13)", () => {
  const registered = [
    {
      kind: "input_purchase",
      id: INPUT_PURCHASE_ID,
      label: "Compra de insumos de 10/03/2026",
      date: "2026-03-10",
      amount: 3_150_000,
    },
    { kind: "title", id: null, label: null, date: "2026-03-11", amount: 3_150_000 },
  ];

  function asking() {
    setup();
    const world = { bodies: [] as Record<string, unknown>[], keys: [] as (string | null)[], lost: false };
    server.use(
      http.post("/input-purchases", async ({ request, response }) => {
        const body = (await request.json()) as unknown as Record<string, unknown>;
        world.bodies.push(body);
        world.keys.push(request.headers.get("Idempotency-Key"));
        if (body.confirm_duplicate !== true) {
          return response.untyped(
            refusalJson({ status: 409, code: "possible_duplicate_title", message: REPEATED, registered }),
          );
        }
        if (world.lost) return response.untyped(Response.error());
        return response(201).json({ data: anInputPurchase() });
      }),
    );
    return world;
  }

  it("shows what was found, and Voltar saves nothing and keeps the form", async () => {
    const world = asking();
    const error = vi.spyOn(notify, "error");
    error.mockClear();
    open();
    await readyToRegister();
    await press(SUBMIT);
    const dialog = await screen.findByRole("alertdialog", { name: "Esta compra parece repetida" });
    expect(within(dialog).getByText(REPEATED)).toBeInTheDocument();
    const link = within(dialog).getByRole("link", { name: /^Compra de insumos de 10\/03\/2026: R\$\s31\.500,00/ });
    expect(link).toHaveAttribute("href", SAVED_PAGE);
    expect(link).toHaveAttribute("target", "_blank");
    expect(within(dialog).getByText("Um registro que você não pode ver")).toBeInTheDocument();
    expect(within(dialog).getByText(/volte para a nota e use Editar para ligá-la a esse registro\.$/)).toBeInTheDocument();
    await waitFor(() => expect(within(dialog).getByRole("button", { name: "Voltar" })).toHaveFocus());

    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    await waitFor(() => expect(picker("Fornecedor")).toHaveFocus());
    expect(world.bodies).toHaveLength(1);
    expect(world.bodies[0]).not.toHaveProperty("confirm_duplicate");
    expect(box("Valor do frete")).toHaveValue("500,00");
    expect(error).not.toHaveBeenCalled();
    expect(router.replace).not.toHaveBeenCalled();

    await press(SUBMIT);
    expect(await screen.findByRole("alertdialog")).toBeInTheDocument();
  });

  it("registers only after the yes, and sends the same yes and key again after a lost answer", async () => {
    const world = asking();
    world.lost = true;
    open();
    await readyToRegister();
    await press(SUBMIT);
    await userEvent.click(
      within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Registrar mesmo assim" }),
    );
    await waitFor(() => expect(formAlert()).toHaveTextContent(LOST));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    world.lost = false;
    await press(SUBMIT);
    await waitFor(() => expect(router.replace).toHaveBeenCalledWith(SAVED_PAGE));
    expect(world.bodies).toHaveLength(3);
    expect(world.bodies[1]).toMatchObject({ confirm_duplicate: true, fiscal_invoice_id: NOTE_ID });
    expect(world.bodies[2]).toEqual(world.bodies[1]);
    expect(world.keys[2]).toBe(world.keys[1]);
  });

  it("asks who can't edit a note to ask who can", async () => {
    asking();
    open({ membership: restrictedTo(...CREATES_ONLY) });
    await readyToRegister();
    await press(SUBMIT);
    const dialog = await screen.findByRole("alertdialog");
    expect(within(dialog).getByText(/peça a quem edita as notas para ligar esta a esse registro\.$/)).toBeInTheDocument();
  });
});

describe("The note of a whole sale with a delivery already in a purchase (AC-13, AC-14)", () => {
  const SALE =
    "Esta é a nota da venda inteira, e uma entrega dela já está em uma compra. Se você registrar a venda inteira, o valor dessa entrega entra duas vezes. Confira antes de salvar.";
  const OPENING =
    "Esta é a nota da venda inteira, e parte dela já está em uma compra. Se você registrar a venda inteira, essa parte conta duas vezes.";
  const ADVICE =
    "Não ligue esta nota a uma compra de entrega: ela é só uma parte da venda. Para nada entrar duas vezes, registre cada entrega que falta pela nota dela, ou registre a venda inteira só depois que as compras de entrega forem estornadas. Se uma delas já foi desfeita e a conta continua, estorne também a baixa dessa conta.";
  const TITLE = "Parte desta venda já está em uma compra";
  const trip = {
    kind: "input_purchase",
    id: INPUT_PURCHASE_ID,
    label: "Compra de insumos de 02/03/2026",
    date: "2026-03-02",
    amount: 500_000,
    reason: "sale_trip",
  };
  const hiddenTrip = { ...trip, id: null, label: null, amount: null };
  const unpricedTrip = { ...trip, kind: "purchase", id: PURCHASE_ID, label: "Compra de 02/03/2026", amount: null };
  const same = {
    ...trip,
    id: OTHER_PARTNER_ID,
    label: "Compra de insumos de 10/03/2026",
    amount: 3_150_000,
    reason: "same_amount",
  };

  async function asked(registered: Record<string, unknown>[], message = SALE) {
    setup();
    refuseRegister({ status: 409, code: "possible_duplicate_title", message, registered });
    open();
    await readyToRegister();
    await press(SUBMIT);
    return screen.findByRole("alertdialog");
  }

  it("never tells to link the whole sale to the purchase of a delivery", async () => {
    const dialog = await asked([trip]);
    expect(dialog).toHaveAccessibleName(TITLE);
    expect(within(dialog).getByText(SALE)).toBeInTheDocument();
    expect(within(dialog).getByText(ADVICE)).toBeInTheDocument();
    expect(within(dialog).getByRole("link", { name: /^Compra de insumos de 02\/03\/2026: R\$\s5\.000,00/ })).toHaveAttribute(
      "href",
      SAVED_PAGE,
    );
    expect(dialog).not.toHaveTextContent("Se for a mesma compra");
    expect(dialog).not.toHaveTextContent("Editar");
    expect(await seriousAxeViolations(document, { modalOpen: true })).toEqual([]);
  });

  it("registers the whole sale only after the yes", async () => {
    const dialog = await asked([trip]);
    const bodies: unknown[] = [];
    server.use(
      http.post("/input-purchases", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(201).json({ data: anInputPurchase() });
      }),
    );
    await userEvent.click(within(dialog).getByRole("button", { name: "Registrar mesmo assim" }));
    await waitFor(() => expect(router.replace).toHaveBeenCalledWith(SAVED_PAGE));
    expect(bodies).toEqual([expect.objectContaining({ confirm_duplicate: true, fiscal_invoice_id: NOTE_ID })]);
  });

  it("gives each kind its own advice when both come", async () => {
    const dialog = await asked([trip, same]);
    expect(dialog).toHaveAccessibleName(TITLE);
    const text = plain(dialog);
    const order = [
      "Compra de insumos de 02/03/2026: R$ 5.000,00",
      ADVICE,
      "Este parceiro também tem um registro com o valor da nota ou desta compra, perto da data da nota:",
      "Compra de insumos de 10/03/2026: R$ 31.500,00",
      "Se for a mesma compra, não registre de novo: volte para a nota e use Editar para ligá-la a esse registro.",
    ].map((part) => text.indexOf(part));
    expect(order).not.toContain(-1);
    expect(order).toEqual([...order].sort((a, b) => a - b));
  });

  it("keeps today's words for a record with the same amount", async () => {
    const dialog = await asked([same], REPEATED);
    expect(dialog).toHaveAccessibleName("Esta compra parece repetida");
    expect(within(dialog).getByText(/ligá-la a esse registro\.$/)).toBeInTheDocument();
    expect(dialog).not.toHaveTextContent(ADVICE);
  });

  it.each([
    ["who can't read it sees only the day", hiddenTrip, "Compra de uma entrega, de 02/03/2026"],
    ["one of grain has no price yet", unpricedTrip, "Compra de 02/03/2026"],
  ])("never shows a value that the server doesn't give: %s", async (_case, record, text) => {
    const dialog = await asked([record]);
    expect(within(dialog).getByText(text)).toBeInTheDocument();
    expect(dialog).not.toHaveTextContent("R$");
  });

  it("says it on opening, before anything is filled, with the way to each purchase that may be read", async () => {
    setup(
      anInputPurchaseDraft({
        future_delivery: "invoice",
        trips_in_purchases: [
          { note_number: "1301", purchase_id: INPUT_PURCHASE_ID, purchase_kind: "input_purchase", purchased_on: "2026-03-02" },
          { note_number: "1302", purchase_id: PURCHASE_ID, purchase_kind: "purchase", purchased_on: "2026-03-03" },
          { note_number: "1303", purchase_id: null, purchase_kind: "input_purchase", purchased_on: "2026-03-04" },
        ],
      }),
    );
    open();
    await filled();
    const notice = screen.getByText(OPENING).closest<HTMLElement>("[role=status]")!;
    expect(within(notice).getByText(ADVICE)).toBeInTheDocument();
    expect(
      within(notice).getByRole("link", { name: "Nota 1301: compra de insumos de 02/03/2026 (abre em outra aba)" }),
    ).toHaveAttribute("href", SAVED_PAGE);
    expect(
      within(notice).getByRole("link", { name: "Nota 1302: compra de 03/03/2026 (abre em outra aba)" }),
    ).toHaveAttribute("href", `/comercial/compras/${PURCHASE_ID}`);
    expect(within(notice).getByText("Nota 1303: compra de insumos de 04/03/2026")).toBeInTheDocument();
    expect(within(notice).getAllByRole("link")).toHaveLength(2);
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it.each([[undefined], [[]]])("says nothing on opening when no delivery is in a purchase: %s", async (trips) => {
    setup(anInputPurchaseDraft({ future_delivery: "invoice", trips_in_purchases: trips }));
    open();
    await filled();
    expect(screen.queryByText(OPENING)).not.toBeInTheDocument();
  });

  it("keeps what was typed when the register answers 502, and the same button sends it again", async () => {
    const world = setup();
    let down = true;
    server.use(
      http.post("/input-purchases", async ({ request, response }) => {
        world.bodies.push((await request.json()) as unknown as Record<string, unknown>);
        return down
          ? response.untyped(
              refusalJson({
                status: 502,
                code: "gateway_error",
                message: "Serviço externo indisponível. Tente novamente em instantes.",
              }),
            )
          : response(201).json({ data: anInputPurchase() });
      }),
    );
    open();
    await readyToRegister();
    await press(SUBMIT);
    await waitFor(() => expect(formAlert()).toHaveTextContent(LOST));
    expect(box("Valor do frete")).toHaveValue("500,00");
    expect(picker("Categoria")).toHaveTextContent("Insumos");
    expect(router.replace).not.toHaveBeenCalled();
    down = false;
    await press(SUBMIT);
    await waitFor(() => expect(router.replace).toHaveBeenCalledWith(SAVED_PAGE));
    expect(world.bodies[1]).toEqual(world.bodies[0]);
  });
});

describe("A note that can't open a purchase of supplies", () => {
  const TICKET =
    "Esta nota está ligada ao ticket 48250, que já dá entrada da carga no estoque. Para registrar a compra, tire o ticket do estoque (na página dele, “Desfazer lançamento”) e desligue a nota dele (na página da nota, “Mais ações” e “Desligar do ticket”).";

  it.each([
    ["invoice_has_title", "Esta nota já gerou uma conta. Remova a conta para ligar a nota a outra operação."],
    ["invoice_linked_to_title", "Esta nota já está ligada a uma conta."],
    ["invoice_operation_has_title", "Esta nota já tem uma compra, uma venda ou um frete, que já gerou a conta."],
    ["invoice_has_ticket", TICKET],
    [
      "invoice_sale_has_purchase",
      "O valor desta nota já está na compra da nota 1234. Ligue esta nota à mesma compra.",
    ],
    ["period_closed", "O mês 03/2026 está fechado no financeiro. Para fazer esta alteração, o dono precisa reabrir o mês."],
  ])("says the server's reason in place of the form: %s", async (code, message) => {
    setup({ status: 422, code, message });
    open();
    expect(await screen.findByText(message)).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Voltar para a nota" })).toHaveAttribute("href", NOTE_PAGE);
    expect(screen.queryByRole("link", { name: "Registrar uma compra em branco" })).not.toBeInTheDocument();
    expect(screen.queryByRole("combobox", { name: "Fornecedor" })).not.toBeInTheDocument();
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it.each([
    ["supplies", { input_purchase_id: INPUT_PURCHASE_ID }, SAVED_PAGE],
    ["grain", { purchase_id: PURCHASE_ID }, `/comercial/compras/${PURCHASE_ID}`],
  ])("offers the purchase of %s that has the note, and a blank one, without asking to undo it", async (_, ids, href) => {
    setup({ status: 422, code: "invoice_has_purchase", message: USED, ...ids });
    open();
    expect(await screen.findByText(/^Esta nota já tem uma compra, por isso não abre outra\./)).toBeInTheDocument();
    expect(screen.queryByText(/estorne/)).not.toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ver a compra" })).toHaveAttribute("href", href);
    expect(screen.getByRole("link", { name: "Registrar uma compra em branco" })).toHaveAttribute(
      "href",
      "/financeiro/compras-de-insumos/nova",
    );
  });

  it("doesn't link the purchase for who can't read it", async () => {
    setup({ status: 422, code: "invoice_has_purchase", message: USED });
    open({ membership: restrictedTo(...CREATES_ONLY) });
    await screen.findByText(/^Esta nota já tem uma compra, por isso não abre outra\./);
    expect(screen.queryByRole("link", { name: "Ver a compra" })).not.toBeInTheDocument();
  });

  it.each<[string, string, string[], string]>([
    [
      "can link the note",
      "invoice_sale_has_purchase",
      ["invoice:update", "purchase:read", "input_purchase:read"],
      "Na página da nota, use “Vincular” ou, se ele não aparecer, “Editar”.",
    ],
    [
      "may not see the other purchase",
      "invoice_sale_has_purchase",
      ["invoice:update"],
      "Na página da nota, use “Vincular”. Se ele não aparecer, peça a quem pode editar notas e ver compras.",
    ],
    [
      "can't edit notes",
      "invoice_sale_has_purchase",
      ["purchase:read", "input_purchase:read"],
      "Para ligar a nota, peça a quem pode editar notas e ver compras.",
    ],
    [
      "can't untie the note",
      "invoice_has_ticket",
      ["ticket:read"],
      "Você não pode desligar a nota do ticket: peça a quem pode editar notas e ver tickets.",
    ],
  ])("tells who %s the way out of %s, before and after filling (AC-12, AC-14)", async (_who, code, more, text) => {
    const membership = restrictedTo(...CREATES_ONLY, ...more);
    setup({ status: 422, code, message: "Recusada." });
    const first = open({ membership });
    expect(await screen.findByText(text)).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Voltar para a nota" })).toHaveAttribute("href", NOTE_PAGE);
    first.unmount();

    setup();
    refuseRegister({ status: 422, code, message: "Recusada." });
    open({ membership });
    await readyToRegister();
    await press(SUBMIT);
    expect(await screen.findByText(text)).toBeInTheDocument();
  });

  it.each<[string, string[], Record<string, unknown>, boolean]>([
    ["links the ticket that the refusal names", ["ticket:read"], { ticket_id: TICKET_ID }, true],
    ["links no ticket when the refusal names none", ["ticket:read"], {}, false],
    ["links no ticket for who can't read it", [], { ticket_id: TICKET_ID }, false],
  ])("%s, before and after filling (AC-12)", async (_case, more, ids, links) => {
    const membership = restrictedTo(...CREATES_ONLY, ...more);
    const refusal = { status: 422, code: "invoice_has_ticket", message: TICKET, ...ids } as const;
    setup(refusal);
    const first = open({ membership });
    await screen.findByText(TICKET);
    expect(screen.getByRole("link", { name: "Voltar para a nota" })).toHaveAttribute("href", NOTE_PAGE);
    expect(screen.queryAllByRole("link", { name: "Ver o ticket" }).map((link) => link.getAttribute("href"))).toEqual(
      links ? [`/balanca/tickets/${TICKET_ID}`] : [],
    );
    first.unmount();

    setup();
    refuseRegister(refusal);
    open({ membership });
    await readyToRegister();
    await press(SUBMIT);
    await waitFor(() => expect(formAlert()).toHaveTextContent(TICKET));
    expect(screen.getByRole("link", { name: "Voltar para a nota (abre em outra aba)" })).toBeInTheDocument();
    expect(
      screen.queryAllByRole("link", { name: "Ver o ticket (abre em outra aba)" }).map((link) => link.getAttribute("href")),
    ).toEqual(links ? [`/balanca/tickets/${TICKET_ID}`] : []);
  });

  it("says that a removed note wasn't found", async () => {
    setup({ status: 404, code: "not_found", message: "Registro não encontrado." });
    open();
    expect(await screen.findByText("Nota não encontrada.")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ver as notas" })).toHaveAttribute("href", "/fiscal/notas");
  });

  it("offers to read the note again, and never a half-filled form", async () => {
    let down = true;
    const world = setup(() =>
      down ? { status: 502, code: "gateway_error", message: "Serviço externo indisponível." } : anInputPurchaseDraft(),
    );
    open();
    expect(await screen.findByText("Não foi possível carregar a nota.")).toBeInTheDocument();
    expect(screen.queryByRole("combobox", { name: "Fornecedor" })).not.toBeInTheDocument();
    down = false;
    await press("Tentar de novo");
    await filled();
    expect(world.reads).toBe(2);
  });

  it.each(["input_purchase:create", "invoice:read"])("is refused, without a request, without %s", async (missing) => {
    const world = setup();
    open({ membership: restrictedTo(...CREATES_ONLY.filter((each) => each !== missing)) });
    expect(await screen.findByRole("heading", { level: 1, name: "Sem permissão para ver esta página" })).toBeInTheDocument();
    expect(world.reads).toBe(0);
  });
});

describe("Leaving and sending a purchase of supplies opened from a note", () => {
  it("goes back to the note on Cancelar without asking, because the note's values aren't changes", async () => {
    setup(anInputPurchaseDraft({ installments: [] }));
    open();
    await filled();
    await press("Cancelar");
    expect(router.push).toHaveBeenCalledWith(NOTE_PAGE);
  });

  it("asks before throwing away what was typed", async () => {
    setup();
    open();
    await filled();
    await choose("Categoria", "Insumos");
    await press("Cancelar");
    expect(await screen.findByRole("alertdialog", { name: "Descartar as alterações?" })).toBeInTheDocument();
    expect(router.push).not.toHaveBeenCalled();
  });

  it("goes back to the note, once saved, for who can't see purchases", async () => {
    setup();
    open({ membership: restrictedTo(...CREATES_ONLY) });
    await readyToRegister();
    await press(SUBMIT);
    await waitFor(() => expect(router.replace).toHaveBeenCalledWith(NOTE_PAGE));
  });

  it("keeps what was typed when somebody used the note first, links both, and reads the notes again (AC-11)", async () => {
    setup();
    refuseRegister({ status: 422, code: "invoice_has_purchase", message: USED, input_purchase_id: INPUT_PURCHASE_ID });
    const { queryClient } = open();
    await readyToRegister();
    const invalidate = vi.spyOn(queryClient, "invalidateQueries");
    await press(SUBMIT);
    await waitFor(() => expect(formAlert()).toHaveTextContent(USED));
    await waitFor(() => expect(formAlert()).toHaveFocus());
    expect(screen.getByRole("link", { name: "Ver a compra (abre em outra aba)" })).toHaveAttribute("href", SAVED_PAGE);
    expect(screen.getByRole("link", { name: "Voltar para a nota (abre em outra aba)" })).toHaveAttribute("href", NOTE_PAGE);
    expect(box("Valor do frete")).toHaveValue("500,00");
    expect(picker("Categoria")).toHaveTextContent("Insumos");
    expect(invalidate).toHaveBeenCalledWith({ queryKey: invoiceKeys.all });
    expect(router.replace).not.toHaveBeenCalled();
  });

  it.each([
    ["invoice_has_ticket", "Esta nota está ligada ao ticket 48250, que já dá entrada da carga no estoque."],
    ["invoice_sale_has_purchase", "O valor desta nota já está na compra da nota 1234. Ligue esta nota à mesma compra."],
  ])("keeps what was typed when the register answers %s (AC-12, AC-14)", async (code, message) => {
    setup();
    refuseRegister({ status: 422, code, message });
    open();
    await readyToRegister();
    await press(SUBMIT);
    await waitFor(() => expect(formAlert()).toHaveTextContent(message));
    expect(box("Valor do frete")).toHaveValue("500,00");
    expect(screen.getByRole("link", { name: "Voltar para a nota (abre em outra aba)" })).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: /^Ver a compra/ })).not.toBeInTheDocument();
  });

  it("puts a closed month under the date when it is the date's month, and at the top when it isn't (AC-18)", async () => {
    setup();
    refuseRegister({ status: 422, code: "period_closed", message: "O mês 03/2026 está fechado.", month: "2026-03" });
    open();
    await readyToRegister();
    await press(SUBMIT);
    await waitFor(() => expect(box("Data da compra")).toHaveAccessibleDescription("O mês 03/2026 está fechado."));
    await waitFor(() => expect(box("Data da compra")).toHaveFocus());

    refuseRegister({ status: 422, code: "period_closed", message: "O mês 04/2026 está fechado.", month: "2026-04" });
    await press(SUBMIT);
    await waitFor(() => expect(formAlert()).toHaveTextContent("O mês 04/2026 está fechado."));
  });

  it("sends exactly the same again after a lost answer, and no longer says that nothing was saved", async () => {
    setup();
    const world = serveRegister("/input-purchases", { data: anInputPurchase() });
    const info = vi.spyOn(notify, "info");
    open();
    await readyToRegister();
    world.answers = false;
    await press(SUBMIT);
    await waitFor(() => expect(formAlert()).toHaveTextContent(LOST));
    expect(screen.queryByText(FILLED)).not.toBeInTheDocument();
    expect(screen.getByText("Preenchido pela nota 5120.")).toBeInTheDocument();
    world.answers = true;
    await press(SUBMIT);
    await waitFor(() => expect(router.replace).toHaveBeenCalledWith(SAVED_PAGE));
    expect(world.sent[1]).toEqual(world.sent[0]);
    expect(world.saved.size).toBe(1);
    expect(info).toHaveBeenCalledWith(ALREADY_SAVED);
  });
});
