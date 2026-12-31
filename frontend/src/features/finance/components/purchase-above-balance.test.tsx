import { configure, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse } from "msw";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { todayInBrasilia } from "@/lib/period";
import { formatQuantity } from "@/lib/units";
import { seriousAxeViolations } from "@/test/axe";
import { aHarvest, aPartner, aProduct, aStockBalance, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import {
  CONTRACT_ID,
  HARVEST_ID,
  PRODUCER_ID,
  PURCHASE_ID,
  SOY_ID,
  aBoardPrice,
  aContract,
  aPurchase,
  sacks,
} from "../test/factories";
import {
  answerNote,
  renderPage,
  serveBoardPrices,
  serveContract,
  serveContracts,
  serveHarvests,
  servePartners,
  serveProducts,
} from "../test/helpers";
import { PurchaseFormPage } from "./purchase-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 60_000 });
configure({ asyncUtilTimeout: 5_000 });

const OLD_HARVEST = "01960000-0000-7000-8000-0000000002d1";
const HARVESTS: Record<string, string> = { [HARVEST_ID]: "Soja 2025/26", [OLD_HARVEST]: "Soja 2024/25" };
const PRODUCER_AND_PRODUCT = `?produtor=${PRODUCER_ID}&produto=${SOY_ID}`;
const REFUSED = /A compra não pode passar disso\.$/;
const WITHOUT_FIGURE =
  "O produtor não tem essa quantidade nesta safra. Confira o saldo dele com quem cuida do estoque.";
const READS_557_38 = 33_442_500;

type Balance = [harvest: string | null, grams: number];

function plain(text: string | null | undefined): string {
  return (text ?? "").replace(/\u00a0/g, " ");
}

function refusal(grams: number, harvest: unknown): string {
  const left = Math.max(grams, 0);
  const where = harvest === null ? "sem safra" : "nesta safra";
  return plain(
    `O produtor tem ${formatQuantity(left, "sc")} (${formatQuantity(left, "kg")}) ${where}. A compra não pode passar disso.`,
  );
}

function setup(balances: Balance[], { leaving = 0, tellsFigure = true, losesFirstAnswer = false } = {}) {
  const world = { balances, bodies: [] as Record<string, unknown>[], saved: [] as (string | null)[] };
  const contract = aContract({ partner_name: "João da Silva" });
  servePartners([aPartner({ id: PRODUCER_ID, name: "João da Silva", types: ["producer"] })]);
  serveProducts([aProduct({ id: SOY_ID })]);
  serveHarvests(Object.entries(HARVESTS).map(([id, name]) => aHarvest({ id, name })));
  serveBoardPrices(() => [aBoardPrice({ effective_at: `${todayInBrasilia()}T11:00:00Z`, price_per_sack: 12_000 })]);
  serveContracts(() => [contract]);
  serveContract(() => contract);
  server.use(
    http.get("/stock-balances", ({ response }) =>
      response(200).json({
        data: world.balances.map(([harvest, quantity]) =>
          aStockBalance({
            owner_id: PRODUCER_ID,
            harvest_id: harvest,
            harvest_name: harvest === null ? null : HARVESTS[harvest],
            quantity,
            negative: quantity < 0,
          }),
        ),
        meta: { page: 1, per_page: 100, total: world.balances.length },
      }),
    ),
    http.post("/purchases", async ({ request, response }) => {
      const body = await request.json();
      const key = request.headers.get("Idempotency-Key");
      world.bodies.push({ ...body });
      const has = (world.balances.find(([harvest]) => harvest === body.harvest_id)?.[1] ?? 0) - leaving;
      if (body.quantity > has && !world.saved.includes(key)) {
        const message = tellsFigure ? refusal(has, body.harvest_id) : WITHOUT_FIGURE;
        return response(422).json(errorBody("purchase_above_balance", message, "quantity"));
      }
      world.saved.push(key);
      if (losesFirstAnswer && world.saved.length === 1) {
        world.balances = [];
        return response.untyped(HttpResponse.error());
      }
      return response(201).json({ negative_balances: [], data: aPurchase({ stock_movement_id: null }) });
    }),
  );
  return world;
}

const quantityBox = () => screen.getByRole("textbox", { name: "Quantidade" });
const harvestBox = () => screen.getByRole("combobox", { name: "Safra" });
const buy = () => screen.queryByRole("button", { name: /^Comprar / });
const register = () => userEvent.click(screen.getByRole("button", { name: "Registrar compra" }));
const finished = () => waitFor(() => expect(router.push).toHaveBeenCalledWith(`/comercial/compras/${PURCHASE_ID}`));

async function open(
  searchParams = `${PRODUCER_AND_PRODUCT}&safra=${HARVEST_ID}`,
  membership?: ReturnType<typeof restrictedTo>,
) {
  renderPage(<PurchaseFormPage />, { searchParams, membership });
  await waitFor(() => expect(document.body).not.toHaveFocus());
  await answerNote();
}

async function refuse(quantity: string) {
  await userEvent.type(quantityBox(), quantity);
  await screen.findByText(/^(Lousa usada|Preço do contrato): /);
  await register();
  return screen.findByText(REFUSED);
}

describe("Registrar compra: more than the producer has", () => {
  beforeEach(() => resetNavigation());

  it("says it under Quantidade with what to do, keeps what was typed and asks nothing", async () => {
    const { bodies } = setup([[HARVEST_ID, sacks(100)]]);
    await open();
    const message = await refuse("200");

    expect(message).toHaveTextContent(
      "O produtor tem 100,00 sc (6.000 kg) nesta safra. A compra não pode passar disso.",
    );
    await waitFor(() => expect(quantityBox()).toHaveFocus());
    expect(quantityBox()).toHaveValue("200");
    expect(quantityBox()).toBeInvalid();
    expect(quantityBox()).toHaveAccessibleDescription(expect.stringContaining("A compra não pode passar disso."));
    expect(quantityBox()).toHaveAccessibleDescription(expect.stringContaining("Falta entrar algum ticket dele?"));
    expect(screen.queryByText(/^Disponível: /)).not.toBeInTheDocument();
    expect(screen.queryByText(/^\(12\.000/)).not.toBeInTheDocument();
    expect(screen.queryByText(/^Ele /)).not.toBeInTheDocument();
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
    expect(bodies).toHaveLength(1);
    expect(bodies[0]).not.toHaveProperty("confirm_negative_balance");

    const tickets = screen.getByRole("link", { name: "Ver tickets (abre em outra aba)" });
    expect(tickets).toHaveAttribute("href", `/balanca/tickets?parceiro=${PRODUCER_ID}&periodo=todos`);
    expect(tickets).toHaveAttribute("target", "_blank");
    expect(screen.getByRole("link", { name: "Registre um contrato de compra. (abre em outra aba)" })).toHaveAttribute(
      "href",
      `/comercial/contratos/novo?tipo=purchase&parceiro=${PRODUCER_ID}&produto=${SOY_ID}&safra=${HARVEST_ID}`,
    );
    expect(await seriousAxeViolations(document.body)).toEqual([]);
  });

  it("fills in what he has with one click, and takes the refusal away", async () => {
    const { bodies } = setup([[HARVEST_ID, sacks(100)]]);
    await open();
    await refuse("200");
    await userEvent.click(await screen.findByRole("button", { name: /^Comprar 100,00\ssc$/ }));

    expect(quantityBox()).toHaveValue("100,00");
    await waitFor(() => expect(quantityBox()).toHaveFocus());
    await waitFor(() => expect(quantityBox()).toBeValid());
    expect(screen.queryByText(/^Falta entrar algum ticket/)).not.toBeInTheDocument();
    await register();
    await finished();
    expect(bodies.map(({ quantity }) => quantity)).toEqual([sacks(200), sacks(100)]);
  });

  it("says where else he has the same grain, and offers no purchase where he has none", async () => {
    setup([
      [null, READS_557_38],
      [OLD_HARVEST, sacks(30)],
    ]);
    await open();
    await refuse("10");
    expect(plain((await screen.findByText(/^Ele também tem/)).textContent)).toBe(
      "Ele também tem 557,38 sc sem safra e 30,00 sc em Soja 2024/25. Faça uma compra para cada saldo.",
    );
    expect(buy()).not.toBeInTheDocument();
  });

  it("says what he owes, with the way to settle it, and offers nothing to buy", async () => {
    setup([[HARVEST_ID, sacks(-20)]]);
    await open();
    expect(plain((await screen.findByText(/^Disponível: /)).textContent)).toBe("Disponível: −20,00 sc");
    expect(screen.queryByRole("button", { name: "Usar tudo" })).not.toBeInTheDocument();
    await refuse("10");
    expect(plain(screen.getByText(/^Ele deve/).textContent)).toMatch(/^Ele deve 20,00 sc nesta safra\. /);
    expect(screen.getByRole("link", { name: "Ver dívidas de grão (abre em outra aba)" })).toHaveAttribute(
      "href",
      `/estoque/dividas-de-grao?dono=${PRODUCER_ID}&produto=${SOY_ID}&safra=${HARVEST_ID}`,
    );
    expect(buy()).not.toBeInTheDocument();
  });

  it("speaks of the grain without harvest when none was chosen", async () => {
    setup([[null, sacks(-20)]]);
    await open(`${PRODUCER_AND_PRODUCT}&safra=sem`);
    await refuse("10");
    expect(plain(screen.getByText(/^Ele deve/).textContent)).toMatch(/^Ele deve 20,00 sc sem safra\. /);
    expect(screen.getByRole("link", { name: /^Ver dívidas de grão/ })).toHaveAttribute(
      "href",
      `/estoque/dividas-de-grao?dono=${PRODUCER_ID}&produto=${SOY_ID}`,
    );
  });

  it("doesn't offer a figure that covers what was just refused", async () => {
    setup([[HARVEST_ID, sacks(100)]], { leaving: sacks(80) });
    await open();
    expect(await refuse("80")).toHaveTextContent(/^O produtor tem 20,00 sc/);
    expect(screen.getByText(/^Falta entrar algum ticket/)).toBeInTheDocument();
    expect(buy()).not.toBeInTheDocument();
  });

  it("gives no figure and no link to who can't open them", async () => {
    setup(
      [
        [HARVEST_ID, sacks(100)],
        [null, sacks(50)],
      ],
      { tellsFigure: false },
    );
    await open(
      undefined,
      restrictedTo("purchase:create", "partner:read", "product:read", "harvest:read", "board_price:read"),
    );
    await userEvent.type(quantityBox(), "200");
    await screen.findByText(/^Lousa usada: /);
    await register();
    expect(await screen.findByText(WITHOUT_FIGURE)).toBeInTheDocument();
    expect(screen.getByText("Falta entrar algum ticket dele?")).toBeInTheDocument();
    expect(screen.getByText("O grão ainda vai chegar? Registre um contrato de compra.")).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: /^(Ver tickets|Registre um contrato)/ })).not.toBeInTheDocument();
    expect(screen.queryByText(/^Ele também tem/)).not.toBeInTheDocument();
    expect(buy()).not.toBeInTheDocument();
  });

  it("goes away when another harvest is chosen", async () => {
    const { bodies } = setup([
      [HARVEST_ID, sacks(100)],
      [OLD_HARVEST, sacks(300)],
    ]);
    await open();
    await refuse("200");
    await userEvent.click(harvestBox());
    await userEvent.click(await screen.findByRole("option", { name: /^Soja 2024\/25/ }));
    await waitFor(() => expect(quantityBox()).toBeValid());
    expect(screen.queryByText(REFUSED)).not.toBeInTheDocument();
    await register();
    await finished();
    expect(bodies[1]).toMatchObject({ harvest_id: OLD_HARVEST, quantity: sacks(200) });
  });

  it("keeps the suggested harvest when the balances are read again after the refusal", async () => {
    const world = setup([
      [HARVEST_ID, sacks(100)],
      [OLD_HARVEST, sacks(80)],
    ]);
    await open(PRODUCER_AND_PRODUCT);
    await waitFor(() => expect(harvestBox()).toHaveTextContent("Soja 2025/26"));
    world.balances = [
      [HARVEST_ID, sacks(50)],
      [OLD_HARVEST, sacks(80)],
    ];
    await refuse("200");
    expect(await screen.findByRole("button", { name: /^Comprar 50,00\ssc$/ })).toBeInTheDocument();
    expect(harvestBox()).toHaveTextContent("Soja 2025/26");
  });

  it("doesn't send who buys under a contract to another contract", async () => {
    setup([[HARVEST_ID, sacks(100)]]);
    await open(`?contrato=${CONTRACT_ID}`);
    await refuse("200");
    expect(await screen.findByRole("button", { name: /^Comprar 100,00\ssc$/ })).toBeInTheDocument();
    expect(screen.getByRole("link", { name: /^Ver tickets/ })).toBeInTheDocument();
    expect(screen.queryByText(/^O grão ainda vai chegar/)).not.toBeInTheDocument();
  });
});

