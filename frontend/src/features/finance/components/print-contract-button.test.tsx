import { screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { renderInCompany, restrictedTo } from "@/test/render";

import { PrintContractButton } from "./print-contract-button";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const CONTRACT = "0193a000-0000-7000-8000-000000000301";

function template(id: string, name: string, version: number) {
  return {
    id,
    name,
    kind: "document" as const,
    data_source: "purchase_contract" as const,
    status: "published" as const,
    published_version: version,
    has_draft: false,
    archived: false,
    issued_count: 0,
    required_permissions: ["contract:read"],
    uses_quantity: true,
  };
}

function serve(items: ReturnType<typeof template>[]) {
  const queries: URLSearchParams[] = [];
  server.use(
    http.get("/printable-forms/templates", ({ request, response }) => {
      queries.push(new URL(request.url).searchParams);
      return response(200).json({ data: items, meta: { page: 1, per_page: 20, total: items.length } });
    }),
  );
  return queries;
}

const PRINTER = restrictedTo("contract:read", "printable_form:issue");

describe("PrintContractButton", () => {
  it("is not drawn without a usable template", async () => {
    const queries = serve([]);
    renderInCompany(<PrintContractButton contractId={CONTRACT} contractKind="purchase" contractName="004/2026" />, { membership: PRINTER });
    await vi.waitFor(() => expect(queries).toHaveLength(1));
    expect(queries[0].get("kind")).toBe("document");
    expect(queries[0].get("data_source")).toBe("purchase_contract");
    expect(queries[0].get("usable")).toBe("true");
    expect(screen.queryByRole("button", { name: "Imprimir contrato" })).not.toBeInTheDocument();
  });

  it("goes straight to the issue with one template", async () => {
    resetNavigation();
    const user = userEvent.setup();
    serve([template("t1", "Contrato de compra", 2)]);
    renderInCompany(<PrintContractButton contractId={CONTRACT} contractKind="purchase" contractName="004/2026" />, { membership: PRINTER });
    await user.click(await screen.findByRole("button", { name: "Imprimir contrato" }));
    expect(router.push).toHaveBeenCalledWith(`/formularios/modelos/t1/emitir?contrato=${CONTRACT}`);
  });

  it("asks Qual modelo? with several templates, as links named with their version", async () => {
    const user = userEvent.setup();
    serve([template("t1", "Contrato de compra", 2), template("t2", "Contrato com corretor", 1)]);
    renderInCompany(<PrintContractButton contractId={CONTRACT} contractKind="sale" contractName="004/2026 · João da Silva" />, { membership: PRINTER });
    await user.click(await screen.findByRole("button", { name: "Imprimir contrato" }));
    const dialog = await screen.findByRole("dialog", { name: "Qual modelo?" });
    expect(within(dialog).getByText("Escolha o documento para o contrato 004/2026 · João da Silva.")).toBeInTheDocument();
    expect(within(dialog).getByRole("link", { name: "Contrato com corretor, versão 1" })).toHaveAttribute(
      "href",
      `/formularios/modelos/t2/emitir?contrato=${CONTRACT}`,
    );
    expect(within(dialog).getByRole("link", { name: "Contrato de compra, versão 2" })).toBeInTheDocument();
  });

  it("needs both contract:read and printable_form:issue", () => {
    const queries = serve([template("t1", "Contrato de compra", 2)]);
    renderInCompany(<PrintContractButton contractId={CONTRACT} contractKind="purchase" contractName="004/2026" />, {
      membership: restrictedTo("contract:read"),
    });
    expect(screen.queryByRole("button", { name: "Imprimir contrato" })).not.toBeInTheDocument();
    expect(queries).toHaveLength(0);
  });
});
