import { screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { NuqsTestingAdapter } from "nuqs/adapters/testing";
import { beforeEach, describe, expect, it, vi } from "vitest";

import type { ActiveCompany } from "@/lib/account/active-company-context";
import { aCompany, aUser, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { renderInCompany } from "@/test/render";

import { ActiveCompanyPurgePage } from "./company-purge-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const COMPANY = aCompany({ id: "c1" });
const OWNER: ActiveCompany["membership"] = {
  member_id: "01960000-0000-7000-8000-0000000000a1",
  role: "owner",
  permissions: [],
};

function serve(me: ReturnType<typeof aUser>) {
  const requests: unknown[] = [];
  server.use(
    http.get("/me", ({ response }) => response(200).json({ data: me })),
    http.get("/company", ({ response }) => response(200).json({ data: COMPANY })),
    http.post("/company/purge", async ({ request, response }) => {
      const body = await request.json();
      requests.push(body);
      return response(202).json({
        data: {
          id: "p1",
          company_id: "c1",
          requested_by: "01960000-0000-7000-8000-000000000001",
          channel: body.channel,
          status: "awaiting_code",
          purge_at: null,
          canceled_by: null,
          created_at: "2026-10-16T17:30:00Z",
        },
      });
    }),
  );
  return requests;
}

function renderPage() {
  return renderInCompany(
    <NuqsTestingAdapter hasMemory>
      <ActiveCompanyPurgePage />
    </NuqsTestingAdapter>,
    { company: COMPANY, membership: OWNER },
  );
}

describe("ActiveCompanyPurgePage with an unproven contact", { timeout: 30_000 }, () => {
  beforeEach(() => resetNavigation());

  it("sends the code by WhatsApp only when the e-mail is not confirmed (AC-25)", async () => {
    const requests = serve(aUser({ email_proven: false }));
    renderPage();

    expect(
      await screen.findByText("O código vai por WhatsApp para (14) •••••-1111. Seu e-mail ainda não foi confirmado."),
    ).toBeInTheDocument();
    expect(screen.queryByRole("radio")).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Receber código" }));

    expect(await screen.findByRole("heading", { level: 2, name: "Confirme o pedido" })).toBeInTheDocument();
    expect(requests).toEqual([{ channel: "whatsapp" }]);
    expect(screen.getByText(/^Enviamos um código de 6 dígitos por WhatsApp para \(14\) •••••-1111\./)).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Receber em outro lugar" })).not.toBeInTheDocument();
  });

  it("sends the code by e-mail only when the celular is not confirmed (AC-31)", async () => {
    const requests = serve(aUser({ phone_proven: false }));
    renderPage();

    expect(
      await screen.findByText("O código vai por e-mail para l•••@fazenda.com.br. Seu celular ainda não foi confirmado."),
    ).toBeInTheDocument();
    expect(screen.queryByRole("radio")).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Receber código" }));

    expect(await screen.findByRole("heading", { level: 2, name: "Confirme o pedido" })).toBeInTheDocument();
    expect(requests).toEqual([{ channel: "email" }]);
    expect(screen.getByText(/^Enviamos um código de 6 dígitos para l•••@fazenda\.com\.br\./)).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Receber em outro lugar" })).not.toBeInTheDocument();
  });

  it("shows the API's refusal of the WhatsApp channel in the step's alert", async () => {
    const message = "Seu celular ainda não foi confirmado. Receba o código por e-mail.";
    serve(aUser());
    server.use(
      http.post("/company/purge", ({ response }) => response(422).json(errorBody("invalid", message, "channel"))),
    );
    renderPage();

    await userEvent.click(await screen.findByRole("button", { name: "Receber código" }));

    expect(await screen.findByRole("alert")).toHaveTextContent(message);
  });
});
