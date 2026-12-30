import { screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import type { components } from "@/lib/api/schema";
import type { Membership } from "@/lib/permissions";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { renderInCompany } from "@/test/render";

import { certificateNotice } from "./certificate-expiry-notice";
import { NoticeBell } from "./notice-bell";

type Profile = components["schemas"]["ProfileData"];

const OWNER: Membership = { role: "owner", permissions: [] };
const NOW = Date.parse("2026-10-14T15:00:00Z");

const expiring = (detail: string, isSoon = false) => ({
  isUrgent: false,
  isSoon,
  title: "Certificado digital vencendo",
  detail,
});

describe("certificateNotice", () => {
  it.each([
    ["2026-11-14T15:00:00Z", null],
    ["2026-11-13T23:00:00Z", expiring("Vence em 30 dias")],
    ["2026-10-22T12:00:00Z", expiring("Vence em 8 dias")],
    ["2026-10-21T12:00:00Z", expiring("Vence em 7 dias, em 21/10/2026", true)],
    ["2026-10-15T12:00:00Z", expiring("Vence amanhã, em 15/10/2026", true)],
    ["2026-10-14T20:00:00Z", expiring("Vence hoje, em 14/10/2026", true)],
    [
      "2026-10-14T14:00:00Z",
      {
        isUrgent: true,
        isSoon: false,
        title: "Certificado digital vencido",
        detail: "Venceu em 14/10/2026. A companhia não pode emitir notas fiscais.",
      },
    ],
  ])("for a certificate that expires at %s", (expiresAt, notice) => {
    expect(certificateNotice(expiresAt, NOW)).toEqual(notice);
  });

  it("counts the days on the Brasília calendar", () => {
    expect(certificateNotice("2026-10-15T02:00:00Z", NOW)?.detail).toBe("Vence hoje, em 14/10/2026");
  });
});

function profileWith(expiresAt: string | null): Profile {
  return {
    company_id: "c1",
    legal_name: "Cerealista Boa Safra Ltda",
    trade_name: null,
    document: "11222333000181",
    document_kind: "cnpj",
    state_registration: "123456789",
    tax_regime: "normal",
    address: {
      street: "Rua A",
      number: "1",
      complement: null,
      district: "Centro",
      city: "Bauru",
      city_code: "3506003",
      state: "SP",
      zip: "17000000",
    },
    environment: "homologation",
    series: 1,
    next_number: 1,
    next_production_number: null,
    next_number_locked: false,
    next_production_number_locked: false,
    payment_means: null,
    certificate: expiresAt ? { owner: "CEREALISTA BOA SAFRA", expires_at: expiresAt } : null,
    updated_at: "2026-10-10T11:00:00Z",
  };
}

describe("the certificate notice in the bell", () => {
  beforeEach(() => {
    vi.useFakeTimers({ shouldAdvanceTime: true, now: NOW });
  });
  afterEach(() => {
    vi.useRealTimers();
  });

  it("warns with the days left and links to sending a new certificate", async () => {
    server.use(
      http.get("/fiscal-profile", ({ response }) =>
        response(200).json({ data: profileWith("2026-10-21T12:00:00Z") }),
      ),
    );
    renderInCompany(<NoticeBell kind="farm" membership={OWNER} />);

    await userEvent.click(await screen.findByRole("button", { name: "Avisos: 1" }));

    expect(
      screen.getByRole("link", { name: /^Notas fiscais: ?Certificado digital vencendo\. ?Vence em 7 dias, em 21\/10\/2026$/ }),
    ).toHaveAttribute(
      "href",
      "/fiscal/perfil?certificado=enviar",
    );
    expect(screen.queryByRole("status")).not.toBeInTheDocument();
  });

  it.each([
    ["without a profile", undefined],
    ["without a certificate", null],
    ["far from the date", "2027-01-01T12:00:00Z"],
  ])("has no notice and no error %s", async (_case, expiresAt) => {
    if (expiresAt !== undefined) {
      server.use(
        http.get("/fiscal-profile", ({ response }) => response(200).json({ data: profileWith(expiresAt) })),
      );
    }
    renderInCompany(<NoticeBell kind="farm" membership={OWNER} />);

    await userEvent.click(screen.getByRole("button", { name: "Avisos" }));

    expect(await screen.findByText("Nenhum aviso.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Avisos", hidden: true })).toHaveTextContent("");
  });

  it("never asks for the profile of a company when the member is not an owner", async () => {
    let calls = 0;
    server.use(
      http.get("/fiscal-profile", ({ response }) => {
        calls += 1;
        return response(200).json({ data: profileWith("2026-10-21T12:00:00Z") });
      }),
    );
    renderInCompany(<NoticeBell kind="farm" membership={{ role: "restricted", permissions: ["partner:read"] }} />);

    await userEvent.click(screen.getByRole("button", { name: "Avisos" }));

    expect(await screen.findByText("Nenhum aviso.")).toBeInTheDocument();
    expect(calls).toBe(0);
  });
});
