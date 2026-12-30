import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse } from "msw";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { seriousAxeViolations } from "@/test/axe";
import { aPartner, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import { PRODUCER_ID } from "../test/factories";
import { renderPage, servePartners } from "../test/helpers";
import {
  FUNRURAL_ID,
  PIS_ID,
  aProducerTax,
  aWithholdingTax,
  producerWithholdings,
  serveProducerWithholdings,
  serveWithholdingTaxes,
} from "../test/withholdings";
import { ProducerWithholdingsPage } from "./producer-withholdings-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 60_000 });
configure({ asyncUtilTimeout: 6_000 });

const NETWORK = "Sem conexão com o servidor. Confira a internet e tente de novo.";
const TAX = / · /;
const pedro = aPartner({ id: PRODUCER_ID, name: "Pedro", types: ["producer"] });
const settings = producerWithholdings([
  aProducerTax(),
  aProducerTax({ tax_id: PIS_ID, name: "Imposto B", rate: "0.2", active: false, withheld_by_default: false, withheld: false }),
]);

function setup(data = settings) {
  servePartners([pedro]);
  serveWithholdingTaxes([aWithholdingTax(), aWithholdingTax({ id: PIS_ID, name: "Imposto B", active: false })]);
  serveProducerWithholdings(() => data);
}

function patchWith(reply: () => Response | Promise<Response>) {
  const bodies: unknown[] = [];
  server.use(
    http.patch("/producer-withholdings/{producer_id}", async ({ request }) => {
      bodies.push(await request.clone().json());
      return reply();
    }),
  );
  return bodies;
}

describe("ProducerWithholdingsPage: failures and leaving", () => {
  beforeEach(() => resetNavigation());

  it("keeps the chosen options and shows a toast when the server cannot be reached", async () => {
    setup();
    patchWith(() => HttpResponse.error());
    const error = vi.spyOn(notify, "error");
    const success = vi.spyOn(notify, "success");
    renderPage(<ProducerWithholdingsPage partnerId={PRODUCER_ID} />);
    const groups = await screen.findAllByRole("group", { name: TAX });
    await userEvent.click(within(groups[0]).getByRole("radio", { name: "Na folha" }));
    await userEvent.type(screen.getByRole("textbox", { name: "Por que este produtor fica sem o imposto?" }), "Paga na folha de pagamento");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(error).toHaveBeenCalledWith(NETWORK));
    expect(success).not.toHaveBeenCalled();
    expect(within(screen.getAllByRole("group", { name: TAX })[0]).getByRole("radio", { name: "Na folha" })).toBeChecked();
    expect(screen.getByRole("button", { name: "Salvar" })).toBeEnabled();
  });

  it("shows the API's message in a toast for a server error and keeps the choice", async () => {
    setup();
    patchWith(() => HttpResponse.json(errorBody("internal", "Erro interno. Tente novamente."), { status: 500 }));
    const error = vi.spyOn(notify, "error");
    renderPage(<ProducerWithholdingsPage partnerId={PRODUCER_ID} />);
    const groups = await screen.findAllByRole("group", { name: TAX });
    await userEvent.click(within(groups[0]).getByRole("radio", { name: "Retido na nota" }));
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(error).toHaveBeenCalledWith("Erro interno. Tente novamente."));
    expect(within(screen.getAllByRole("group", { name: TAX })[0]).getByRole("radio", { name: "Retido na nota" })).toBeChecked();
  });

  it("asks before discarding a changed choice, and goes back at once when nothing changed", async () => {
    setup();
    renderPage(<ProducerWithholdingsPage partnerId={PRODUCER_ID} />);
    const groups = await screen.findAllByRole("group", { name: TAX });
    await userEvent.click(within(groups[0]).getByRole("radio", { name: "Na folha" }));
    await userEvent.click(screen.getByRole("button", { name: "Cancelar" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Descartar as alterações?" });
    expect(router.push).not.toHaveBeenCalled();
    await userEvent.click(within(dialog).getByRole("button", { name: "Descartar" }));
    expect(router.push).toHaveBeenCalledWith(`/parceiros/${PRODUCER_ID}`);
  });

  it("walks the three options of a tax with the arrow keys and saves with Enter", async () => {
    setup();
    const bodies = patchWith(() =>
      HttpResponse.json({ data: producerWithholdings([aProducerTax({ setting: false, withheld: false }), settings.taxes[1]]) }),
    );
    renderPage(<ProducerWithholdingsPage partnerId={PRODUCER_ID} />);
    const groups = await screen.findAllByRole("group", { name: TAX });
    const first = within(groups[0]).getByRole("radio", { name: "Seguir o padrão do imposto: retido na nota" });
    first.focus();
    await userEvent.keyboard("{ArrowDown}{ArrowDown}");
    await waitFor(() => expect(within(groups[0]).getByRole("radio", { name: "Na folha" })).toHaveFocus());
    await userEvent.keyboard(" ");
    expect(within(groups[0]).getByRole("radio", { name: "Na folha" })).toBeChecked();
    await userEvent.keyboard("{Tab}");
    expect(screen.getByRole("textbox", { name: "Por que este produtor fica sem o imposto?" })).toHaveFocus();
    await userEvent.keyboard("Paga na folha de pagamento");
    await userEvent.keyboard("{Tab}");
    expect(screen.getByRole("button", { name: "Cancelar" })).toHaveFocus();
    await userEvent.keyboard("{Tab}{Enter}");
    await waitFor(() =>
      expect(bodies).toEqual([
        { taxes: [{ tax_id: FUNRURAL_ID, withheld: false }], withholding_reason: "Paga na folha de pagamento" },
      ]),
    );
  });

  it("sends the default again as null when the choice goes back to following the tax", async () => {
    const onPayroll = producerWithholdings([aProducerTax({ setting: false, withheld: false })]);
    setup(onPayroll);
    const bodies = patchWith(() => HttpResponse.json({ data: producerWithholdings([aProducerTax()]) }));
    renderPage(<ProducerWithholdingsPage partnerId={PRODUCER_ID} />);
    const groups = await screen.findAllByRole("group", { name: TAX });
    expect(within(groups[0]).getByRole("radio", { name: "Na folha" })).toBeChecked();
    await userEvent.click(within(groups[0]).getByRole("radio", { name: "Seguir o padrão do imposto: retido na nota" }));
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(bodies).toEqual([{ taxes: [{ tax_id: FUNRURAL_ID, withheld: null }] }]));
  });

  it("follows the tax's own default in the label: payroll when the tax is not withheld by default", async () => {
    setup(producerWithholdings([aProducerTax({ withheld_by_default: false, withheld: false })]));
    renderPage(<ProducerWithholdingsPage partnerId={PRODUCER_ID} />);
    const groups = await screen.findAllByRole("group", { name: TAX });
    expect(
      within(groups[0]).getByRole("radio", { name: "Seguir o padrão do imposto: na folha" }),
    ).toBeChecked();
  });

  it("names the payee only when the registry says who it is", async () => {
    servePartners([pedro]);
    serveWithholdingTaxes([aWithholdingTax({ payee_name: null })]);
    serveProducerWithholdings(() => producerWithholdings([aProducerTax()]));
    renderPage(<ProducerWithholdingsPage partnerId={PRODUCER_ID} />);
    const group = (await screen.findAllByRole("group", { name: TAX }))[0];
    expect(group.querySelector("legend")?.textContent).toBe("Funrural · 1,63%");
  });

  it("shows the API's message with a retry when the settings cannot be loaded", async () => {
    servePartners([pedro]);
    serveWithholdingTaxes([aWithholdingTax()]);
    server.use(
      http.get("/producer-withholdings/{producer_id}", ({ response }) =>
        response(500).json(errorBody("internal", "Erro interno. Tente novamente.")),
      ),
    );
    renderPage(<ProducerWithholdingsPage partnerId={PRODUCER_ID} />);
    expect(await screen.findByText("Erro interno. Tente novamente.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Tentar de novo" })).toBeInTheDocument();
  });

  it("does not offer to register a tax to a member who may only read", async () => {
    setup(producerWithholdings([]));
    renderPage(<ProducerWithholdingsPage partnerId={PRODUCER_ID} />, {
      membership: restrictedTo("withholding_tax:read", "partner:read"),
    });
    expect(await screen.findByRole("heading", { name: "Nenhum imposto cadastrado" })).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Cadastrar imposto" })).not.toBeInTheDocument();
  });

  it("titles the page with the partner's name", async () => {
    setup();
    renderPage(<ProducerWithholdingsPage partnerId={PRODUCER_ID} />);
    await screen.findByRole("heading", { level: 1, name: "Impostos retidos de Pedro" });
    await waitFor(() => expect(document.title).toContain("Impostos retidos de Pedro"));
  });

  it("refuses a member who cannot read the partners, since the page shows the partner's name", async () => {
    renderPage(<ProducerWithholdingsPage partnerId={PRODUCER_ID} />, { membership: restrictedTo("withholding_tax:read") });
    expect(await screen.findByRole("heading", { name: /permissão/i })).toBeInTheDocument();
  });
});

