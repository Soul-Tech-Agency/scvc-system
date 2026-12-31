import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { todayInBrasilia } from "@/lib/period";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { restrictedTo } from "@/test/render";
import { failTheReread } from "@/test/reread";

import { renderPage } from "../../test/helpers";
import { CATEGORY_ID, CONTRACT_ID, aLink, aPreview, aServiceContract, aStatement, anItem } from "../test/factories";
import { apiError, serveLinks, servePreview, serveServiceContract } from "../test/serve";
import { StatementFormPage, echoLine, previewAnnouncement } from "./statement-form-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const SECOND_TICKET = "01960000-0000-7000-8000-000000000102";

function serveCategories() {
  server.use(
    http.get("/categories", ({ response }) =>
      response(200).json({
        data: [
          {
            id: CATEGORY_ID,
            name: "Receita de limpeza",
            kind: "income",
            system_key: null,
            is_payroll: false,
            created_at: "2026-11-01T12:00:00Z",
            deleted_at: null,
          },
        ],
        meta: { page: 1, per_page: 100, total: 1 },
      } as never),
    ),
  );
}

function serveRegister(handler: () => Response) {
  const bodies: unknown[] = [];
  server.use(
    http.post("/service-statements", async ({ request }) => {
      bodies.push(await request.json());
      return handler() as never;
    }),
  );
  return bodies;
}

