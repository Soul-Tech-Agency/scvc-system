import { screen, waitFor } from "@testing-library/react";
import type { ReactElement } from "react";
import { describe, expect, it } from "vitest";

import type { ActiveCompany } from "@/lib/account/active-company-context";
import { aTicketFreight, errorBody, pageOf } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { renderInCompany, restrictedTo } from "@/test/render";

import { useInvoiceRefusalFix, type InvoiceBuyer, type RefusalLinkRenderer } from "./invoice-refusal-fix";

type Membership = ActiveCompany["membership"];

function Probe({
  code,
  message = "",
  buyer = { id: "b1", name: "Empresa B", ticketId: null },
  renderLink,
}: {
  code: string;
  message?: string;
  buyer?: InvoiceBuyer | null;
  renderLink?: RefusalLinkRenderer;
}) {
  const fix = useInvoiceRefusalFix(buyer, renderLink);
  return <div data-testid="fix">{fix(code, message)}</div>;
}

function renderFix(element: ReactElement, membership?: Membership) {
  return renderInCompany(element, membership ? { membership } : {});
}

describe("useInvoiceRefusalFix", () => {
  it.each([
    ["fiscal_profile_incomplete", "Abrir o perfil fiscal", "/fiscal/perfil"],
    ["series_exhausted", "Abrir o perfil fiscal", "/fiscal/perfil"],
    ["recipient_incomplete", "Completar o cadastro de Empresa B", "/parceiros/b1"],
    ["product_without_ncm", "Informar o NCM do produto", "/fiscal/produtos"],
    ["tax_rule_missing", "Abrir as regras fiscais", "/fiscal/regras"],
  ])("links an owner to the place that fixes %s", (code, name, href) => {
    renderFix(<Probe code={code} />);

    expect(screen.getByRole("link", { name })).toHaveAttribute("href", href);
  });

  it.each([
    ["fiscal_profile_incomplete", "Peça a um dono da companhia para completar o perfil fiscal ou enviar um novo certificado."],
    ["series_exhausted", "Peça a um dono da companhia para mudar a série no perfil fiscal."],
    ["recipient_incomplete", "Peça a quem cadastra parceiros para completar o nome, o documento e o endereço do comprador."],
    ["product_without_ncm", "Peça a quem cuida dos dados fiscais para informar o NCM do produto."],
    ["nfe_data_pending", "Enquanto os impostos não forem definidos com o contador, nenhuma nota pode ser emitida."],
  ])("tells a member without the permission whom to ask about %s", (code, text) => {
    renderFix(<Probe code={code} />, restrictedTo("invoice:create"));

    expect(screen.getByTestId("fix")).toHaveTextContent(text);
    expect(screen.queryByRole("link")).not.toBeInTheDocument();
  });

  it("offers nothing for a missing rule to a member who may not read the rules", () => {
    renderFix(<Probe code="tax_rule_missing" />, restrictedTo("invoice:create"));

    expect(screen.getByTestId("fix")).toBeEmptyDOMElement();
  });

  it("asks whom to ask when the buyer is not known", () => {
    renderFix(<Probe code="recipient_incomplete" buyer={null} />);

    expect(screen.getByTestId("fix")).toHaveTextContent(
      "Peça a quem cadastra parceiros para completar o nome, o documento e o endereço do comprador.",
    );
  });

  it.each([
    ["O emitente é MEI e não emite NF-e por este sistema.", "Fale com o seu contador.", null],
    ["O nome do cliente passa de 60 caracteres, o limite da NF-e.", null, "Completar o cadastro de Empresa B"],
    ["A natureza da operação passa de 60 caracteres.", null, "Abrir as regras fiscais"],
    ["O endereço do emitente passa de 60 caracteres.", "Peça a quem cuida desse cadastro para corrigir.", null],
  ])("reads the message of nfe_not_buildable: %s", (message, text, link) => {
    renderFix(<Probe code="nfe_not_buildable" message={message} />);

    if (text) expect(screen.getByTestId("fix")).toHaveTextContent(text);
    if (link) expect(screen.getByRole("link", { name: link })).toBeInTheDocument();
  });

  it("leaves the additional information and unknown codes to the caller", () => {
    renderFix(<Probe code="nfe_not_buildable" message="As informações adicionais passam de 5000 caracteres." />);
    expect(screen.getByTestId("fix")).toBeEmptyDOMElement();
  });

  it("draws the links the caller's way", () => {
    renderFix(
      <Probe
        code="tax_rule_missing"
        renderLink={(href, text) => (
          <a href={href} data-testid="own-link">
            {text}
          </a>
        )}
      />,
    );

    expect(screen.getByTestId("own-link")).toHaveAttribute("href", "/fiscal/regras");
    expect(screen.getByTestId("own-link")).toHaveTextContent("Abrir as regras fiscais");
  });

  describe("carrier_incomplete", () => {
    const TICKET = "01960000-0000-7000-8000-0000000000e1";
    const saleBuyer: InvoiceBuyer = { id: "b1", name: "Empresa B", ticketId: TICKET };
    const askCarrier = "Peça a quem cadastra parceiros para completar o CPF/CNPJ do transportador.";

    function serveFreights(freights: ReturnType<typeof aTicketFreight>[] | "error") {
      const seen: string[] = [];
      server.use(
        http.get("/freights", ({ request, response }) => {
          seen.push(new URL(request.url).search);
          return freights === "error"
            ? response(500).json(errorBody("internal", "Erro."))
            : response(200).json(pageOf(freights, 1));
        }),
      );
      return seen;
    }

    it("links to the carrier of the sale's ticket, from the first freight found", async () => {
      const freight = aTicketFreight();
      const seen = serveFreights([freight]);
      renderFix(<Probe code="carrier_incomplete" buyer={saleBuyer} />);

      expect(await screen.findByRole("link", { name: "Completar o cadastro de Transp. Alfa" })).toHaveAttribute(
        "href",
        `/parceiros/${freight.carrier_id}`,
      );
      expect(screen.queryByRole("link", { name: /Empresa B/ })).not.toBeInTheDocument();
      expect(seen).toEqual([`?ticket_id=${TICKET}&per_page=1`]);
    });

    it("names the carrier generically when the freight has no carrier name", async () => {
      serveFreights([aTicketFreight({ carrier_name: null })]);
      renderFix(<Probe code="carrier_incomplete" buyer={saleBuyer} />, restrictedTo("partner:update", "freight:read"));

      expect(await screen.findByRole("link", { name: "Completar o cadastro de transportador" })).toBeInTheDocument();
    });

    it.each([
      ["no ticket", { id: "b1", name: "Empresa B", ticketId: null }, restrictedTo("partner:update", "freight:read")],
      ["no freight:read", saleBuyer, restrictedTo("partner:update")],
      ["no partner:update", saleBuyer, restrictedTo("freight:read")],
    ])("asks whom to ask, without reading freights, with %s", (_case, buyer, membership) => {
      const seen = serveFreights([aTicketFreight()]);
      renderFix(<Probe code="carrier_incomplete" buyer={buyer} />, membership);

      expect(screen.getByTestId("fix")).toHaveTextContent(askCarrier);
      expect(screen.queryByRole("link")).not.toBeInTheDocument();
      expect(seen).toEqual([]);
    });

    it.each([
      ["no freight is found", []],
      ["the freights cannot be read", "error"],
    ] as const)("asks whom to ask, never the buyer's page, when %s", async (_case, answer) => {
      const seen = serveFreights(answer === "error" ? "error" : []);
      renderFix(<Probe code="carrier_incomplete" buyer={saleBuyer} />);

      await waitFor(() => expect(screen.getByTestId("fix")).toHaveTextContent(askCarrier));
      expect(screen.queryByRole("link")).not.toBeInTheDocument();
      expect(seen).toHaveLength(1);
    });
  });
});
