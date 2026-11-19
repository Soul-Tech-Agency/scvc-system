import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { aHarvest, aMovement, aMovementLine, aProduct } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import { renderPage } from "../test/helpers";
import {
  chooseProduct,
  freezeClock,
  quantityBox,
  serveMovementForm,
  type FormHarness,
} from "../test/movement-form-harness";
import { cleanReason } from "../schemas/movement-schema";
import { HarvestEditPage } from "./harvest-form";
import { MovementFormPage } from "./movement-form";
import { MovementPage } from "./movement-page";
import { ProductEditPage } from "./product-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 60_000 });
configure({ asyncUtilTimeout: 8_000 });

describe("cleanReason", () => {
  it.each([
    ["Contagem de outubro", "Contagem de outubro"],
    ["  Contagem  ", "Contagem"],
    ["linha um\nlinha dois", "linha um linha dois"],
    ["linha um\r\nlinha dois", "linha um linha dois"],
    ["a\n\n\nb", "a b"],
    ["a \n b", "a b"],
    ["a\tb", "a b"],
    ["a\u0000b\u001fc\u007fd\u0085e", "a b c d e"],
    ["\nmotivo\n", "motivo"],
    ["dois  espaços", "dois espaços"],
    ["acentuação — ção", "acentuação — ção"],
  ])("turns %j into %j", (typed, sent) => {
    expect(cleanReason(typed)).toBe(sent);
  });

  it.each(["", "   ", "\n", "\n\t \r\n"])("sends nothing for %j", (typed) => {
    expect(cleanReason(typed)).toBeNull();
  });

  it("never leaves a control character", () => {
    const everyControl = Array.from({ length: 0x20 }, (_, code) => `x${String.fromCharCode(code)}y`).join("");
    expect(cleanReason(everyControl)).not.toMatch(/[\u0000-\u001f\u007f-\u009f]/);
  });
});

describe("Motivo cleaned before sending", () => {
  let harness: FormHarness;

  beforeEach(() => {
    resetNavigation();
    harness = serveMovementForm();
    freezeClock();
  });

  afterEach(() => vi.useRealTimers());

  it("sends a reason with lines and tabs as one line of single spaces", async () => {
    renderPage(<MovementFormPage />, { searchParams: "?tipo=loss" });

    await chooseProduct(/^Diesel S10/);
    await userEvent.type(quantityBox(), "10");
    await userEvent.click(screen.getByRole("textbox", { name: "Motivo" }));
    await userEvent.paste("Vazamento\n\n  no tanque\tprincipal\r\n");
    await userEvent.click(screen.getByRole("button", { name: "Registrar perda" }));

    await waitFor(() => expect(harness.sent).toHaveLength(1));
    expect(harness.sent[0]).toMatchObject({ kind: "loss", reason: "Vazamento no tanque principal" });
  });

  it("sends no reason when the optional one holds only line breaks", async () => {
    renderPage(<MovementFormPage />, { searchParams: "?tipo=exit" });

    await chooseProduct(/^Diesel S10/);
    await userEvent.type(quantityBox(), "1");
    await userEvent.click(screen.getByRole("button", { name: /Mais detalhes/ }));
    await userEvent.click(screen.getByRole("textbox", { name: "Motivo (opcional)" }));
    await userEvent.paste("\n\n");
    await userEvent.click(screen.getByRole("button", { name: "Registrar saída" }));

    await waitFor(() => expect(harness.sent).toHaveLength(1));
    expect(harness.sent[0]).not.toHaveProperty("reason");
  });

  it("still asks for the reason of a loss typed as line breaks only", async () => {
    renderPage(<MovementFormPage />, { searchParams: "?tipo=loss" });

    await chooseProduct(/^Diesel S10/);
    await userEvent.type(quantityBox(), "1");
    await userEvent.click(screen.getByRole("textbox", { name: "Motivo" }));
    await userEvent.paste("\n\n");
    await userEvent.click(screen.getByRole("button", { name: "Registrar perda" }));

    expect(await screen.findByText("Informe o motivo.")).toBeInTheDocument();
    expect(harness.sent).toHaveLength(0);
  });
});

