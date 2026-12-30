import { screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { restrictedTo } from "@/test/render";

import type { TitleDetail } from "../api/titles";
import { TITLE_ID, aTitle } from "../test/factories";
import { renderPage, serveTitle } from "../test/helpers";
import { TitlePage } from "./title-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const OTHER_ID = "01960000-0000-7000-8000-0000000001a2";

const anEncontro = {
  offset_id: "01960000-0000-7000-8000-0000000001f1",
  installment_number: 1,
  amount: 1_000,
  settled_on: "2026-12-10",
  reason: "Acordo com o parceiro",
  counterpart: { title_id: OTHER_ID, kind: "receivable", description: "Venda de milho", installment_number: 1 },
  reversed: null,
  partner_purged: false,
};

const aCandidate = {
  title_id: OTHER_ID,
  kind: "receivable",
  description: "Venda de milho",
  installment_number: 1,
  due_on: "2027-01-10",
  open_amount: 1_000,
  version: 1,
  earliest_on: "2026-12-01",
  owner_reason: null,
};

function open(fields: object, membership?: ReturnType<typeof restrictedTo>) {
  serveTitle(() => ({ ...aTitle(), ...fields }) as TitleDetail);
  return renderPage(<TitlePage id={TITLE_ID} kind="payable" />, { membership });
}

describe("encontro de contas on a title", () => {
  it("offers the button only when the server says the caller may", async () => {
    open({ can_encontro: false });

    await screen.findByRole("heading", { level: 1 });

    expect(screen.queryByRole("button", { name: "Encontro de contas" })).not.toBeInTheDocument();
  });

  it("shows both accounts before confirming and repeats a lost answer with the same key", async () => {
    const keys: (string | null)[] = [];
    server.use(
      http.get("/titles/{id}/encontro-candidates", ({ response }) => response(200).json({ data: [aCandidate] })),
      http.post("/offsets", ({ request, response }) => {
        keys.push(request.headers.get("Idempotency-Key"));
        return response(500).json(errorBody("internal", "Erro inesperado."));
      }),
    );
    const user = userEvent.setup();
    open({ can_encontro: true });

    await user.click(await screen.findByRole("button", { name: "Encontro de contas" }));
    const dialog = await screen.findByRole("dialog");
    await user.type(await within(dialog).findByLabelText("Data do acordo"), "10/12/2026");
    await user.type(within(dialog).getByLabelText(/^Motivo/), "Acordo com o parceiro");
    await user.click(within(dialog).getByRole("button", { name: "Conferir" }));
    expect(await within(dialog).findByText("Conta a receber")).toBeInTheDocument();
    await user.click(within(dialog).getByRole("button", { name: "Registrar encontro" }));
    await within(dialog).findByRole("alert");
    await user.click(within(dialog).getByRole("button", { name: "Registrar encontro" }));

    await vi.waitFor(() => expect(keys).toHaveLength(2));
    expect(keys[0]).toBeTruthy();
    expect(keys[1]).toBe(keys[0]);
  });

  it("lets only the owner reverse", async () => {
    open({ encontros: [anEncontro] }, restrictedTo("title:read", "settlement:delete"));

    await screen.findByRole("heading", { name: "Encontros de contas" });

    expect(screen.queryByRole("button", { name: /Estornar o encontro/ })).not.toBeInTheDocument();
  });

  it("asks the owner for a reason to reverse", async () => {
    const user = userEvent.setup();
    open({ encontros: [anEncontro] });

    await user.click(await screen.findByRole("button", { name: /Estornar o encontro/ }));
    const dialog = await screen.findByRole("dialog");
    await user.click(within(dialog).getByRole("button", { name: "Estornar" }));

    expect(await within(dialog).findByLabelText(/Motivo do estorno/)).toHaveAttribute("aria-invalid", "true");
  });
});
