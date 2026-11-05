import { screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { renderPage } from "@/features/finance/test/helpers";
import { restrictedTo } from "@/test/render";

import { aDocument, aProof, aSettlementBlock, documentsOf, serveDocuments, TITLE } from "../test/factories";
import { DocumentsSection } from "./documents-section";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const title = {
  id: TITLE,
  description: "Energia de setembro",
  kind: "payable",
  settlements: [{ id: "s1", settled_on: "2026-11-13", receipt_missing: false }],
  indicators: { missing_receipt: false, missing_invoice: false, receipt_mismatch: false },
};

describe("DocumentsSection", () => {
  it("groups by type, shows the original and the standardized name, and the estornada label", async () => {
    serveDocuments(() =>
      documentsOf({
        settlements: [aSettlementBlock({ reversed: true, documents: [aProof({ warnings: { divergence: { amount: 1_098_000, linked_net_total: 1_120_000, settlements: [{ id: "s", net: 1_120_000 }] }, duplicates: [] } })] })],
      }),
    );
    renderPage(<DocumentsSection title={title} />);
    expect(await screen.findByRole("heading", { level: 2, name: "Documentos (2)" })).toBeInTheDocument();
    expect(screen.getByRole("heading", { level: 3, name: "Nota fiscal" })).toBeInTheDocument();
    expect(screen.getByRole("heading", { level: 3, name: "Comprovante de pagamento" })).toBeInTheDocument();
    expect(screen.getByText("NFe_35261012.xml")).toBeInTheDocument();
    expect(screen.getByText("Nome ao baixar: nota-fiscal-4821-1.xml")).toBeInTheDocument();
    expect(screen.getByText("Baixa estornada")).toBeInTheDocument();
    expect(screen.getByText("A baixa foi estornada. O comprovante continua guardado.")).toBeInTheDocument();
    expect(screen.queryByText("Divergência de valor")).not.toBeInTheDocument();
  });

  it("shows the divergence of an active baixa in words", async () => {
    serveDocuments(() =>
      documentsOf({ settlements: [aSettlementBlock({ documents: [aProof({ warnings: { divergence: { amount: 1_098_000, linked_net_total: 1_120_000, settlements: [{ id: "s", net: 1_120_000 }] }, duplicates: [] } })] })] }),
    );
    renderPage(<DocumentsSection title={title} />);
    expect(await screen.findByText("Divergência de valor")).toBeInTheDocument();
    expect(screen.getByText(/O comprovante diz R\$\s10\.980,00; a baixa pagou R\$\s11\.200,00/)).toBeInTheDocument();
  });

  it("marks an XML kept without a verified signature", async () => {
    serveDocuments(() => documentsOf({ own: [aDocument({ signature: "absent" })], settlements: [] }));
    renderPage(<DocumentsSection title={title} />);
    expect(await screen.findByText("Assinatura não verificada")).toBeInTheDocument();
  });

  it("links a compensated baixa to the contract", async () => {
    serveDocuments(() =>
      documentsOf({
        own: [],
        settlements: [aSettlementBlock({ kind: "offset", documents: [], offset: { id: "o1", contract_id: "c1", contract_number: "012/2026", sale_id: "sale1", fiscal_notes: [{ invoice_id: "inv1", access_key: null }] } })],
      }),
    );
    renderPage(<DocumentsSection title={title} />);
    expect(await screen.findByText("Compensado na troca")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Contrato 012/2026" })).toHaveAttribute("href", "/comercial/contratos/c1");
    expect(screen.getByRole("link", { name: "Ver nota fiscal" })).toHaveAttribute("href", "/fiscal/notas/inv1");
  });

  it("offers no attach or change controls to a member who cannot attach", async () => {
    serveDocuments(() => documentsOf());
    renderPage(<DocumentsSection title={title} />, { membership: restrictedTo("title:read", "settlement:read") });
    expect(await screen.findByRole("heading", { level: 2, name: "Documentos (2)" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Anexar documento" })).not.toBeInTheDocument();
    await userEvent.click(screen.getAllByRole("button", { name: /^Ações do documento/ })[0]);
    expect(screen.queryByRole("menuitem", { name: "Editar campos" })).not.toBeInTheDocument();
    expect(screen.queryByRole("menuitem", { name: /Desvincular/ })).not.toBeInTheDocument();
  });

  it("is silent for a payroll account without Folha but keeps the indicators", () => {
    renderPage(
      <DocumentsSection
        title={{ ...title, documents_restricted: true, payroll: true, indicators: { missing_receipt: true, missing_invoice: true, receipt_mismatch: false } }}
      />,
      { membership: restrictedTo("title:read", "settlement:read") },
    );
    expect(screen.queryByRole("heading", { name: /Documentos/ })).not.toBeInTheDocument();
    expect(screen.queryByText(/Os documentos desta conta/)).not.toBeInTheDocument();
    const list = screen.getByRole("list", { name: "Pendências de documentos" });
    expect(within(list).getByText("Sem nota fiscal")).toBeInTheDocument();
    expect(within(list).getByText("Sem comprovante em alguma baixa")).toBeInTheDocument();
  });

  it("disables attaching at 10 documents with its reason", async () => {
    const many = Array.from({ length: 10 }, (_, index) => aDocument({ id: `d${index}`, original_name: `n${index}.pdf` }));
    serveDocuments(() => documentsOf({ own: many, settlements: [] }));
    renderPage(<DocumentsSection title={title} />);
    expect(await screen.findByText("Esta conta já tem 10 documentos.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Anexar documento" })).toBeDisabled();
  });

  it("searches by the original name", async () => {
    const docs = ["recibo_joao.pdf", "boleto.pdf", "nota.xml", "foto.jpg"].map((name, index) => aDocument({ id: `d${index}`, original_name: name }));
    serveDocuments(() => documentsOf({ own: docs, settlements: [] }));
    renderPage(<DocumentsSection title={title} />);
    await userEvent.type(await screen.findByRole("searchbox", { name: "Buscar documento pelo nome do arquivo" }), "João");
    expect(screen.getByText("recibo_joao.pdf")).toBeInTheDocument();
    expect(screen.queryByText("boleto.pdf")).not.toBeInTheDocument();
  });
});
