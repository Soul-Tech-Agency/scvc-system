import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { errorBody, pageOf } from "@/test/factories";
import { seriousAxeViolations } from "@/test/axe";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";

import { aTaxRule, nonTaxpayer, ruralProducer, taxpayer } from "../test/factories";
import { renderPage } from "../test/helpers";
import { TaxRuleEditPage } from "./tax-rule-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 90_000 });
configure({ asyncUtilTimeout: 8_000 });

const ruralIn = aTaxRule();
const cornNonTaxpayer = aTaxRule({
  id: "r4",
  name: "Venda de milho a não contribuinte",
  profile_id: nonTaxpayer.id,
  profile_name: nonTaxpayer.name,
  ncm: "10059010",
});

function serveRule(rule = ruralIn) {
  const bodies: unknown[] = [];
  server.use(
    http.get("/tax-profiles", ({ response }) => response(200).json(pageOf([taxpayer, nonTaxpayer, ruralProducer]))),
    http.get("/tax-rules", ({ response }) => response(200).json(pageOf([rule, cornNonTaxpayer]))),
    http.get("/tax-rules/{id}", ({ response }) => response(200).json({ data: rule })),
    http.patch("/tax-rules/{id}", async ({ request, response }) => {
      bodies.push(await request.json());
      return response(200).json({ data: rule });
    }),
  );
  return bodies;
}

beforeEach(() => resetNavigation());

describe("TaxRuleEditPage as one page with sections", () => {
  it("names each section by the same h2 as the steps of the registration, in the same order", async () => {
    serveRule();
    renderPage(<TaxRuleEditPage id={ruralIn.id} />);

    await screen.findByRole("heading", { level: 1, name: ruralIn.name });
    expect(screen.getAllByRole("heading", { level: 2 }).map((heading) => heading.textContent)).toEqual([
      "A que se aplica",
      "O que sai na nota",
      "Tributos",
    ]);
    const scope = screen.getByRole("region", { name: "A que se aplica" });
    expect(await within(scope).findByRole("combobox", { name: "Tipo de cliente" })).toBeInTheDocument();
    expect(within(scope).getByRole("group", { name: "Destino" })).toBeInTheDocument();
    expect(within(scope).getByRole("textbox", { name: "NCM (opcional)" })).toBeInTheDocument();
    expect(screen.queryByRole("navigation", { name: "Etapas" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Voltar" })).toBeNull();
    expect(screen.getByRole("button", { name: "Cancelar" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Salvar" })).toHaveAttribute("type", "submit");
  });

  it("saves with Enter in the CFOP, sending only what changed", async () => {
    const bodies = serveRule();
    renderPage(<TaxRuleEditPage id={ruralIn.id} />);

    const cfop = await screen.findByRole("textbox", { name: "CFOP" });
    await userEvent.clear(cfop);
    await userEvent.type(cfop, "5102{Enter}");

    await waitFor(() => expect(bodies).toEqual([{ cfop: "5102" }]));
    expect(router.push).toHaveBeenCalledWith("/fiscal/regras");
  });

  it("keeps what was typed when the save fails with a server error", async () => {
    serveRule();
    server.use(
      http.patch("/tax-rules/{id}", ({ response }) => response(500).json(errorBody("internal", "Erro interno. Tente novamente."))),
    );
    renderPage(<TaxRuleEditPage id={ruralIn.id} />);

    const cfop = await screen.findByRole("textbox", { name: "CFOP" });
    await userEvent.clear(cfop);
    await userEvent.type(cfop, "5102");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    await waitFor(() => expect(screen.getByRole("button", { name: "Salvar" })).toBeEnabled());
    expect(cfop).toHaveValue("5102");
    expect(router.push).not.toHaveBeenCalled();
  });
});

describe("TaxRuleEditPage accessibility", () => {
  it("has no serious violation on the page", async () => {
    serveRule();
    renderPage(<TaxRuleEditPage id={ruralIn.id} />);
    await screen.findByRole("heading", { level: 1, name: ruralIn.name });

    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("has no serious violation with the errors of the fields and with the conflict alert shown", async () => {
    serveRule();
    server.use(
      http.patch("/tax-rules/{id}", ({ response }) =>
        response(409).json(
          errorBody(
            "tax_rule_scope_in_use",
            "Já existe uma regra fiscal para esta operação, perfil, destino e NCM. Altere a que existe.",
          ),
        ),
      ),
    );
    renderPage(<TaxRuleEditPage id={ruralIn.id} />);

    const cfop = await screen.findByRole("textbox", { name: "CFOP" });
    await userEvent.clear(cfop);
    await userEvent.type(cfop, "51");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await screen.findByText("Informe o CFOP com 4 números.");
    expect(await seriousAxeViolations()).toEqual([]);

    await userEvent.type(cfop, "02");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent("Já existe uma regra fiscal para esta operação");
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("has no serious violation with the question about discarding open", async () => {
    serveRule();
    renderPage(<TaxRuleEditPage id={ruralIn.id} />);

    await userEvent.type(await screen.findByRole("textbox", { name: "Natureza da operação" }), " X");
    await userEvent.click(screen.getByRole("button", { name: "Cancelar" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Descartar as alterações?" });

    expect(await seriousAxeViolations(document, { modalOpen: true })).toEqual([]);
    expect(dialog).toContainElement(document.activeElement as HTMLElement);
  });
});
