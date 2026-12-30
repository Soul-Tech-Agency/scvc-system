import { screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { aCompany } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { renderInCompany } from "@/test/render";

import { NoticeBell } from "./notice-bell";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

describe("canceled notes of a closed month in the bell", () => {
  beforeEach(() => resetNavigation());

  it("tells an owner which note of which month, with the way to the month", async () => {
    server.use(
      http.get("/period-closes/changed", ({ response }) =>
        response(200).json({
          data: [{ month: "2026-03", invoice_id: "n1", invoice_number: 42, occurred_at: "2026-05-02T12:00:00Z" }],
        }),
      ),
    );
    renderInCompany(<NoticeBell kind="farm" membership={{ role: "owner", permissions: [] }} />, {
      company: aCompany({ kind: "farm" }),
    });

    await userEvent.click(await screen.findByRole("button", { name: "Avisos: 1" }));

    expect(screen.getByRole("link", { name: /Nota cancelada depois do fechamento/ })).toHaveAttribute(
      "href",
      "/financeiro/fechamento/2026-03",
    );
    expect(
      screen.getByText("A nota 42 de 03/2026 foi cancelada na SEFAZ depois do fechamento do mês."),
    ).toBeInTheDocument();
  });
});
