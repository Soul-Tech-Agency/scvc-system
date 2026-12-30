import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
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

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const TAX = / · /;

const pedro = aPartner({ id: PRODUCER_ID, name: "Pedro", types: ["producer"] });
const settings = producerWithholdings([
  aProducerTax({ tax_id: PIS_ID, name: "Imposto B", rate: "0.2", active: false, withheld_by_default: false, withheld: false }),
  aProducerTax(),
]);

type Reply = { status: 404 | 409; code: string; message: string };

function setup({ reply, data = settings }: { reply?: Reply; data?: typeof settings } = {}) {
  servePartners([pedro]);
  serveWithholdingTaxes([aWithholdingTax(), aWithholdingTax({ id: PIS_ID, name: "Imposto B", active: false })]);
  const reads = serveProducerWithholdings(() => data);
  const bodies: unknown[] = [];
  server.use(
    http.patch("/producer-withholdings/{producer_id}", async ({ request, response }) => {
      bodies.push(await request.json());
      if (reply) return response(reply.status).json(errorBody(reply.code, reply.message));
      return response(200).json({
        data: producerWithholdings([aProducerTax({ setting: false, withheld: false }), settings.taxes[0]]),
      });
    }),
  );
  return { bodies, reads };
}

describe("ProducerWithholdingsPage", () => {
  beforeEach(() => resetNavigation());

  it("shows each tax with its three choices, the inactive ones last and disabled", async () => {
    setup();
    renderPage(<ProducerWithholdingsPage partnerId={PRODUCER_ID} nav={<nav aria-label="Páginas do parceiro" />} />);
    expect(await screen.findByRole("heading", { level: 1, name: "Impostos retidos de Pedro" })).toBeInTheDocument();
    expect(screen.getByRole("navigation", { name: "Páginas do parceiro" })).toBeInTheDocument();
    expect(
      screen.getByText("Vale para as compras novas deste parceiro. Em cada compra você ainda pode mudar."),
    ).toBeInTheDocument();
    const groups = await screen.findAllByRole("group", { name: TAX });
    expect(groups.map((group) => group.querySelector("legend")?.textContent)).toEqual([
      "Funrural · 1,63% · pago a Receita Federal",
      "Imposto B · 0,20% · pago a Receita FederalInativo",
    ]);
    const funrural = groups[0];
    expect(within(funrural).getByRole("radio", { name: "Seguir o padrão do imposto: retido na nota" })).toBeChecked();
    expect(within(funrural).getByRole("radio", { name: "Retido na nota" })).toHaveAccessibleDescription(
      "A companhia retém e paga ao governo.",
    );
    expect(within(funrural).getByRole("radio", { name: "Na folha" })).toHaveAccessibleDescription(
      "O produtor paga. A companhia não retém.",
    );
    const inactive = groups[1];
    expect(within(inactive).getByRole("radio", { name: "Seguir o padrão do imposto: na folha" })).toBeDisabled();
    expect(within(inactive).getByText("Este imposto está inativo e não é retido nas compras novas.")).toBeInTheDocument();
  });

  it("saves only the taxes that changed and stays on the page (AC-3)", async () => {
    const { bodies } = setup();
    const success = vi.spyOn(notify, "success");
    renderPage(<ProducerWithholdingsPage partnerId={PRODUCER_ID} />);
    const groups = await screen.findAllByRole("group", { name: TAX });
    await userEvent.click(within(groups[0]).getByRole("radio", { name: "Na folha" }));
    await userEvent.type(screen.getByRole("textbox", { name: "Por que este produtor fica sem o imposto?" }), "Paga na folha de pagamento");
    screen.getByRole("button", { name: "Salvar" }).focus();
    await userEvent.keyboard("{Enter}");
    await waitFor(() => expect(success).toHaveBeenCalledWith("Alterações salvas."));
    expect(bodies).toEqual([{ taxes: [{ tax_id: FUNRURAL_ID, withheld: false }], withholding_reason: "Paga na folha de pagamento" }]);
    expect(router.push).not.toHaveBeenCalled();
    expect(within(screen.getAllByRole("group", { name: TAX })[0]).getByRole("radio", { name: "Na folha" })).toBeChecked();
    expect(screen.getAllByRole("status").some((status) => status.textContent === "Alterações salvas.")).toBe(true);
    await waitFor(() => expect(screen.getByRole("button", { name: "Salvar" })).toHaveFocus());
  });

  it("asks why before leaving the producer without the tax, and sends nothing until then", async () => {
    const { bodies } = setup();
    renderPage(<ProducerWithholdingsPage partnerId={PRODUCER_ID} />);
    const groups = await screen.findAllByRole("group", { name: TAX });
    expect(screen.queryByRole("textbox")).not.toBeInTheDocument();
    await userEvent.click(within(groups[0]).getByRole("radio", { name: "Na folha" }));
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    expect(await screen.findByText("Diga por que este produtor fica sem o imposto.")).toBeInTheDocument();
    expect(bodies).toEqual([]);
  });

  it("moves between the choices with the arrow keys and checks the focused one (AC-3)", async () => {
    setup();
    renderPage(<ProducerWithholdingsPage partnerId={PRODUCER_ID} />);
    const funrural = (await screen.findAllByRole("group", { name: TAX }))[0];
    within(funrural).getByRole("radio", { name: "Seguir o padrão do imposto: retido na nota" }).focus();
    await userEvent.keyboard("{ArrowDown}");
    expect(within(funrural).getByRole("radio", { name: "Retido na nota" })).toHaveFocus();
    await userEvent.keyboard("{ArrowRight}");
    const payroll = within(funrural).getByRole("radio", { name: "Na folha" });
    expect(payroll).toHaveFocus();
    expect(payroll).toBeChecked();
  });

  it("sends nothing when nothing changed and still confirms", async () => {
    const { bodies } = setup();
    const success = vi.spyOn(notify, "success");
    renderPage(<ProducerWithholdingsPage partnerId={PRODUCER_ID} />);
    await screen.findAllByRole("group", { name: TAX });
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(success).toHaveBeenCalledWith("Alterações salvas."));
    expect(bodies).toEqual([]);
  });

  it("goes back to the partner on Cancelar", async () => {
    setup();
    renderPage(<ProducerWithholdingsPage partnerId={PRODUCER_ID} />);
    await screen.findAllByRole("group", { name: TAX });
    await userEvent.click(screen.getByRole("button", { name: "Cancelar" }));
    expect(router.push).toHaveBeenCalledWith(`/parceiros/${PRODUCER_ID}`);
  });

  it("shows a conflict with the way to read the settings again", async () => {
    const { reads } = setup({ reply: { status: 409, code: "conflict", message: "O registro mudou ao mesmo tempo." } });
    renderPage(<ProducerWithholdingsPage partnerId={PRODUCER_ID} />);
    const groups = await screen.findAllByRole("group", { name: TAX });
    await userEvent.click(within(groups[0]).getByRole("radio", { name: "Retido na nota" }));
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent("O registro mudou ao mesmo tempo.");
    const before = reads.queries.length;
    await userEvent.click(within(alert).getByRole("button", { name: "Atualizar" }));
    await waitFor(() => expect(reads.queries.length).toBeGreaterThan(before));
    await waitFor(() =>
      expect(
        within(screen.getAllByRole("group", { name: TAX })[0]).getByRole("radio", { name: "Seguir o padrão do imposto: retido na nota" }),
      ).toBeChecked(),
    );
  });

  it("keeps the choices and says the error when Atualizar fails", async () => {
    setup({ reply: { status: 409, code: "conflict", message: "O registro mudou ao mesmo tempo." } });
    const said = vi.spyOn(notify, "error");
    renderPage(<ProducerWithholdingsPage partnerId={PRODUCER_ID} />);
    const groups = await screen.findAllByRole("group", { name: TAX });
    const choice = within(groups[0]).getByRole("radio", { name: "Na folha" });
    await userEvent.click(choice);
    await userEvent.type(screen.getByRole("textbox", { name: "Por que este produtor fica sem o imposto?" }), "Paga na folha de pagamento");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    const alert = await screen.findByRole("alert");
    server.use(
      http.get("/producer-withholdings/{producer_id}", ({ response }) =>
        response(500).json(errorBody("internal", "Erro interno.")),
      ),
    );
    await userEvent.click(within(alert).getByRole("button", { name: "Atualizar" }));
    await waitFor(() => expect(said).toHaveBeenCalledWith("Erro interno."));
    expect(choice).toBeInTheDocument();
    expect(choice).toBeChecked();
    expect(alert).toBeInTheDocument();
  });

  it("shows a removed tax's refusal and reads the taxes again", async () => {
    const { reads } = setup({ reply: { status: 404, code: "not_found", message: "Registro não encontrado." } });
    renderPage(<ProducerWithholdingsPage partnerId={PRODUCER_ID} />);
    const groups = await screen.findAllByRole("group", { name: TAX });
    await userEvent.click(within(groups[0]).getByRole("radio", { name: "Na folha" }));
    await userEvent.type(screen.getByRole("textbox", { name: "Por que este produtor fica sem o imposto?" }), "Paga na folha de pagamento");
    const before = reads.queries.length;
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("Registro não encontrado.");
    await waitFor(() => expect(reads.queries.length).toBeGreaterThan(before));
  });

  it("shows the settings read-only to a member who cannot change them", async () => {
    setup({
      data: producerWithholdings([aProducerTax({ setting: false, withheld: false })]),
    });
    renderPage(<ProducerWithholdingsPage partnerId={PRODUCER_ID} />, {
      membership: restrictedTo("withholding_tax:read", "partner:read"),
    });
    expect(await screen.findByText("Você pode ver estes dados, mas não pode alterá-los.")).toBeInTheDocument();
    expect(screen.getByText("na folha, definido para este parceiro")).toBeInTheDocument();
    expect(screen.queryByRole("radio")).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Voltar" }));
    expect(router.push).toHaveBeenCalledWith(`/parceiros/${PRODUCER_ID}`);
  });

  it("invites registering a tax when the company has none", async () => {
    setup({ data: producerWithholdings([]) });
    renderPage(<ProducerWithholdingsPage partnerId={PRODUCER_ID} />);
    expect(await screen.findByRole("heading", { name: "Nenhum imposto cadastrado" })).toBeInTheDocument();
    expect(
      screen.getByText("Cadastre os impostos que a companhia retém para definir como cada produtor é tratado."),
    ).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Cadastrar imposto" })).toHaveAttribute(
      "href",
      "/financeiro/impostos-retidos/impostos/novo",
    );
  });

  it("shows the not-found state for a partner that does not exist", async () => {
    servePartners([]);
    serveWithholdingTaxes([]);
    serveProducerWithholdings(() => settings);
    renderPage(<ProducerWithholdingsPage partnerId={PRODUCER_ID} />);
    expect(await screen.findByRole("link", { name: "Voltar para parceiros" })).toHaveAttribute("href", "/parceiros");
  });

  it("refuses a member without withholding_tax:read", async () => {
    renderPage(<ProducerWithholdingsPage partnerId={PRODUCER_ID} />, { membership: restrictedTo("partner:read") });
    expect(await screen.findByRole("heading", { name: /permissão/i })).toBeInTheDocument();
  });
});
