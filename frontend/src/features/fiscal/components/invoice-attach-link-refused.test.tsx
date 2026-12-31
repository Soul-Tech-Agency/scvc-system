import { configure, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { pageOf } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import { ALREADY_IN_SYSTEM, ASK_WHO_EDITS, duplicateNote } from "../test/duplicate-note";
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

describe("attaching a note that is already in the system", () => {
  const OPERATION_ID = "11111111-1111-4111-8111-111111111111";
  const LIST_LINK = { name: "Procurar na lista de notas" };

  async function sendXml(operation: string, permissions: string[]) {
    server.use(
      http.get("/invoices", ({ response }) => response(200).json(pageOf([]))),
      http.post("/invoices", ({ response }) => response.untyped(duplicateNote())),
    );
    renderPage(<InvoiceAttachPage operation={operation} operationId={OPERATION_ID} />, {
      membership: restrictedTo("invoice:create", ...permissions),
    });
    await userEvent.upload(await screen.findByLabelText("XML da nota (opcional)"), new File(["<nfe/>"], "nf.xml"));
    await userEvent.click(screen.getByRole("button", { name: "Continuar" }));
    await userEvent.click(await screen.findByRole("button", { name: "Anexar nota" }));
  }

  it.each([
    ["purchase", "à compra"],
    ["input_purchase", "à compra"],
    ["freight", "ao frete"],
  ])("tells how to link it to the %s", async (operation, target) => {
    await sendXml(operation, ["invoice:read", "invoice:update"]);
    expect(await screen.findByText(ALREADY_IN_SYSTEM.replace("à compra", target))).toBeInTheDocument();
    expect(screen.getByRole("link", LIST_LINK)).toHaveAttribute("href", "/fiscal/notas");
  });

  it("asks who can't edit notes to ask who can, still leading to the list", async () => {
    await sendXml("purchase", ["invoice:read"]);
    expect(await screen.findByText(ASK_WHO_EDITS)).toBeInTheDocument();
    expect(screen.getByRole("link", LIST_LINK)).toBeInTheDocument();
  });

  it("leaves the list out for who can't open it", async () => {
    await sendXml("purchase", ["invoice:update"]);
    expect(await screen.findByText(ASK_WHO_EDITS)).toBeInTheDocument();
    expect(screen.queryByRole("link", LIST_LINK)).not.toBeInTheDocument();
  });

  it("also tells who only imports, on the only step there is", async () => {
    server.use(http.post("/invoices", ({ response }) => response.untyped(duplicateNote())));
    renderPage(<InvoiceAttachPage />, { membership: importOnly });
    await userEvent.upload(await screen.findByLabelText("XML da nota (opcional)"), new File(["<nfe/>"], "nf.xml"));
    await userEvent.click(screen.getByRole("button", { name: "Anexar nota" }));

    expect(await screen.findByRole("alert")).toHaveTextContent(ASK_WHO_EDITS);
    expect(screen.getAllByRole("alert")).toHaveLength(1);
  });
});
