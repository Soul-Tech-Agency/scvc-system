import { configure, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { aCompany, aHarvest, aPartner, aProduct, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import { serveHarvests, servePartners, serveProducts, renderPage } from "../../test/helpers";
import {
  BUYER_ID,
  HARVEST_ID,
  PARTNER_CONTRACT_ID,
  PRODUCT_ID,
  SACK,
  SELLER_ID,
  aPartnerContract,
} from "../test/factories";
import { partnerHttp, serveEligibleSellers, serveNextNumber, servePartnerContract, serveSellerBalance } from "../test/serve";
import { PartnerContractEditPage, PartnerContractNewPage } from "./partner-contract-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);
vi.setConfig({ testTimeout: 180_000 });
configure({ asyncUtilTimeout: 8_000 });

const MARCO = { partner_id: SELLER_ID, partner_name: "Marco" };
const CREATE = restrictedTo("partner_contract:create", "partner:read", "product:read", "harvest:read");

function serveSettings(shareholders: { partner_id: string; partner_name: string | null }[] = [MARCO]) {
  serveEligibleSellers(shareholders.map((s) => ({ partner_id: s.partner_id, name: s.partner_name ?? "" })));
}

function serveLookups() {
  servePartners([aPartner({ id: BUYER_ID, name: "Trading Y" }), aPartner({ id: SELLER_ID, name: "Marco" })]);
  serveProducts([aProduct({ id: PRODUCT_ID, name: "Soja" })]);
  serveHarvests([aHarvest({ id: HARVEST_ID, name: "Soja 2025/26", ends_on: "2026-12-31" })]);
  serveSellerBalance(null);
  serveNextNumber("004/2026");
}

function capturePost(status = 201, body?: unknown) {
  const bodies: Record<string, unknown>[] = [];
  server.use(
    partnerHttp.post("/partner-contracts", async ({ request, response }) => {
      bodies.push((await request.json()) as Record<string, unknown>);
      return status === 201
        ? response(201).json({ data: aPartnerContract() })
        : response(status as 422).json(body as never);
    }),
  );
  return bodies;
}

async function pick(name: string | RegExp, option: string | RegExp) {
  await userEvent.click(screen.getByRole("combobox", { name }));
  await userEvent.click(await screen.findByRole("option", { name: option }));
}

async function fillAll() {
  await pick("Vendedor (sócio)", "Marco");
  await pick("Comprador", /Trading Y/);
  await pick("Produto", /Soja/);
  await waitFor(() => expect(screen.getByRole("combobox", { name: "Safra" })).toBeEnabled());
  await pick("Safra", /Soja 2025\/26/);
  await userEvent.type(screen.getByRole("textbox", { name: "Quantidade" }), "5000");
  await userEvent.type(screen.getByRole("textbox", { name: "Preço por saca" }), "12100");
}

beforeEach(() => resetNavigation());

describe("QA ADR 0019 S2: new partner contract (AC-1, AC-2, AC-3, AC-30, AC-36)", () => {
  it("is forbidden without partner_contract:create and unavailable for a farm", async () => {
    serveSettings();
    renderPage(<PartnerContractNewPage />, { membership: restrictedTo("partner_contract:read") });
    expect(await screen.findByText(/não tem permissão|sem permissão|Sem permissão/i)).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Cadastrar contrato de sócio" })).not.toBeInTheDocument();
  });

  it("unavailable for a farm company", async () => {
    serveSettings();
    renderPage(<PartnerContractNewPage />, { membership: CREATE, company: aCompany({ kind: "farm" }) });
    await waitFor(() => expect(screen.queryByRole("button", { name: "Cadastrar contrato de sócio" })).not.toBeInTheDocument());
    expect(screen.queryByRole("combobox", { name: "Vendedor (sócio)" })).not.toBeInTheDocument();
  });

  it("with no sócio informed says so and sends a non-owner to the owner", async () => {
    serveSettings([]);
    serveLookups();
    renderPage(<PartnerContractNewPage />, { membership: CREATE });
    expect(await screen.findByText("Nenhum sócio informado")).toBeInTheDocument();
    expect(screen.getByText(/Peça a um dono da empresa/)).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Informar os sócios" })).not.toBeInTheDocument();
  });

  it("registers with the suggested number left to the server, quantity in grams and no sale money fields", async () => {
    serveSettings();
    serveLookups();
    const bodies = capturePost();
    renderPage(<PartnerContractNewPage />, { membership: restrictedTo("partner_contract:create", "partner:read", "product:read", "harvest:read", "partner_contract:read") });
    await screen.findByRole("heading", { level: 1, name: "Novo contrato de sócio" });
    const suggested = await screen.findByRole("textbox", { name: /Número do contrato/ });
    await waitFor(() => expect(suggested).toHaveValue("004/2026"));
    await fillAll();
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar contrato de sócio" }));

    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).toMatchObject({
      seller_id: SELLER_ID,
      buyer_id: BUYER_ID,
      product_id: PRODUCT_ID,
      harvest_id: HARVEST_ID,
      quantity: 5000 * SACK,
      price_per_sack: 12_100,
    });
    expect(bodies[0]).not.toHaveProperty("notes");
    expect(Object.keys(bodies[0]).sort()).not.toContain("version");
    await waitFor(() => expect(router.push).toHaveBeenCalledWith(`/comercial/contratos-de-socios/${PARTNER_CONTRACT_ID}`));
  });

  it("leaves the number to the server when the one typed is the suggested one", async () => {
    serveSettings();
    serveLookups();
    const bodies = capturePost();
    renderPage(<PartnerContractNewPage />, { membership: CREATE });
    const number = await screen.findByRole("textbox", { name: /Número do contrato/ });
    await waitFor(() => expect(number).toHaveValue("004/2026"));
    await userEvent.clear(number);
    await userEvent.type(number, "004/2026");
    await fillAll();
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar contrato de sócio" }));
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).not.toHaveProperty("number");
  });

  it("sends a hand-typed number", async () => {
    serveSettings();
    serveLookups();
    const bodies = capturePost();
    renderPage(<PartnerContractNewPage />, { membership: CREATE });
    const number = await screen.findByRole("textbox", { name: /Número do contrato/ });
    await waitFor(() => expect(number).toHaveValue("004/2026"));
    await userEvent.clear(number);
    await userEvent.type(number, "SOC-9");
    await fillAll();
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar contrato de sócio" }));
    await waitFor(() => expect(bodies[0]?.number).toBe("SOC-9"));
  });

  it("names each missing required field on an empty submit and sends nothing", async () => {
    serveSettings();
    serveLookups();
    const bodies = capturePost();
    renderPage(<PartnerContractNewPage />, { membership: CREATE });
    await screen.findByRole("combobox", { name: "Vendedor (sócio)" });
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar contrato de sócio" }));
    for (const text of [
      "Escolha o sócio que vende.",
      "Escolha o comprador.",
      "Escolha o produto.",
      "Escolha a safra do contrato.",
      "Informe o preço por saca. Use R$ 0,00 se não houver.",
    ]) {
      expect(await screen.findByText(text)).toBeInTheDocument();
    }
    expect(bodies).toEqual([]);
  });

  it("clears the buyer, with an announcement, when the seller is changed to the buyer (AC-2)", async () => {
    serveSettings([MARCO]);
    serveLookups();
    renderPage(<PartnerContractNewPage />, { membership: CREATE });
    await screen.findByRole("combobox", { name: "Vendedor (sócio)" });
    await pick("Vendedor (sócio)", "Marco");
    await pick("Comprador", /Marco/);
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Comprador" })).not.toHaveTextContent("Marco"));
    expect(screen.getByText("O comprador não pode ser o próprio vendedor. Escolha outro.")).toBeInTheDocument();
  });

  it("puts the API refusal 'seller not sócio' under the seller field (AC-2)", async () => {
    serveSettings();
    serveLookups();
    capturePost(422, errorBody("partner_contract_seller_not_shareholder", "Só um sócio cadastrado nas configurações pode ser o vendedor.", "seller_id"));
    renderPage(<PartnerContractNewPage />, { membership: CREATE });
    await screen.findByRole("combobox", { name: "Vendedor (sócio)" });
    await fillAll();
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar contrato de sócio" }));
    expect(await screen.findByText("Só um sócio cadastrado nas configurações pode ser o vendedor.")).toBeInTheDocument();
    expect(screen.getByRole("combobox", { name: "Vendedor (sócio)" })).toHaveAttribute("aria-invalid", "true");
    expect(router.push).not.toHaveBeenCalled();
  });

  it("puts 'number in use' under the number field", async () => {
    serveSettings();
    serveLookups();
    capturePost(409, errorBody("partner_contract_number_in_use", "Já existe um contrato de sócio com este número.", "number"));
    renderPage(<PartnerContractNewPage />, { membership: CREATE });
    await screen.findByRole("combobox", { name: "Vendedor (sócio)" });
    await fillAll();
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar contrato de sócio" }));
    expect(await screen.findByText("Já existe um contrato de sócio com este número.")).toBeInTheDocument();
  });

  it("AC-36: when the settings are not readable, takes the sócios from eligible-sellers", async () => {
    server.use(
      http.get("/finance/settings", ({ response }) =>
        response(403).json({ error: { code: "forbidden", message: "Sem permissão.", field: null } }),
      ),
    );
    serveEligibleSellers([{ partner_id: SELLER_ID, name: "Marco" }]);
    serveLookups();
    renderPage(<PartnerContractNewPage />, { membership: CREATE });
    await userEvent.click(await screen.findByRole("combobox", { name: "Vendedor (sócio)" }));
    expect(await screen.findByRole("option", { name: "Marco" })).toBeInTheDocument();
  });
});