describe("StatementFormPage", () => {
  it("previews a period and confirms exactly what was previewed", async () => {
    const user = userEvent.setup();
    serveServiceContract(aServiceContract({ lines: [{ service_type: "cleaning", pricing: "per_sack", price: 150, base_moisture: null }] }));
    serveLinks([aLink()]);
    serveCategories();
    const previews = servePreview(
      aPreview({
        items: [anItem()],
        total: 75_300,
        flagged: [{ ticket_id: SECOND_TICKET, scale_code: "48240", second_weighing_at: null, code: "ticket_without_moisture" }],
      }),
    );
    const bodies = serveRegister(() => Response.json({ data: aStatement() }, { status: 201 }));
    const success = vi.spyOn(notify, "success").mockImplementation(() => undefined as never);
    renderPage(<StatementFormPage contractId={CONTRACT_ID} />);

    await user.click(await screen.findByRole("button", { name: "Calcular prévia" }));
    await waitFor(() => expect(previews.bodies).toHaveLength(1));
    expect(previews.bodies[0]).toEqual({
      service_contract_id: CONTRACT_ID,
      from: "2026-11-01",
      until: todayInBrasilia() < "2026-12-31" ? todayInBrasilia() : "2026-12-31",
    });
    expect(await screen.findByRole("heading", { name: "2. Prévia" })).toBeInTheDocument();
    expect(screen.getAllByText("502,00 sc × R$ 1,50").length).toBeGreaterThan(0);
    expect(screen.getByText("Ficaram de fora (1)")).toBeInTheDocument();
    expect(screen.getByText("Sem umidade")).toBeInTheDocument();
    expect(
      screen.getByText(
        "Este ticket não tem umidade medida, ou o desconto não estava marcado como umidade quando ele chegou. Marque o código em Descontos da balança, valendo também para os já recebidos, ou corrija o ticket na balança.",
      ),
    ).toBeInTheDocument();
    await waitFor(() => expect(screen.getByRole("button", { name: "Confirmar medição" })).toBeEnabled());
    await user.click(screen.getByRole("button", { name: "Confirmar medição" }));
    await waitFor(() =>
      expect(bodies).toEqual([
        {
          service_contract_id: CONTRACT_ID,
          contract_version: 3,
          ticket_ids: ["01960000-0000-7000-8000-000000000101"],
          issued_on: todayInBrasilia(),
          category_id: CATEGORY_ID,
          total: 75_300,
        },
      ]),
    );
    expect(success).toHaveBeenCalledWith("Medição confirmada.");
  });

  it("marks the preview stale after a change and disables the confirmation", async () => {
    const user = userEvent.setup();
    serveServiceContract(aServiceContract());
    serveLinks([aLink()]);
    serveCategories();
    servePreview(aPreview());
    renderPage(<StatementFormPage contractId={CONTRACT_ID} />);
    await user.click(await screen.findByRole("button", { name: "Calcular prévia" }));
    await screen.findByRole("heading", { name: "2. Prévia" });
    await user.click(screen.getByRole("radio", { name: /Tickets escolhidos/ }));
    expect(await screen.findByText("Você mudou a escolha. Calcule a prévia de novo.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Confirmar medição" })).toBeDisabled();
  });

  it("shows the API's message on statement_changed and redoes the preview", async () => {
    const user = userEvent.setup();
    serveServiceContract(aServiceContract({ lines: [{ service_type: "cleaning", pricing: "per_sack", price: 150, base_moisture: null }] }));
    serveLinks([aLink()]);
    serveCategories();
    let total = 301_200;
    const previews = servePreview(() => aPreview({ total }));
    const message =
      "O contrato mudou desde a prévia (preços, tickets ou medições), ou o total não bate. Confira as medições do contrato e refaça a prévia.";
    serveRegister(() => Response.json(apiError("statement_changed", message), { status: 409 }));
    renderPage(<StatementFormPage contractId={CONTRACT_ID} />);
    await user.click(await screen.findByRole("button", { name: "Calcular prévia" }));
    await screen.findByRole("heading", { name: "2. Prévia" });
    await waitFor(() => expect(screen.getByRole("button", { name: "Confirmar medição" })).toBeEnabled());
    await user.click(screen.getByRole("button", { name: "Confirmar medição" }));
    expect(await screen.findByText(message)).toBeInTheDocument();
    total = 310_000;
    await user.click(screen.getByRole("button", { name: "Refazer a prévia" }));
    await waitFor(() => expect(previews.bodies).toHaveLength(2));
    expect(await screen.findByText("O total mudou de R$ 3.012,00 para R$ 3.100,00. Confira e confirme de novo.")).toBeInTheDocument();
  });

  it("takes a ticket out and recalculates with the rest", async () => {
    const user = userEvent.setup();
    serveServiceContract(aServiceContract());
    serveLinks([aLink()]);
    serveCategories();
    const previews = servePreview(
      aPreview({
        billable_ticket_ids: ["01960000-0000-7000-8000-000000000101", SECOND_TICKET],
        items: [anItem(), anItem({ ticket_id: SECOND_TICKET, scale_code: "48240" })],
      }),
    );
    renderPage(<StatementFormPage contractId={CONTRACT_ID} />);
    await user.click(await screen.findByRole("button", { name: "Calcular prévia" }));
    await screen.findByRole("heading", { name: "2. Prévia" });
    const [takeOut] = screen.getAllByRole("button", { name: "Tirar o ticket 48240 da medição" });
    await user.click(takeOut as HTMLElement);
    await waitFor(() => expect(previews.bodies).toHaveLength(2));
    expect(previews.bodies[1]).toEqual({
      service_contract_id: CONTRACT_ID,
      ticket_ids: ["01960000-0000-7000-8000-000000000101"],
    });
    expect(await screen.findByText("Você tirou 1 ticket desta medição")).toBeInTheDocument();
  });

  it("asks to link tickets first", async () => {
    serveServiceContract(aServiceContract());
    serveLinks([]);
    renderPage(<StatementFormPage contractId={CONTRACT_ID} />);
    expect(await screen.findByText("Vincule os tickets do cliente antes de gerar a medição.")).toBeInTheDocument();
  });

  it("says why Atualizar could not read the contract", async () => {
    const user = userEvent.setup();
    const error = vi.spyOn(notify, "error").mockImplementation(() => undefined as never);
    serveServiceContract(aServiceContract({ status: "closed" }));
    server.use(
      http.post("/service-contracts/{id}/reopen", ({ response }) => response(409).json(apiError("conflict", "Registro alterado."))),
    );
    const { queryClient } = renderPage(<StatementFormPage contractId={CONTRACT_ID} />);
    await user.click(await screen.findByRole("button", { name: "Reabrir contrato" }));
    const dialog = await screen.findByRole("alertdialog");
    await user.type(within(dialog).getByRole("textbox", { name: /Motivo da reabertura/ }), "Encerrado por engano.");
    await user.click(within(dialog).getByRole("button", { name: "Reabrir contrato" }));
    const refresh = await screen.findByRole("button", { name: "Atualizar" });
    await failTheReread(queryClient, "/service-contracts/:id");
    await user.click(refresh);
    await waitFor(() => expect(error).toHaveBeenCalledWith("Erro interno."));
  });

  it("explains a closed contract", async () => {
    serveServiceContract(aServiceContract({ status: "closed" }));
    renderPage(<StatementFormPage contractId={CONTRACT_ID} />);
    expect(
      await screen.findByText(
        "Este contrato de serviço está encerrado e não aceita novas medições. Para cobrar de novo, o dono precisa reabrir o contrato.",
      ),
    ).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Reabrir contrato" })).toBeInTheDocument();
  });

  it("leaves the reopening of a closed contract to the owner", async () => {
    serveServiceContract(aServiceContract({ status: "closed" }));
    renderPage(<StatementFormPage contractId={CONTRACT_ID} />, {
      membership: restrictedTo("service_statement:create", "service_contract:read", "service_contract:update"),
    });
    expect(await screen.findByRole("link", { name: "Voltar ao contrato" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Reabrir contrato" })).not.toBeInTheDocument();
  });

  it("needs service_statement:create and service_contract:read", async () => {
    serveServiceContract(aServiceContract());
    renderPage(<StatementFormPage contractId={CONTRACT_ID} />, { membership: restrictedTo("service_statement:create") });
    expect(await screen.findByText("Sem permissão para ver esta página")).toBeInTheDocument();
  });

  it("works out the due date of the echo line", () => {
    const contract = aServiceContract();
    const echo = (...args: Parameters<typeof echoLine>) => echoLine(...args).replace(/\u00a0/g, " ");
    expect(echo(contract, 75_300, "2026-11-24")).toBe(
      "A conta a receber de Prado Cereais, de R$ 753,00, vence em 24/12/2026.",
    );
    expect(echo(aServiceContract({ payment_modality: "term", payment_term_days: null, payment_due_on: "2026-11-01" }), 100, "2026-11-24")).toBe(
      "A conta a receber de Prado Cereais, de R$ 1,00, vence em 24/11/2026.",
    );
    expect(echo(contract, 0, "2026-11-24")).toBe("Com total de R$ 0,00 não é criada conta a receber.");
  });

  it("leaves the echo line out when the due date passes the year 9999", () => {
    expect(echoLine(aServiceContract(), 75_300, "9999-12-31")).toBe("");
  });
});

describe("previewAnnouncement", () => {
  const flag = (n: number) => ({
    ticket_id: `01960000-0000-7000-8000-00000000020${n}`,
    code: "ticket_without_moisture" as const,
    scale_code: `4830${n}`,
    second_weighing_at: "2026-11-14T18:02:00Z",
  });
  const plain = (text: string) => text.replace(/\u00a0/g, " ");

  it("says 1 ficou de fora for one ticket left out", () => {
    expect(plain(previewAnnouncement(aPreview({ flagged: [flag(1)] })))).toBe("Prévia calculada: 1 ticket, R$ 3.012,00. 1 ficou de fora.");
  });

  it("keeps the plural for none or several left out", () => {
    expect(plain(previewAnnouncement(aPreview({ flagged: [] })))).toMatch(/\. 0 ficaram de fora\.$/);
    expect(plain(previewAnnouncement(aPreview({ flagged: [flag(1), flag(2)] })))).toMatch(/\. 2 ficaram de fora\.$/);
  });
});
