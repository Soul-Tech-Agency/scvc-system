import { configure, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { pageOf } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import { aTaxRule } from "../test/factories";
import { renderPage } from "../test/helpers";
import { TaxRuleEditPage } from "./tax-rule-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 90_000 });
configure({ asyncUtilTimeout: 8_000 });

const ruralIn = aTaxRule();

function serveRule() {
  server.use(
    http.get("/tax-rules/{id}", ({ response }) => response(200).json({ data: ruralIn })),
    http.get("/tax-rules", ({ response }) => response(200).json(pageOf([ruralIn]))),
    http.patch("/tax-rules/{id}", ({ response }) => response(200).json({ data: ruralIn })),
  );
}

beforeEach(() => resetNavigation());

describe("TaxRuleEditPage, a member who cannot read the customer profiles", () => {
  const member = () => restrictedTo("tax_rule:read", "tax_rule:update");

  it("keeps Salvar disabled, since the required profile cannot be shown", async () => {
    serveRule();
    renderPage(<TaxRuleEditPage id={ruralIn.id} />, { membership: member() });

    expect((await screen.findAllByText("Você não tem permissão para ver os perfis de cliente.")).length).toBeGreaterThan(0);

    expect(screen.getByRole("button", { name: "Salvar" })).toBeDisabled();
  });

  it("still asks before throwing away what was typed after the person tries to save", async () => {
    serveRule();
    renderPage(<TaxRuleEditPage id={ruralIn.id} />, { membership: member() });

    await userEvent.type(await screen.findByRole("textbox", { name: "Natureza da operação" }), " X");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await userEvent.click(screen.getByRole("button", { name: "Cancelar" }));

    expect(await screen.findByRole("alertdialog", { name: "Descartar as alterações?" })).toBeInTheDocument();
    expect(router.push).not.toHaveBeenCalled();
  });
});