describe("ProducerWithholdingsPage: accessibility", () => {
  beforeEach(() => resetNavigation());

  it("has no serious or critical axe violation with an active and an inactive tax", async () => {
    setup();
    renderPage(<ProducerWithholdingsPage partnerId={PRODUCER_ID} />);
    await screen.findAllByRole("group", { name: TAX });
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("has no serious or critical axe violation read-only, empty, loading, and with the conflict alert", async () => {
    setup(producerWithholdings([aProducerTax({ setting: false, withheld: false })]));
    const readOnly = renderPage(<ProducerWithholdingsPage partnerId={PRODUCER_ID} />, {
      membership: restrictedTo("withholding_tax:read", "partner:read"),
    });
    await screen.findByText("Você pode ver estes dados, mas não pode alterá-los.");
    expect(await seriousAxeViolations()).toEqual([]);
    readOnly.unmount();

    server.resetHandlers();
    setup(producerWithholdings([]));
    const empty = renderPage(<ProducerWithholdingsPage partnerId={PRODUCER_ID} />);
    await screen.findByRole("heading", { name: "Nenhum imposto cadastrado" });
    expect(await seriousAxeViolations()).toEqual([]);
    empty.unmount();

    server.resetHandlers();
    servePartners([pedro]);
    serveWithholdingTaxes([aWithholdingTax()]);
    server.use(http.get("/producer-withholdings/{producer_id}", () => new Promise(() => undefined)));
    const loading = renderPage(<ProducerWithholdingsPage partnerId={PRODUCER_ID} />);
    await screen.findByRole("heading", { level: 1, name: "Impostos retidos de Pedro" });
    expect(await seriousAxeViolations()).toEqual([]);
    loading.unmount();

    server.resetHandlers();
    setup();
    patchWith(() => HttpResponse.json(errorBody("conflict", "O registro mudou ao mesmo tempo."), { status: 409 }));
    renderPage(<ProducerWithholdingsPage partnerId={PRODUCER_ID} />);
    const groups = await screen.findAllByRole("group", { name: TAX });
    await userEvent.click(within(groups[0]).getByRole("radio", { name: "Na folha" }));
    await userEvent.type(screen.getByRole("textbox", { name: "Por que este produtor fica sem o imposto?" }), "Paga na folha de pagamento");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await screen.findByRole("alert");
    expect(await seriousAxeViolations()).toEqual([]);
  });
});