describe("Registrar compra: a balance that reads 557,38 sc", () => {
  beforeEach(() => resetNavigation());

  it.each([
    ["Usar tudo", () => userEvent.click(screen.getByRole("button", { name: "Usar tudo" }))],
    ["typing it", () => userEvent.type(quantityBox(), "557,38")],
  ])("is bought whole by %s", async (_way, fill) => {
    const { bodies } = setup([[HARVEST_ID, READS_557_38]]);
    await open();
    await screen.findByText(/^Disponível: 557,38/);
    await fill();
    expect(quantityBox()).toHaveValue("557,38");
    expect(plain(screen.getByText(/^\(33/).textContent)).toBe("(33.442,5 kg)");
    await screen.findByText(/^Lousa usada: /);
    await userEvent.type(quantityBox(), "{Enter}");
    await finished();
    expect(bodies.map(({ quantity }) => quantity)).toEqual([READS_557_38]);
  });

  it("is refused one hundredth above, and then offered whole", async () => {
    const { bodies } = setup([[HARVEST_ID, READS_557_38]]);
    await open();
    await refuse("557,39");
    await userEvent.click(await screen.findByRole("button", { name: /^Comprar 557,38\ssc$/ }));
    await register();
    await finished();
    expect(bodies.map(({ quantity }) => quantity)).toEqual([33_443_400, READS_557_38]);
  });

  it("stays the whole balance when the unit changes", async () => {
    setup([[HARVEST_ID, READS_557_38]]);
    await open();
    await screen.findByText(/^Disponível: 557,38/);
    await userEvent.type(quantityBox(), "557,38");
    await userEvent.click(screen.getByRole("combobox", { name: "Unidade" }));
    await userEvent.click(await screen.findByRole("option", { name: "kg" }));
    expect(quantityBox()).toHaveValue("33442,5");
  });

  it("goes again the same after a lost answer, with the balance already at zero", async () => {
    const { bodies } = setup([[HARVEST_ID, READS_557_38]], { losesFirstAnswer: true });
    await open();
    await screen.findByText(/^Disponível: 557,38/);
    await userEvent.type(quantityBox(), "557,38");
    await screen.findByText(/^Lousa usada: /);
    await register();
    expect(await screen.findByText(/^Não recebemos a resposta do servidor/)).toBeInTheDocument();
    expect(await screen.findByText(/^Disponível: 0,00/)).toBeInTheDocument();
    expect(quantityBox()).toHaveValue("557,38");

    await register();
    await finished();
    expect(bodies).toHaveLength(2);
    expect(bodies[0].quantity).toBe(READS_557_38);
    expect(bodies[1]).toEqual(bodies[0]);
  });
});