describe("Removing from the edit pages", () => {
  beforeEach(() => resetNavigation());

  const diesel = aProduct({ id: "p2", name: "Diesel S10", category: "fuel", subcategory: "diesel_s10", unit: "liter" });
  const soja = aHarvest({ id: "h1" });

  it("removes a product from the read-only view when the member may delete but not update", async () => {
    let removed = 0;
    server.use(
      http.get("/products/{id}", ({ response }) => response(200).json({ data: diesel })),
      http.delete("/products/{id}", ({ response }) => {
        removed += 1;
        return response(200).json({ data: diesel });
      }),
    );
    renderPage(<ProductEditPage id="p2" />, { membership: restrictedTo("product:read", "product:delete") });

    expect(await screen.findByText("Você pode ver estes dados, mas não pode alterá-los.")).toBeInTheDocument();
    expect(screen.queryByRole("textbox")).toBeNull();
    await userEvent.click(screen.getByRole("button", { name: "Remover produto" }));
    await userEvent.click(within(screen.getByRole("alertdialog", { name: "Remover o produto Diesel S10?" })).getByRole("button", { name: "Remover" }));

    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/estoque/produtos"));
    expect(removed).toBe(1);
  });

  it("removes a harvest from the read-only view when the member may delete but not update", async () => {
    let removed = 0;
    server.use(
      http.get("/harvests/{id}", ({ response }) => response(200).json({ data: soja })),
      http.delete("/harvests/{id}", ({ response }) => {
        removed += 1;
        return response(200).json({ data: soja });
      }),
    );
    renderPage(<HarvestEditPage id="h1" />, { membership: restrictedTo("harvest:read", "harvest:delete") });

    expect(await screen.findByText("Você pode ver estes dados, mas não pode alterá-los.")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Remover safra" }));
    await userEvent.click(within(screen.getByRole("alertdialog", { name: "Remover a safra Soja 2025/26?" })).getByRole("button", { name: "Remover" }));

    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/estoque/safras"));
    expect(removed).toBe(1);
  });

  it("hides Remover from a member who may update but not delete, on both pages", async () => {
    server.use(
      http.get("/products/{id}", ({ response }) => response(200).json({ data: diesel })),
      http.get("/harvests/{id}", ({ response }) => response(200).json({ data: soja })),
    );
    const product = renderPage(<ProductEditPage id="p2" />, {
      membership: restrictedTo("product:read", "product:update"),
    });
    expect(await screen.findByRole("textbox", { name: "Nome" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Remover produto" })).toBeNull();
    product.unmount();

    renderPage(<HarvestEditPage id="h1" />, { membership: restrictedTo("harvest:read", "harvest:update") });
    expect(await screen.findByRole("textbox", { name: "Nome" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Remover safra" })).toBeNull();
  });

  it("offers Remover next to Salvar to the owner", async () => {
    server.use(http.get("/products/{id}", ({ response }) => response(200).json({ data: diesel })));
    renderPage(<ProductEditPage id="p2" />);

    expect(await screen.findByRole("button", { name: "Remover produto" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Salvar" })).toBeInTheDocument();
  });
});

describe("Como corrigir for a member who can not register movements", () => {
  beforeEach(() => resetNavigation());

  const OWNER_TEXT =
    "Se este movimento foi registrado por engano, você pode estornar. O estoque volta ao que era e o movimento original continua no histórico.";
  const READER_TEXT =
    "Quem pode registrar movimentos pode estornar este movimento. O estoque volta ao que era e o movimento original continua no histórico.";

  const sale = aMovement({
    id: "m4",
    origin: "manual",
    origin_id: null,
    transfer_purpose: "sale",
  });
  const inputEntry = aMovement({
    id: "m5",
    kind: "entry",
    origin: "input_purchase",
    origin_id: "ip1",
    transfer_purpose: null,
    lines: [aMovementLine({ quantity: 5_000_000 })],
  });

  it.each([
    ["purchase", aMovement({ id: "m1" })],
    ["sale", sale],
    ["input purchase", inputEntry],
  ])("tells a reader who may reverse a %s, with no button", async (_name, movement) => {
    server.use(http.get("/movements/{id}", ({ response }) => response(200).json({ data: movement })));
    renderPage(<MovementPage id={movement.id} />, { membership: restrictedTo("movement:read") });

    expect(await screen.findByText(READER_TEXT)).toBeInTheDocument();
    expect(screen.queryByText(OWNER_TEXT)).toBeNull();
    expect(screen.queryByRole("button", { name: "Estornar" })).toBeNull();
    expect(screen.getByRole("heading", { level: 2, name: "Como corrigir" })).toBeInTheDocument();
  });

  it.each([
    ["purchase", aMovement({ id: "m1" })],
    ["sale", sale],
    ["input purchase", inputEntry],
  ])("keeps the original text and the button for who may register, on a %s", async (_name, movement) => {
    server.use(http.get("/movements/{id}", ({ response }) => response(200).json({ data: movement })));
    renderPage(<MovementPage id={movement.id} />, {
      membership: restrictedTo("movement:read", "movement:create"),
    });

    expect(await screen.findByText(OWNER_TEXT)).toBeInTheDocument();
    expect(screen.queryByText(READER_TEXT)).toBeNull();
    expect(screen.getByRole("button", { name: "Estornar" })).toBeInTheDocument();
  });

  it("does not say it can be reversed for a movement that can not, even to a reader", async () => {
    server.use(
      http.get("/movements/{id}", ({ response }) =>
        response(200).json({
          data: aMovement({
            kind: "entry",
            origin: "manual",
            origin_id: null,
            transfer_purpose: null,
            lines: [aMovementLine({ quantity: 1_000_000 })],
          }),
        }),
      ),
    );
    renderPage(<MovementPage id="m1" />, { membership: restrictedTo("movement:read") });

    expect(await screen.findByText(/Este movimento não pode ser estornado\./)).toBeInTheDocument();
    expect(screen.queryByText(READER_TEXT)).toBeNull();
  });
});
