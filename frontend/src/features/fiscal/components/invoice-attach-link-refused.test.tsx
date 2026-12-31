import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import type { Invoice } from "@/lib/records/invoices";
import { anInvoice, errorBody, pageOf } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import { ALREADY_IN_SYSTEM, ANY_OPERATION, ASK_WHO_EDITS, duplicateNote } from "../test/duplicate-note";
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

  describe("after a note is attached, by who can't open it", () => {
    const xmlField = () => screen.findByLabelText("XML da nota (opcional)");
    const attachXml = async (name: string) => {
      await userEvent.upload(await xmlField(), new File(["<nfe/>"], name));
      await userEvent.click(screen.getByRole("button", { name: "Anexar nota" }));
    };
    const serveAttached = (restored: boolean) => {
      const sent = { count: 0 };
      server.use(
        http.post("/invoices", ({ response }) => {
          sent.count += 1;
          return response.untyped(
            Response.json({ data: { id: `n${sent.count}` }, ignored: [], restored }, { status: restored ? 200 : 201 }),
          );
        }),
      );
      return sent;
    };

    it("says so and stays on the empty form, ready for the next note", async () => {
      const success = vi.spyOn(notify, "success");
      const sent = serveAttached(false);
      renderPage(<InvoiceAttachPage />, { membership: importOnly });

      await attachXml("first.xml");
      await waitFor(() => expect(success).toHaveBeenCalledWith("Nota anexada."));
      await waitFor(() => expect(screen.queryByText("first.xml")).not.toBeInTheDocument());
      expect(await screen.findByRole("button", { name: "Continuar" })).toBeInTheDocument();

      await attachXml("second.xml");
      await waitFor(() => expect(sent.count).toBe(2));
      await waitFor(() => expect(success).toHaveBeenCalledTimes(2));
      expect(router.push).not.toHaveBeenCalled();
    });

    it("closes the window of a restored note over the empty form", async () => {
      serveAttached(true);
      renderPage(<InvoiceAttachPage />, { membership: importOnly });
      await attachXml("first.xml");

      const dialog = await screen.findByRole("dialog", { name: "Nota restaurada" });
      expect(dialog).toHaveTextContent("Esta nota estava removida e voltou para a lista.");
      await userEvent.click(within(dialog).getAllByRole("button", { name: "Fechar" })[0]);

      await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
      expect(screen.queryByText("first.xml")).not.toBeInTheDocument();
      await waitFor(async () => expect(await xmlField()).toHaveFocus());
      expect(router.push).not.toHaveBeenCalled();
    });

    it("goes back to the operation it came from", async () => {
      serveAttached(false);
      renderPage(<InvoiceAttachPage returnPath="/comercial/compras/p1" />, { membership: importOnly });
      await attachXml("first.xml");

      await waitFor(() => expect(router.push.mock.calls).toEqual([["/comercial/compras/p1"]]));
    });

    it("leads nowhere it can't open: no link to the list, and Cancelar goes to the import", async () => {
      renderPage(<InvoiceAttachPage />, { membership: importOnly });
      await xmlField();

      expect(screen.queryByRole("link", { name: "Notas" })).not.toBeInTheDocument();
      await userEvent.click(screen.getByRole("button", { name: "Cancelar" }));
      expect(router.push.mock.calls).toEqual([["/fiscal/importar"]]);
    });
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

  const RETURN = "/comercial/compras/p1";
  const CAN_LINK = ["invoice:read", "invoice:update"];
  const KEY = "35261011222333000181550010000000121000000120";
  const XML = `<nfeProc xmlns="http://www.portalfiscal.inf.br/nfe"><NFe><infNFe Id="NFe${KEY}"><ide><dhEmi>2026-10-14T23:12:00-03:00</dhEmi></ide><emit><CNPJ>11222333000181</CNPJ></emit></infNFe></NFe></nfeProc>`;

  const theNote = (link: Partial<Invoice> = {}) =>
    anInvoice({
      id: "found",
      number: "4821",
      access_key: KEY,
      direction: "received",
      issue: null,
      operation: null,
      operation_id: null,
      ...link,
    });

  async function sendXml(
    operation: string,
    permissions: string[],
    { xml = "<nfe/>", ofTheDay = [] }: { xml?: string; ofTheDay?: Invoice[] | null } = {},
  ) {
    const asked: URLSearchParams[] = [];
    server.use(
      http.get("/invoices", ({ request, response }) => {
        const query = new URL(request.url).searchParams;
        if (!query.has("document")) return response(200).json(pageOf([]));
        asked.push(query);
        return ofTheDay
          ? response(200).json(pageOf(ofTheDay))
          : response.untyped(Response.json(errorBody("internal", "Não foi possível ler as notas."), { status: 500 }));
      }),
      http.post("/invoices", ({ response }) => response.untyped(duplicateNote())),
    );
    renderPage(<InvoiceAttachPage operation={operation} operationId={OPERATION_ID} returnPath={RETURN} />, {
      membership: restrictedTo("invoice:create", ...permissions),
    });
    await userEvent.upload(await screen.findByLabelText("XML da nota (opcional)"), new File([xml], "nf.xml"));
    await userEvent.click(screen.getByRole("button", { name: "Continuar" }));
    await userEvent.click(await screen.findByRole("button", { name: "Anexar nota" }));
    return asked;
  }

  it.each([
    ["purchase", "Ligar à compra"],
    ["input_purchase", "Ligar à compra"],
    ["freight", "Ligar ao frete"],
    ["sale", "Ligar à venda"],
  ])("finds it by its key and leads to linking it to the %s it came from", async (operation, label) => {
    const asked = await sendXml(operation, CAN_LINK, {
      xml: XML,
      ofTheDay: [theNote({ id: "other", number: "4820", access_key: null }), theNote()],
    });

    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent("A nota 4821 já está no sistema, sem vínculo.");
    expect(within(alert).getByRole("link", { name: label })).toHaveAttribute(
      "href",
      `/fiscal/notas/found/editar?operacao=${operation}&operacao_id=${OPERATION_ID}&retorno=%2Fcomercial%2Fcompras%2Fp1`,
    );
    expect(asked.map((query) => [query.get("document"), query.get("from"), query.get("to")])).toEqual([
      ["11222333000181", "2026-10-14", "2026-10-14"],
    ]);
  });

  it.each([
    ["to this purchase", { operation: "purchase", operation_id: OPERATION_ID }, "a esta compra"],
    ["elsewhere", { operation: "freight", operation_id: "f1" }, "a outro registro"],
  ])("opens the note, with nothing to link, when it is already linked %s", async (_, link, where) => {
    await sendXml("purchase", CAN_LINK, { xml: XML, ofTheDay: [theNote(link)] });

    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent(`A nota 4821 já está no sistema, ligada ${where}.`);
    expect(within(alert).getByRole("link", { name: "Abrir a nota 4821" })).toHaveAttribute("href", "/fiscal/notas/found");
    expect(screen.queryByRole("link", { name: /^Ligar/ })).not.toBeInTheDocument();
  });

  it("opens the note for who can't edit it, and says whom to ask", async () => {
    await sendXml("purchase", ["invoice:read"], { xml: XML, ofTheDay: [theNote()] });

    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent(
      "A nota 4821 já está no sistema. Peça a quem pode editar notas para ligar à compra.",
    );
    expect(within(alert).getByRole("link", { name: "Abrir a nota 4821" })).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: /^Ligar/ })).not.toBeInTheDocument();
  });

  it("points to the list when the notes can't be read to find it", async () => {
    await sendXml("purchase", CAN_LINK, { xml: XML, ofTheDay: null });

    expect(await screen.findByText(ALREADY_IN_SYSTEM.replace(ANY_OPERATION, "à compra"))).toBeInTheDocument();
    expect(screen.getByRole("link", LIST_LINK)).toHaveAttribute("href", "/fiscal/notas");
  });

  it("takes the notice away when something else is chosen, so its link is never of another purchase", async () => {
    await sendXml("purchase", CAN_LINK, { xml: XML, ofTheDay: [theNote()] });
    expect(await screen.findByRole("link", { name: "Ligar à compra" })).toBeInTheDocument();

    await userEvent.click(screen.getByRole("button", { name: "Trocar" }));
    await userEvent.click(screen.getByRole("combobox", { name: "A que a nota se refere (opcional)" }));
    await userEvent.click(await screen.findByRole("option", { name: "Sem vínculo" }));
    expect(screen.queryByRole("link", { name: "Ligar à compra" })).not.toBeInTheDocument();
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
  });

  it.each([
    ["purchase", "à compra"],
    ["input_purchase", "à compra"],
    ["freight", "ao frete"],
  ])("tells how to link it to the %s", async (operation, target) => {
    await sendXml(operation, ["invoice:read", "invoice:update"]);
    expect(await screen.findByText(ALREADY_IN_SYSTEM.replace(ANY_OPERATION, target))).toBeInTheDocument();
    expect(screen.getByRole("link", LIST_LINK)).toHaveAttribute("href", "/fiscal/notas");
  });

  it("asks who can't edit notes to ask who can, still leading to the list", async () => {
    await sendXml("purchase", ["invoice:read"]);
    expect(await screen.findByText(ASK_WHO_EDITS.replace(ANY_OPERATION, "à compra"))).toBeInTheDocument();
    expect(screen.getByRole("link", LIST_LINK)).toBeInTheDocument();
  });

  it("leaves the list out for who can't open it", async () => {
    await sendXml("purchase", ["invoice:update"]);
    expect(await screen.findByText(ASK_WHO_EDITS.replace(ANY_OPERATION, "à compra"))).toBeInTheDocument();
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
