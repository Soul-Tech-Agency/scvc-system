import { act, configure, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { NuqsTestingAdapter } from "nuqs/adapters/testing";
import { useState } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { setActiveCompanyId } from "@/lib/active-company";
import { notify } from "@/lib/notify";
import { addDays, todayInBrasilia } from "@/lib/period";
import { aHarvest, aPartner, aProduct } from "@/test/factories";
import { server } from "@/test/msw/server";
import { resetNavigation, router, setLocation } from "@/test/navigation";
import {
  ALREADY_SAVED,
  REUSED,
  describeRegisterRetries,
  finished,
  formAlert,
  lose,
  open,
  press,
  serveRegister,
  type,
  type RegisterCase,
} from "@/test/register-retries";
import { restrictedTo } from "@/test/render";

import { contractKeys, contractsTotalsKeys, titleKeys } from "../api/keys";
import { shareholderKeys } from "../api/shareholder-positions";
import { partnerContractKeys } from "../partner-contracts/api/keys";
import { PartnerContractNewPage } from "../partner-contracts/components/partner-contract-form";
import * as partnerContracts from "../partner-contracts/test/factories";
import * as partnerServe from "../partner-contracts/test/serve";
import { serviceContractKeys } from "../service-contracts/api/keys";
import { ServiceContractNewPage } from "../service-contracts/components/service-contract-form";
import * as services from "../service-contracts/test/factories";
import * as serviceServe from "../service-contracts/test/serve";
import { choose, fillAbout, reachExtras, setupContractForm, STEP_NAMES } from "../test/contract-form";
import { CONTRACT_ID, aContract } from "../test/factories";
import { serveHarvests, servePartners, serveProducts } from "../test/helpers";
import { MILHO_ID, PARTNER_ID, aGrainLine, aPosition, shareholderHttp } from "../test/shareholder";
import { ContractCreatePage } from "./contract-form";
import { ReferencePriceDialog } from "./shareholder-dialogs";
import { ShareholderPositionPage } from "./shareholder-position-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 90_000 });
configure({ asyncUtilTimeout: 8_000 });

const TODAY = todayInBrasilia();
const PICKERS = ["product:read", "harvest:read", "partner:read"];

async function rewriteNotes(steps: number) {
  for (let step = 0; step < steps; step += 1) await press("Voltar");
  await type("Observações (opcional)", "Outra observação");
  for (let step = 0; step < steps; step += 1) await press("Continuar");
}

const contract: RegisterCase = {
  path: "/contracts",
  data: { data: aContract({ id: CONTRACT_ID, number: "005/2026" }) },
  page: <ContractCreatePage />,
  submit: "Cadastrar contrato",
  done: "Contrato 005/2026 cadastrado.",
  link: { name: "Ver contratos (abre em outra aba)", href: "/comercial/contratos" },
  trail: "Contratos",
  withoutList: ["contract:create", ...PICKERS],
  detail: `/comercial/contratos/${CONTRACT_ID}`,
  cached: contractKeys.detail(CONTRACT_ID),
  list: "/comercial/contratos",
  another: null,
  steps: true,
  refreshed: [contractKeys.lists(), contractsTotalsKeys.all, titleKeys.all],
  serve: () => void setupContractForm(),
  fill: async () => {
    await screen.findByRole("heading", { level: 2 });
    if (!screen.queryByRole("heading", { level: 2, name: STEP_NAMES.saleExtras })) await reachExtras("Venda");
  },
  edit: () => rewriteNotes(1),
};

const partnerContract: RegisterCase = {
  path: "/partner-contracts",
  data: { data: partnerContracts.aPartnerContract({ number: "004/2026" }) },
  page: <PartnerContractNewPage />,
  submit: "Cadastrar contrato de sócio",
  done: "Contrato de sócio 004/2026 cadastrado.",
  link: { name: "Ver contratos de sócios (abre em outra aba)", href: "/comercial/contratos-de-socios" },
  trail: "Contratos de sócios",
  withoutList: ["partner_contract:create", ...PICKERS],
  detail: `/comercial/contratos-de-socios/${partnerContracts.PARTNER_CONTRACT_ID}`,
  cached: partnerContractKeys.detail(partnerContracts.PARTNER_CONTRACT_ID),
  list: "/comercial/contratos-de-socios",
  another: null,
  refreshed: [partnerContractKeys.lists(), partnerContractKeys.nextNumber(), partnerContractKeys.sellers()],
  serve: () => {
    const { SELLER_ID, BUYER_ID, PRODUCT_ID, HARVEST_ID } = partnerContracts;
    partnerServe.serveEligibleSellers([{ partner_id: SELLER_ID, name: "Marco" }]);
    partnerServe.serveNextNumber("004/2026");
    partnerServe.serveSellerBalance(null);
    servePartners([aPartner({ id: BUYER_ID, name: "Empresa B", types: ["customer"] })]);
    serveProducts([aProduct({ id: PRODUCT_ID, name: "Soja" })]);
    serveHarvests([aHarvest({ id: HARVEST_ID, name: "Soja 2025/26", starts_on: "2000-01-01", ends_on: "2999-12-31" })]);
    setLocation(
      "/comercial/contratos-de-socios/novo",
      `socio=${SELLER_ID}&produto=${PRODUCT_ID}&safra=${HARVEST_ID}`,
    );
  },
  fill: async () => {
    await screen.findByRole("combobox", { name: "Comprador" });
    await choose("Comprador", "Empresa B");
    await type("Quantidade", "500");
    await type("Preço por saca", "6000");
    await type("De", "01/02/2026");
    await type("Até", "30/06/2026");
  },
  edit: () => type("Preço por saca", "6100"),
};

const servicePage = (
  <NuqsTestingAdapter
    hasMemory
    searchParams={`cliente=${services.PARTNER_ID}&produto=${services.PRODUCT_ID}&safra=${services.HARVEST_ID}`}
  >
    <ServiceContractNewPage />
  </NuqsTestingAdapter>
);

const serviceContract: RegisterCase = {
  path: "/service-contracts",
  data: { data: services.aServiceContract({ number: "005/2026" }) },
  page: servicePage,
  submit: "Cadastrar contrato de serviço",
  done: "Contrato de serviço 005/2026 cadastrado.",
  link: { name: "Ver contratos de serviço (abre em outra aba)", href: "/comercial/contratos/servico" },
  trail: "Contratos de serviço",
  withoutList: ["service_contract:create", ...PICKERS],
  detail: `/comercial/contratos/servico/${services.CONTRACT_ID}`,
  cached: serviceContractKeys.detail(services.CONTRACT_ID),
  list: "/comercial/contratos/servico",
  another: null,
  steps: true,
  refreshed: [serviceContractKeys.lists(), serviceContractKeys.nextNumber()],
  serve: () => {
    servePartners([aPartner({ id: services.PARTNER_ID, name: "Porto Cereais" })]);
    serveProducts([aProduct({ id: services.PRODUCT_ID, name: "Soja" })]);
    serveHarvests([
      aHarvest({
        id: services.HARVEST_ID,
        name: "Soja 2026/27",
        starts_on: addDays(TODAY, -10),
        ends_on: addDays(TODAY, 100),
      }),
    ]);
    serviceServe.serveNextNumber("005/2026");
  },
  fill: async () => {
    await screen.findByRole("heading", { level: 2, name: "Serviços e preços" });
    await userEvent.click(screen.getByRole("checkbox", { name: "Limpeza" }));
    await userEvent.click(screen.getByRole("radio", { name: "Por saca" }));
    await userEvent.type(screen.getByRole("textbox", { name: /Preço da limpeza/ }), "150");
    await press("Continuar");
    await screen.findByRole("heading", { level: 2, name: "Período e pagamento" });
    await userEvent.click(screen.getByRole("radio", { name: /No dia da medição/ }));
    await press("Continuar");
    await screen.findByRole("heading", { level: 2, name: /Estimativa e observações/ });
    await press("Continuar");
    await screen.findByRole("heading", { level: 2, name: "Conferir" });
  },
  edit: () => rewriteNotes(1),
};

function PriceDialog({ product = MILHO_ID }: { product?: string }) {
  const [shown, setShown] = useState(true);
  const line = aGrainLine({ product_id: product, reference_price: null, reference_value: null });
  return (
    <ReferencePriceDialog
      open={shown}
      onOpenChange={setShown}
      partnerId={PARTNER_ID}
      partnerName="Marco"
      line={line}
      lines={[line]}
    />
  );
}

const savedPrice = {
  id: "r1",
  partner_id: PARTNER_ID,
  product_id: MILHO_ID,
  price_per_sack: 6000,
  set_by_name: "Lauro",
  set_at: "2026-12-11T15:00:00Z",
};

const referencePrice: RegisterCase = {
  path: "/shareholder-reference-prices",
  data: { data: savedPrice },
  page: <PriceDialog />,
  submit: "Salvar preço",
  done: "Preço de referência salvo.",
  link: null,
  detail: null,
  list: null,
  another: null,
  refreshed: [shareholderKeys.all],
  serve: () => undefined,
  fill: () => type("Preço de referência", "6000"),
  edit: () => type("Preço de referência", "6100"),
};

beforeEach(() => {
  resetNavigation();
  window.sessionStorage.clear();
  setActiveCompanyId("c1");
});

afterEach(() => vi.restoreAllMocks());

describeRegisterRetries([contract, partnerContract, serviceContract, referencePrice]);

describe.each([
  ["contract", contract],
  ["partner contract", partnerContract],
  ["service contract", serviceContract],
] as const)("a %s of who can't read the list", (_name, form) => {
  it("goes home when it is saved", async () => {
    form.serve();
    serveRegister(form.path, form.data);
    const success = vi.spyOn(notify, "success");
    open(form.page, restrictedTo(...(form.withoutList ?? [])));
    await form.fill();
    await press(form.submit);
    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/"));
    expect(router.push).toHaveBeenCalledTimes(1);
    expect(success).toHaveBeenCalledWith(form.done);
  });

  it("never gets a new key by itself when the saved one can't be shown", async () => {
    form.serve();
    const world = serveRegister(form.path, form.data);
    open(form.page, restrictedTo(...(form.withoutList ?? [])));
    await form.fill();
    await lose(world, form.submit);
    for (const key of world.saved.keys()) world.saved.set(key, "corrected since");
    for (const sent of [2, 3]) {
      await press(form.submit);
      await waitFor(() => expect(world.sent).toHaveLength(sent));
      await waitFor(() => expect(formAlert()).toHaveTextContent(REUSED));
    }
    expect(new Set(world.sent.map(({ key }) => key)).size).toBe(1);
    expect(world.saved.size).toBe(1);
  });
});

it("sends the same contract again when the next number changed after a lost answer", async () => {
  contract.serve();
  const world = serveRegister(contract.path, contract.data);
  open(contract.page);
  await fillAbout("Venda");
  await screen.findByDisplayValue("004/2026");
  setupContractForm({ numbers: { sale: "005/2026" } });
  const again = serveRegister(contract.path, contract.data);
  again.saved = world.saved;
  await press("Continuar");
  await type("Quantidade", "500");
  await type("Preço por saca", "6000");
  await press("Continuar");
  await userEvent.click(await screen.findByRole("radio", { name: "Sobre rodas" }));
  await press("Continuar");
  await screen.findByRole("heading", { level: 2, name: STEP_NAMES.barter });
  await press("Continuar");
  await screen.findByRole("heading", { level: 2, name: STEP_NAMES.delivery });
  await press("Continuar");
  await screen.findByRole("heading", { level: 2, name: STEP_NAMES.saleExtras });
  await lose(again, contract.submit);
  await press(contract.submit);
  await finished(contract);
  expect(again.sent[1]).toEqual(again.sent[0]);
  expect(again.sent[0].body).not.toHaveProperty("number");
});

describe("a reference price sent again", () => {
  it("shows the price of now, not the one of the answer", async () => {
    let price = 5000;
    server.use(
      shareholderHttp.get("/shareholder-positions/{partner_id}", ({ response }) => {
        const base = aPosition();
        const line = aGrainLine({
          reference_price: { price_per_sack: price, set_at: "2026-12-11T15:00:00Z", set_by_name: "Marco" },
        });
        return response(200).json({
          data: {
            ...base,
            shareholder_owes: {
              ...base.shareholder_owes,
              grain_debts: { ...base.shareholder_owes.grain_debts, items: [line] },
            },
          },
        });
      }),
    );
    const world = serveRegister(referencePrice.path, referencePrice.data);
    const info = vi.spyOn(notify, "info");
    const success = vi.spyOn(notify, "success");
    open(<ShareholderPositionPage partnerId={PARTNER_ID} />);
    await press("Alterar preço de referência do Milho");
    await referencePrice.fill();
    price = 7000;
    await lose(world, referencePrice.submit);
    expect(await screen.findByText(/^Preço atual: R\$\s70,00\/sc/)).toBeInTheDocument();
    expect(screen.getByRole("textbox", { name: "Preço de referência" })).toHaveValue("60,00");

    await press(referencePrice.submit);
    await finished(referencePrice);
    expect(info).toHaveBeenCalledWith(ALREADY_SAVED);
    expect(success).not.toHaveBeenCalled();
    expect(await screen.findByText(/\(R\$\s70,00\/sc\)/)).toBeInTheDocument();
    expect(screen.queryByText(/60,00\/sc/)).not.toBeInTheDocument();
  });

  it("goes to the company of the page when another tab changed it", async () => {
    const world = serveRegister(referencePrice.path, referencePrice.data);
    open(<PriceDialog />);
    await referencePrice.fill();
    act(() => setActiveCompanyId("c2"));
    await press(referencePrice.submit);
    await finished(referencePrice);
    expect(world.sent[0].company).toBe("c1");
  });

  it("keeps a key for each product", async () => {
    const world = serveRegister(referencePrice.path, referencePrice.data);
    const first = open(<PriceDialog />);
    await referencePrice.fill();
    await lose(world, referencePrice.submit);
    first.unmount();
    open(<PriceDialog product="01960000-0000-7000-8000-0000000000ff" />);
    await referencePrice.fill();
    await press(referencePrice.submit);
    await finished(referencePrice);
    expect(world.sent[1].key).not.toBe(world.sent[0].key);
    expect(world.saved.size).toBe(2);
  });
});
