import { screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import type { components } from "@/lib/api/schema";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { renderInCompany } from "@/test/render";

import { CertificateExpiryBanner, certificateNotice } from "./certificate-expiry-banner";

type Profile = components["schemas"]["ProfileData"];

const NOW = Date.parse("2026-10-14T15:00:00Z");

describe("certificateNotice", () => {
  it.each([
    ["2026-11-14T15:00:00Z", null],
    ["2026-11-13T23:00:00Z", { variant: "info", text: "O certificado digital vence em 30 dias (13/11/2026)." }],
    ["2026-10-22T12:00:00Z", { variant: "info", text: "O certificado digital vence em 8 dias (22/10/2026)." }],
    ["2026-10-21T12:00:00Z", { variant: "warning", text: "O certificado digital vence em 7 dias (21/10/2026)." }],
    ["2026-10-15T12:00:00Z", { variant: "warning", text: "O certificado digital vence amanhã (15/10/2026)." }],
    ["2026-10-14T20:00:00Z", { variant: "warning", text: "O certificado digital vence hoje (14/10/2026)." }],
    [
      "2026-10-14T14:00:00Z",
      {
        variant: "destructive",
        text: "O certificado digital venceu em 14/10/2026 e a companhia não pode emitir notas fiscais.",
      },
    ],
  ])("for a certificate that expires at %s", (expiresAt, notice) => {
    expect(certificateNotice(expiresAt, NOW)).toEqual(notice);
  });

  it("counts the days on the Brasília calendar", () => {
    expect(certificateNotice("2026-10-15T02:00:00Z", NOW)?.text).toBe(
      "O certificado digital vence hoje (14/10/2026).",
    );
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

describe("CertificateExpiryBanner", () => {
  beforeEach(() => {
    vi.useFakeTimers({ shouldAdvanceTime: true, now: NOW });
  });
  afterEach(() => {
    vi.useRealTimers();
  });

  it("warns with the date and links to sending a new certificate", async () => {
    server.use(
      http.get("/fiscal-profile", ({ response }) =>
        response(200).json({ data: profileWith("2026-10-21T12:00:00Z") }),
      ),
    );
    renderInCompany(<CertificateExpiryBanner />);

    const banner = await screen.findByRole("status");
    expect(banner).toHaveTextContent("O certificado digital vence em 7 dias (21/10/2026).");
    expect(screen.getByRole("link", { name: "Enviar novo certificado" })).toHaveAttribute(
      "href",
      "/fiscal/perfil?certificado=enviar",
    );
  });

  it("draws nothing without a profile, without a certificate, or far from the date", async () => {
    const { unmount } = renderInCompany(<CertificateExpiryBanner />);
    await vi.advanceTimersByTimeAsync(50);
    expect(screen.queryByRole("status")).not.toBeInTheDocument();
    unmount();

    server.use(
      http.get("/fiscal-profile", ({ response }) => response(200).json({ data: profileWith(null) })),
    );
    const second = renderInCompany(<CertificateExpiryBanner />);
    await vi.advanceTimersByTimeAsync(50);
    expect(screen.queryByRole("status")).not.toBeInTheDocument();
    second.unmount();

    server.use(
      http.get("/fiscal-profile", ({ response }) =>
        response(200).json({ data: profileWith("2027-01-01T12:00:00Z") }),
      ),
    );
    renderInCompany(<CertificateExpiryBanner />);
    await vi.advanceTimersByTimeAsync(50);
    expect(screen.queryByRole("status")).not.toBeInTheDocument();
  });
});
