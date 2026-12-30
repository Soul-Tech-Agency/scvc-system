import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";

import type { Contract } from "../api/contracts";
import { SALE_CONTRACT_ID, WITHOUT_QUANTITY, aFixation, aSaleContract, sacks } from "../test/factories";
import { renderPage } from "../test/helpers";
import { FixationDialog, remainingToFix, fixationInfoLines } from "./fixation-dialog";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 40_000 });
configure({ asyncUtilTimeout: 5_000 });

const contract = aSaleContract({ fixed: sacks(1_000), unpriced_delivered: sacks(600) });

function plain(text: string | null | undefined): string {
  return (text ?? "").replace(/ /g, " ");
}

function Harness({ value = contract }: { value?: Contract }) {
  const [open, setOpen] = useState(true);
  return <FixationDialog open={open} onOpenChange={setOpen} contract={value} />;
}

async function typeDate(dialog: HTMLElement, text: string) {
  const date = within(dialog).getByRole("textbox", { name: "Data da fixação" });
  await userEvent.clear(date);
  await userEvent.type(date, text);
}

describe("FixationDialog", () => {
  it("starts with what is left to fix and tells what the fixation prices", async () => {
    const success = vi.spyOn(notify, "success");
    const bodies: unknown[] = [];
    server.use(
      http.post("/fixations", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(201).json({ data: aFixation() });
      }),
    );
    renderPage(<Harness />);

    const dialog = await screen.findByRole("dialog", { name: "Registrar fixação" });
    expect(dialog).toHaveAccessibleDescription("Contrato de venda com Empresa B · Soja 2025/26");
    expect(plain(within(dialog).getByText(/^Falta fixar/).textContent)).toBe("Falta fixar 9.000,00 sc de 10.000,00 sc.");
    const quantity = within(dialog).getByRole("textbox", { name: "Quantidade fixada" });
    await waitFor(() => expect(quantity).toHaveFocus());
    expect(quantity).toHaveValue("9.000,00".replace(".", ""));
    await userEvent.clear(quantity);
    await userEvent.type(quantity, "1000");
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Preço por saca (do comprador)" }), "13000");
    await typeDate(dialog, "10032026");

    await waitFor(() =>
      expect(plain(within(dialog).getAllByText(/^Hoje há/)[0]?.textContent)).toBe(
        "Hoje há 600,00 sc entregues sem preço: R$ 78.000,00 viram uma conta a receber que vence 10 dias depois da fixação (20/03/2026).",
      ),
    );
    expect(plain(within(dialog).getAllByText(/^Valor da fixação/)[0]?.textContent)).toBe("Valor da fixação: R$ 130.000,00.");
    expect(within(dialog).getAllByText("As próximas entregas usam o que sobrar desta fixação.")[0]).toBeInTheDocument();

    await userEvent.click(within(dialog).getByRole("button", { name: "Registrar fixação" }));
    await waitFor(() => expect(bodies).toEqual([
      { contract_id: SALE_CONTRACT_ID, quantity: sacks(1_000), price_per_sack: 13_000, fixed_on: "2026-03-10" },
    ]));
    expect(success).toHaveBeenCalledWith("Fixação registrada.");
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  });

  it("fills what is left and refuses more than that", async () => {
    renderPage(<Harness />);
    const dialog = await screen.findByRole("dialog", { name: "Registrar fixação" });
    const quantity = within(dialog).getByRole("textbox", { name: "Quantidade fixada" });
    await userEvent.clear(quantity);
    await userEvent.type(quantity, "9001");
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Preço por saca (do comprador)" }), "13000");
    await userEvent.click(within(dialog).getByRole("button", { name: "Registrar fixação" }));
    expect(plain((await within(dialog).findByText(/^Passa do que falta fixar/)).textContent)).toBe(
      "Passa do que falta fixar neste contrato: 9.000,00 sc.",
    );
    await userEvent.click(within(dialog).getByRole("button", { name: /^Usar o que falta fixar: 9\.000,00\ssc$/ }));
    expect(quantity).toHaveValue("9000,00");
  });

  it("shows the API's refusals where the spec puts them", async () => {
    let call = 0;
    server.use(
      http.post("/fixations", ({ response }) => {
        call += 1;
        if (call === 1) {
          return response(422).json(
            errorBody("fixation_exceeds_contract", "As fixações passam da quantidade do contrato."),
          );
        }
        if (call === 2) {
          return response(409).json(errorBody("conflict", "O contrato mudou ao mesmo tempo. Atualize e tente de novo."));
        }
        return response(422).json(
          errorBody("contract_closed", "O contrato está encerrado e não recebe novas entregas, fixações ou ligações."),
        );
      }),
    );
    renderPage(<Harness />);
    const dialog = await screen.findByRole("dialog", { name: "Registrar fixação" });
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Preço por saca (do comprador)" }), "13000");
    const submit = within(dialog).getByRole("button", { name: "Registrar fixação" });
    await userEvent.click(submit);
    expect(await within(dialog).findByText("As fixações passam da quantidade do contrato.")).toBeInTheDocument();
    expect(within(dialog).getAllByText(/^Falta fixar 9/).map((element) => plain(element.textContent))).toContain(
      "Falta fixar 9.000,00 sc.",
    );

    await userEvent.click(submit);
    const message = await within(dialog).findByText("O contrato mudou ao mesmo tempo. Atualize e tente de novo.");
    const conflict = message.closest<HTMLElement>("[role=alert]");
    if (!conflict) throw new Error("No alert");
    expect(within(conflict).getByRole("button", { name: "Atualizar" })).toBeInTheDocument();
    expect(within(dialog).getByRole("textbox", { name: "Preço por saca (do comprador)" })).toHaveValue("130,00");
    expect(submit).toBeEnabled();

    await userEvent.click(submit);
    await waitFor(() =>
      expect(
        within(dialog).getByText("O contrato está encerrado e não recebe novas entregas, fixações ou ligações."),
      ).toBeInTheDocument(),
    );
    expect(within(dialog).getByRole("button", { name: "Registrar fixação" })).toBeDisabled();
  });

  it("suggests no quantity for a contract without one", async () => {
    renderPage(<Harness value={{ ...contract, ...WITHOUT_QUANTITY }} />);
    const dialog = await screen.findByRole("dialog", { name: "Registrar fixação" });
    expect(within(dialog).getByText("Falta fixar —.")).toBeInTheDocument();
    expect(within(dialog).getByRole("textbox", { name: "Quantidade fixada" })).toHaveValue("");
    expect(within(dialog).queryByRole("button", { name: /^Usar o que falta fixar/ })).not.toBeInTheDocument();
  });

  it("tells when nothing waits for a price, or when the figure is missing", () => {
    expect(fixationInfoLines({ ...contract, unpriced_delivered: 0 }, sacks(100), 13_000, "2026-03-10")[1]).toBe(
      "Ainda não há entregas sem preço. A conta a receber nasce quando as próximas entregas usarem esta fixação.",
    );
    expect(fixationInfoLines({ ...contract, unpriced_delivered: null }, sacks(100), 13_000, "2026-03-10")[1]).toBe(
      "As entregas já feitas e ainda sem preço, da mais antiga à mais nova, recebem este preço e viram uma conta a receber.",
    );
    expect(fixationInfoLines(contract, null, 13_000, "2026-03-10")).toEqual([]);
  });

  it("leaves the due date out when it passes the year 9999", () => {
    const line = fixationInfoLines({ ...contract, payment_modality: "term", payment_term_days: 30, payment_due_on: null }, sacks(100), 13_000, "9999-12-31")[1];
    expect(line).toMatch(/viram uma conta a receber\.$/);
  });
});

describe("remainingToFix", () => {
  it("goes up to what was delivered above the contract", () => {
    expect(remainingToFix({ quantity: sacks(1_000), delivered: sacks(1_050), fixed: sacks(1_000) })).toBe(sacks(50));
    expect(remainingToFix({ quantity: sacks(1_000), delivered: sacks(900), fixed: sacks(1_000) })).toBe(0);
  });
});
