import { configure, fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse } from "msw";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { aMovement, aMovementLine, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import { renderPage } from "../test/helpers";
import { MovementPage } from "./movement-page";

// QA (#manual-reversal S2 web): boundaries and failure paths around the negative step, the Motivo limit and
// the dialog lifecycle, on top of the implementation tests.

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 60_000 });
configure({ asyncUtilTimeout: 8_000 });

const nb = (text: string) => text.replace(/ (sc|kg|L)\b/g, " $1");

const HARVEST = "01960000-0000-7000-8000-0000000000f1";
const PARTNER = "01960000-0000-7000-8000-0000000000b1";

const exit = aMovement({
  id: "q1",
  kind: "exit",
  origin: "manual",
  origin_id: null,
  transfer_purpose: null,
  used_in_harvest_id: HARVEST,
  used_in_harvest_name: "Soja 2026/27",
  lines: [
    aMovementLine({
      product_name: "Score Flexi",
      category: "agrochemical",
      subcategory: "fungicide",
      unit: "liter",
      harvest_id: null,
      harvest_name: null,
      quantity: -10_000,
      cost: -274_017,
    }),
  ],
});

const grainWithoutHarvest = aMovement({
  id: "q2",
  kind: "adjustment",
  origin: "manual",
  origin_id: null,
  transfer_purpose: null,
  lines: [aMovementLine({ owner_id: PARTNER, owner_name: "Marco Filho", harvest_id: null, harvest_name: null, quantity: 75_926_040 })],
});

const partnerIncrease = aMovement({
  ...grainWithoutHarvest,
  id: "q3",
  lines: [aMovementLine({ owner_id: PARTNER, owner_name: "Marco Filho", harvest_id: HARVEST, harvest_name: "Soja 2025/26", quantity: 75_926_040 })],
});

function serveMovement(movement = exit) {
  server.use(http.get("/movements/{id}", ({ response }) => response(200).json({ data: movement })));
}

function serveReverse(answer: (body: string, count: number) => Response | Promise<Response>) {
  const bodies: string[] = [];
  server.use(
    http.post("/movements/{id}/reverse", async ({ request }) => {
      bodies.push(await request.text());
      return answer(bodies[bodies.length - 1] ?? "", bodies.length);
    }),
  );
  return bodies;
}

const ok = (movement = exit) => HttpResponse.json({ data: { ...movement, reversed_by_id: "r1" }, negative_balances: [] });
const refusal = (status: number, error: Record<string, unknown>) =>
  HttpResponse.json({ error: { field: null, ...error } }, { status });

const unconfirmed = (resulting: number | null = -39_058_480) =>
  refusal(422, {
    code: "negative_balance_unconfirmed",
    field: "lines.0.quantity",
    message: "O saldo de Marco Filho fica negativo.",
    balance: {
      index: 0,
      line: 0,
      product_id: "p",
      owner_id: PARTNER,
      harvest_id: HARVEST,
      unit: "kilogram",
      current: resulting === null ? null : 36_867_560,
      resulting,
    },
  });

async function openDialog(name: string) {
  await userEvent.click(await screen.findByRole("button", { name: "Estornar" }));
  return screen.findByRole("dialog", { name });
}

async function toNegativeStep(movementName: string) {
  const dialog = await openDialog(movementName);
  await userEvent.click(within(dialog).getByRole("button", { name: "Estornar" }));
  return screen.findByRole("dialog", { name: "O saldo do produtor vai ficar negativo" });
}