describe("QA ADR 0019 S2: edit partner contract (AC-4)", () => {
  const EDIT = restrictedTo("partner_contract:read", "partner_contract:update", "partner:read");

  beforeEach(() => {
    serveLookups();
  });

  it("shows the seller, product and harvest as fixed, and sends only what changed with the version", async () => {
    servePartnerContract(aPartnerContract({ version: 7 }));
    const patches: Record<string, unknown>[] = [];
    server.use(
      partnerHttp.patch("/partner-contracts/{id}", async ({ request, response }) => {
        patches.push((await request.json()) as Record<string, unknown>);
        return response(200).json({ data: aPartnerContract() });
      }),
    );
    renderPage(<PartnerContractEditPage id={PARTNER_CONTRACT_ID} />, { membership: EDIT });
    expect(await screen.findByText("O vendedor não muda depois de cadastrado.")).toBeInTheDocument();
    expect(screen.queryByRole("combobox", { name: "Vendedor (sócio)" })).not.toBeInTheDocument();
    expect(screen.queryByRole("combobox", { name: "Produto" })).not.toBeInTheDocument();

    await userEvent.click(screen.getByRole("button", { name: "Salvar alterações" }));
    await waitFor(() => expect(router.push).toHaveBeenCalled());
    expect(patches).toEqual([]);

    resetNavigation();
    const price = screen.getByRole("textbox", { name: "Preço por saca" });
    await userEvent.clear(price);
    await userEvent.type(price, "13000");
    await userEvent.click(screen.getByRole("button", { name: "Salvar alterações" }));
    await waitFor(() => expect(patches).toEqual([{ version: 7, price_per_sack: 13_000 }]));
  });

  it("shows the conflict alert with Atualizar on a 409", async () => {
    servePartnerContract(aPartnerContract());
    server.use(
      partnerHttp.patch("/partner-contracts/{id}", ({ response }) =>
        response(409).json(errorBody("conflict", "Registro alterado.") as never),
      ),
    );
    renderPage(<PartnerContractEditPage id={PARTNER_CONTRACT_ID} />, { membership: EDIT });
    const price = await screen.findByRole("textbox", { name: "Preço por saca" });
    await userEvent.clear(price);
    await userEvent.type(price, "1");
    await userEvent.click(screen.getByRole("button", { name: "Salvar alterações" }));
    expect(await screen.findByText("Este contrato foi alterado por outra pessoa.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Atualizar" })).toBeInTheDocument();
  });

  it("a closed contract is read-only, with no form and no save button", async () => {
    servePartnerContract(aPartnerContract({ status: "closed", closed_at: "2026-11-20T10:00:00-03:00" }));
    renderPage(<PartnerContractEditPage id={PARTNER_CONTRACT_ID} />, { membership: EDIT });
    expect(await screen.findByText("Este contrato está encerrado. Reabra-o para mudar.")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Salvar alterações" })).not.toBeInTheDocument();
  });

  it("without partner_contract:update shows the data read-only", async () => {
    servePartnerContract(aPartnerContract());
    renderPage(<PartnerContractEditPage id={PARTNER_CONTRACT_ID} />, { membership: restrictedTo("partner_contract:read") });
    expect(await screen.findByText("Você pode ver estes dados, mas não pode alterá-los.")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Salvar alterações" })).not.toBeInTheDocument();
  });
});
