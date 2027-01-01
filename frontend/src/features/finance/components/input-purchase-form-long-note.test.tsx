import { configure, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, expect, it, vi } from "vitest";

import type { StandardQuantityInputProps } from "@/components/shared/quantity-input";
import { aPartner, aProduct } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";

import { PARTNER_ID, aCategory, anAccount, someSettings } from "../test/factories";
import { renderPage, serveAccounts, serveCategories, servePartners, serveProducts } from "../test/helpers";
import { FERTILIZER_ID, NOTE_ID, aSuppliesItem, anInputPurchaseDraft } from "../test/input-purchase-draft";
import { InputPurchaseFromNotePage } from "./input-purchase-from-note";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const drawn = vi.hoisted(() => new Set<string | undefined>());

vi.mock("@/components/shared/quantity-input", async (original) => {
  const actual = await original<typeof import("@/components/shared/quantity-input")>();
  return {
    ...actual,
    QuantityInput: (props: StandardQuantityInputProps) => {
      drawn.add(props.name);
      return <actual.QuantityInput {...props} />;
    },
  };
});

vi.setConfig({ testTimeout: 600_000 });
configure({ asyncUtilTimeout: 240_000 });

const ITEMS = 300;
const TYPED = "1234567,89";
const LIMIT_MS = 200;
const SAME_START = ["items.1.quantity", "items.14.quantity", "items.149.quantity"];

beforeEach(() => resetNavigation());

it(`types a quantity in a note of ${ITEMS} items`, async () => {
  servePartners([aPartner({ id: PARTNER_ID, name: "Fornecedor Exemplo", types: ["supplier"] })]);
  serveProducts([aProduct({ id: FERTILIZER_ID, name: "Fertilizante 04-14-08", category: "fertilizer", subcategory: null })]);
  serveCategories([aCategory({ name: "Insumos" })]);
  serveAccounts([anAccount()]);
  const items = Array.from({ length: ITEMS }, (_, index) => aSuppliesItem({ description: `ITEM ${index + 1}` }));
  server.use(
    http.get("/finance/settings", ({ response }) =>
      response.untyped(Response.json({ data: { ...someSettings(), input_receipts_active: false } })),
    ),
    http.get("/invoices/{id}/input-purchase-draft", ({ response }) =>
      response(200).json({ data: anInputPurchaseDraft({ items }) }),
    ),
  );
  renderPage(<InputPurchaseFromNotePage noteId={NOTE_ID} />);

  await waitFor(() => expect(screen.getByLabelText("Quantidade do item 150")).toHaveValue("10000"));
  const quantity = screen.getByLabelText("Quantidade do item 150");
  await userEvent.clear(quantity);
  drawn.clear();

  const times: number[] = [];
  for (const key of TYPED) {
    const start = performance.now();
    await userEvent.keyboard(key);
    times.push(performance.now() - start);
  }

  const average = times.reduce((total, time) => total + time, 0) / times.length;
  console.info(
    `${ITEMS} items, ms per keystroke: average ${average.toFixed(0)}, slowest ${Math.max(...times).toFixed(0)} (${times.map((time) => time.toFixed(0)).join(", ")})`,
  );
  expect(quantity).toHaveValue(TYPED);
  expect([...drawn].filter((name) => !SAME_START.includes(name ?? ""))).toEqual([]);
  expect(average).toBeLessThan(LIMIT_MS);

  const total = () => screen.getByText(/^Total da compra/, { ignore: "[role=status]" }).textContent;
  const before = total();
  const cost = screen.getByLabelText("Custo total do item 150");
  await userEvent.clear(cost);
  drawn.clear();
  await userEvent.keyboard("12345");
  expect(total()).not.toBe(before);
  expect([...drawn].filter((name) => !SAME_START.includes(name ?? ""))).toEqual([]);
});