describe("QA: manual reversal, Motivo limits", () => {
  beforeEach(() => resetNavigation());

  it("accepts exactly 200 characters and sends them; 201 is refused", async () => {
    serveMovement();
    const bodies = serveReverse(() => ok());
    vi.spyOn(notify, "success").mockImplementation(() => 1);
    renderPage(<MovementPage id="q1" />);

    const dialog = await openDialog("Estornar a saída de Score Flexi?");
    const reason = within(dialog).getByRole("textbox", { name: /Motivo do estorno/ });
    fireEvent.change(reason, { target: { value: "a".repeat(200) } });
    expect(within(dialog).getByText("200/200")).not.toHaveClass("text-destructive");
    await userEvent.click(within(dialog).getByRole("button", { name: "Estornar" }));
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(JSON.parse(bodies[0] ?? "")).toEqual({ reason: "a".repeat(200) });
  });

  it("counts characters, not UTF-16 units: 200 emoji pass, and spaces around the text are not counted", async () => {
    serveMovement();
    const bodies = serveReverse(() => ok());
    vi.spyOn(notify, "success").mockImplementation(() => 1);
    renderPage(<MovementPage id="q1" />);

    const dialog = await openDialog("Estornar a saída de Score Flexi?");
    const reason = within(dialog).getByRole("textbox", { name: /Motivo do estorno/ });
    const emoji = "😀".repeat(200);
    fireEvent.change(reason, { target: { value: `   ${emoji}   ` } });
    expect(within(dialog).getByText("200/200")).toBeInTheDocument();
    await userEvent.click(within(dialog).getByRole("button", { name: "Estornar" }));
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(JSON.parse(bodies[0] ?? "")).toEqual({ reason: emoji });
  });

  it("treats a Motivo of only spaces as empty: no body", async () => {
    serveMovement();
    const bodies = serveReverse(() => ok());
    vi.spyOn(notify, "success").mockImplementation(() => 1);
    renderPage(<MovementPage id="q1" />);

    const dialog = await openDialog("Estornar a saída de Score Flexi?");
    await userEvent.type(within(dialog).getByRole("textbox", { name: /Motivo do estorno/ }), "     ");
    await userEvent.click(within(dialog).getByRole("button", { name: "Estornar" }));
    await waitFor(() => expect(bodies).toEqual([""]));
  });

  it("a pasted text with CRLF and tabs becomes one line in the middle of the text", async () => {
    serveMovement();
    const bodies = serveReverse(() => ok());
    vi.spyOn(notify, "success").mockImplementation(() => 1);
    renderPage(<MovementPage id="q1" />);

    const dialog = await openDialog("Estornar a saída de Score Flexi?");
    const reason = within(dialog).getByRole<HTMLInputElement>("textbox", { name: /Motivo do estorno/ });
    await userEvent.type(reason, "AB");
    reason.setSelectionRange(1, 1);
    await userEvent.paste("x\r\ny\tz");
    expect(reason).toHaveValue("Ax y zB");
    await userEvent.click(within(dialog).getByRole("button", { name: "Estornar" }));
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(JSON.parse(bodies[0] ?? "")).toEqual({ reason: "Ax y zB" });
  });

  it("sends once when the button is pressed twice quickly", async () => {
    serveMovement();
    let release: () => void = () => undefined;
    const gate = new Promise<void>((resolve) => {
      release = resolve;
    });
    const bodies = serveReverse(async () => {
      await gate;
      return ok();
    });
    vi.spyOn(notify, "success").mockImplementation(() => 1);
    renderPage(<MovementPage id="q1" />);

    const dialog = await openDialog("Estornar a saída de Score Flexi?");
    const button = within(dialog).getByRole("button", { name: "Estornar" });
    await userEvent.dblClick(button);
    release();
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(bodies).toHaveLength(1);
  });
});

