import { configure, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";

import { LINK_NOT_ALLOWED_MESSAGE, linkNotAllowedHandler } from "../test/link-refusal";
import { renderPage } from "../test/helpers";
import { InvoiceAttachPage } from "./invoice-attach-form";

vi.hoisted(async () => {
  const { installNodeMultipart } = await import("@/test/node-multipart");
  await installNodeMultipart();
});

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 60_000 });
configure({ asyncUtilTimeout: 5_000 });

const importOnly = { role: "restricted", permissions: ["invoice_import:create"], member_id: null } as const;
const linker = { role: "restricted", permissions: ["invoice:create"], member_id: null } as const;

beforeEach(() => resetNavigation());

describe("attaching a note with only invoice_import:create (AC-41, AC-43)", () => {
  it("lets the member in but offers no step to link the note to an operation", async () => {
    renderPage(<InvoiceAttachPage />, { membership: importOnly });

    await userEvent.upload(await screen.findByLabelText("XML da nota (opcional)"), new File(["<nfe/>"], "nf.xml"));

    expect(screen.queryByRole("button", { name: "Continuar" })).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Anexar nota" })).toBeInTheDocument();
    expect(screen.queryByText("A que a nota se refere")).not.toBeInTheDocument();
  });

  it("sends the note without operation_id, even when the address presets one", async () => {
    const bodies: string[] = [];
    server.use(
      http.post("/invoices", async ({ request }) => {
        bodies.push(await request.text());
        return new Response(null, { status: 500 });
      }),
    );
    renderPage(<InvoiceAttachPage operation="purchase" operationId="11111111-1111-4111-8111-111111111111" />, {
      membership: importOnly,
    });

    await userEvent.upload(await screen.findByLabelText("XML da nota (opcional)"), new File(["<nfe/>"], "nf.xml"));
    await userEvent.click(screen.getByRole("button", { name: "Anexar nota" }));

    await vi.waitFor(() => expect(bodies.length).toBe(1));
    expect(bodies[0]).not.toContain("operation_id");
  });

  it("still offers the link step to someone with invoice:create", async () => {
    renderPage(<InvoiceAttachPage />, { membership: linker });

    await userEvent.upload(await screen.findByLabelText("XML da nota (opcional)"), new File(["<nfe/>"], "nf.xml"));

    expect(screen.getByRole("button", { name: "Continuar" })).toBeInTheDocument();
  });

  it("shows the refusal text when the API answers 403 invoice_link_not_allowed", async () => {
    server.use(linkNotAllowedHandler());
    renderPage(<InvoiceAttachPage operation="purchase" operationId="11111111-1111-4111-8111-111111111111" />, {
      membership: linker,
    });

    await userEvent.upload(await screen.findByLabelText("XML da nota (opcional)"), new File(["<nfe/>"], "nf.xml"));
    await userEvent.click(screen.getByRole("button", { name: "Continuar" }));
    await userEvent.click(await screen.findByRole("button", { name: "Anexar nota" }));

    expect(await screen.findByText(LINK_NOT_ALLOWED_MESSAGE)).toBeInTheDocument();
  });
});