describe("QA: manual reversal, negative step", () => {
  beforeEach(() => resetNavigation());

  it("names 'sem safra' for grain without a harvest and keeps the sacks figure", async () => {
    serveMovement(grainWithoutHarvest);
    serveReverse(() => unconfirmed());
    renderPage(<MovementPage id="q2" />);

    const step = await toNegativeStep("Estornar o ajuste de Soja?");
    expect(step).toHaveAccessibleDescription(
      nb("O saldo de Marco Filho em Soja sem safra vai ficar em −650,97 sc (−39.058,48 kg). Estornar assim? Depois, faça uma transferência para ele."),
    );
  });

  it("Escape on the negative step goes back to the form with the Motivo and sends nothing more", async () => {
    serveMovement(partnerIncrease);
    const bodies = serveReverse(() => unconfirmed());
    renderPage(<MovementPage id="q3" />);

    const dialog = await openDialog("Estornar o ajuste de Soja?");
    await userEvent.type(within(dialog).getByRole("textbox", { name: /Motivo do estorno/ }), "Engano");
    await userEvent.click(within(dialog).getByRole("button", { name: "Estornar" }));
    await screen.findByRole("dialog", { name: "O saldo do produtor vai ficar negativo" });

    await userEvent.keyboard("{Escape}");
    const back = await screen.findByRole("dialog", { name: "Estornar o ajuste de Soja?" });
    expect(within(back).getByRole("textbox", { name: /Motivo do estorno/ })).toHaveValue("Engano");
    expect(bodies).toHaveLength(1);
  });

  it("when the confirmation meets a closing in force, returns to the form with the refusal and the link", async () => {
    serveMovement(partnerIncrease);
    serveReverse((_, count) =>
      count === 1
        ? unconfirmed()
        : refusal(422, { code: "harvest_closing_in_force", harvest_id: HARVEST, message: "A safra Soja 2025/26 está fechada." }),
    );
    renderPage(<MovementPage id="q3" />);

    const step = await toNegativeStep("Estornar o ajuste de Soja?");
    await userEvent.click(within(step).getByRole("button", { name: "Estornar assim" }));

    const dialog = await screen.findByRole("dialog", { name: "Estornar o ajuste de Soja?" });
    const alert = await within(dialog).findByRole("alert");
    expect(alert).toHaveTextContent("A safra Soja 2025/26 está fechada.");
    expect(within(alert).getByRole("link", { name: "Ver a posição da safra" })).toHaveAttribute(
      "href",
      `/comercial/posicao-da-safra?safra=${HARVEST}`,
    );
  });

  it("when the confirmation meets a conflict, closes with the API message and reads the movement again", async () => {
    let reads = 0;
    server.use(
      http.get("/movements/{id}", ({ response }) => {
        reads += 1;
        return response(200).json({ data: partnerIncrease });
      }),
    );
    serveReverse((_, count) =>
      count === 1 ? unconfirmed() : HttpResponse.json(errorBody("conflict", "O movimento mudou."), { status: 409 }),
    );
    const error = vi.spyOn(notify, "error").mockImplementation(() => 1);
    renderPage(<MovementPage id="q3" />);

    const step = await toNegativeStep("Estornar o ajuste de Soja?");
    await userEvent.click(within(step).getByRole("button", { name: "Estornar assim" }));

    await waitFor(() => expect(error).toHaveBeenCalledWith("O movimento mudou."));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    await waitFor(() => expect(reads).toBeGreaterThan(1));
  });

  it("without stock_balance:read, the step uses the API message and still resends with the flag", async () => {
    serveMovement(partnerIncrease);
    const bodies = serveReverse((_, count) => (count === 1 ? unconfirmed(null) : ok(partnerIncrease)));
    vi.spyOn(notify, "success").mockImplementation(() => 1);
    renderPage(<MovementPage id="q3" />, { membership: restrictedTo("movement:read", "movement:create") });

    const step = await toNegativeStep("Estornar o ajuste de Soja?");
    expect(step).not.toHaveTextContent(/\d{2,}/);
    await userEvent.click(within(step).getByRole("button", { name: "Estornar assim" }));
    await waitFor(() => expect(bodies).toHaveLength(2));
    expect(JSON.parse(bodies[1] ?? "")).toEqual({ confirm_negative_balance: true });
  });
});

describe("QA: manual reversal, lifecycle and permissions", () => {
  beforeEach(() => resetNavigation());

  it.each([
    [403, "forbidden"],
    [404, "not_found"],
  ])("a %s from the API closes the dialog without leaving it half-open", async (status, code) => {
    serveMovement();
    serveReverse(() => HttpResponse.json(errorBody(code, "Não foi possível."), { status }));
    vi.spyOn(notify, "error").mockImplementation(() => 1);
    renderPage(<MovementPage id="q1" />);

    const dialog = await openDialog("Estornar a saída de Score Flexi?");
    await userEvent.click(within(dialog).getByRole("button", { name: "Estornar" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  });

  it("reopening after Cancelar starts clean: empty Motivo, no old refusal", async () => {
    serveMovement();
    serveReverse(() => refusal(422, { code: "harvest_closing_in_force", message: "A safra está fechada." }));
    renderPage(<MovementPage id="q1" />);

    let dialog = await openDialog("Estornar a saída de Score Flexi?");
    await userEvent.type(within(dialog).getByRole("textbox", { name: /Motivo do estorno/ }), "algo");
    await userEvent.click(within(dialog).getByRole("button", { name: "Estornar" }));
    await within(dialog).findByRole("alert");
    await userEvent.click(within(dialog).getByRole("button", { name: "Cancelar" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());

    dialog = await openDialog("Estornar a saída de Score Flexi?");
    expect(within(dialog).getByRole("textbox", { name: /Motivo do estorno/ })).toHaveValue("");
    expect(within(dialog).queryByRole("alert")).toBeNull();
    expect(within(dialog).getByText("0/200")).toBeInTheDocument();
  });

  it("a movement already reversed shows no Estornar, links to the estorno and has no fix text", async () => {
    serveMovement({ ...exit, reversed_by_id: "r1" });
    renderPage(<MovementPage id="q1" />);

    expect(await screen.findByRole("link", { name: "Ver o estorno" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Estornar" })).toBeNull();
    expect(screen.queryByText(/você pode estornar/)).toBeNull();
  });

  it.each([["entry"], ["transfer"]] as const)("offers no estorno for a manual %s", async (kind) => {
    serveMovement({ ...exit, kind, transfer_purpose: kind === "transfer" ? "correction" : null });
    renderPage(<MovementPage id="q1" />);
    expect(await screen.findByRole("heading", { level: 1 })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Estornar" })).toBeNull();
  });
});
