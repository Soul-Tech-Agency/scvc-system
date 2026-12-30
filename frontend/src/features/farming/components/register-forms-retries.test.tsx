import { configure, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, vi } from "vitest";

import { setActiveCompanyId } from "@/lib/active-company";
import { resetNavigation } from "@/test/navigation";
import { choose, describeRegisterRetries, press, type, type RegisterCase } from "@/test/register-retries";

import { applicationKeys, harvestComparisonKeys, harvestRecordKeys, plantingCostKeys } from "../api/keys";
import {
  APPLICATION_ID,
  HARVEST_RECORD_ID,
  aHarvestRecord,
  anApplication,
  disperseBalance,
  serveBalances,
  serveFarmFilters,
  serveHarvests,
  serveMachines,
  servePartners,
  servePlantings,
  serveProducts,
  withStatus,
} from "../test/helpers";
import { ApplicationFormPage } from "./application-form";
import { HarvestRecordCreatePage } from "./harvest-record-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 60_000 });
configure({ asyncUtilTimeout: 8_000 });

const application: RegisterCase = {
  path: "/field-applications",
  data: { data: withStatus(anApplication(), "requested") },
  page: <ApplicationFormPage />,
  submit: "Registrar aplicação",
  done: "Aplicação registrada.",
  link: { name: "Ver aplicações (abre em outra aba)", href: "/lavoura/aplicacoes" },
  withoutList: ["field_application:create", "stock_balance:read", "product:read", "harvest:read", "field:read"],
  trail: "Aplicações",
  detail: `/lavoura/aplicacoes/${APPLICATION_ID}`,
  cached: applicationKeys.detail(APPLICATION_ID),
  list: "/lavoura/aplicacoes",
  another: "Registrar e repetir em outro talhão",
  steps: true,
  cleared: "Escolha o próximo talhão.",
  refreshed: [applicationKeys.lists()],
  serve: () => {
    serveHarvests();
    serveMachines([]);
    servePlantings();
    serveProducts();
    serveBalances([disperseBalance]);
  },
  fill: async () => {
    await screen.findByRole("heading", { level: 2, name: "O talhão e a data" });
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Talhão" })).toBeEnabled());
    await choose("Talhão", "Talhão A");
    await press("Continuar");
    await screen.findByRole("heading", { level: 2, name: "Produtos" });
    await choose("Produto do item 1", "Disperse");
    await type("Dose do item 1", "100");
    await waitFor(() => expect(screen.getByRole("textbox", { name: "Quantidade usada do item 1" })).toHaveValue("10"));
  },
  edit: () => type("Quantidade usada do item 1", "11"),
};

const harvestRecord: RegisterCase = {
  path: "/harvest-records",
  data: { data: aHarvestRecord() },
  page: <HarvestRecordCreatePage />,
  submit: "Registrar colheita",
  done: "Colheita registrada.",
  link: { name: "Ver colheitas (abre em outra aba)", href: "/lavoura/colheitas" },
  withoutList: ["field_harvest:create", "harvest:read", "field:read", "partner:read"],
  trail: "Colheitas",
  detail: "/lavoura/colheitas",
  cached: harvestRecordKeys.detail(HARVEST_RECORD_ID),
  list: "/lavoura/colheitas",
  another: "Registrar e adicionar outra carga",
  steps: true,
  cleared: "Formulário limpo para a próxima carga.",
  refreshed: [harvestRecordKeys.lists(), plantingCostKeys.all, harvestComparisonKeys.all],
  serve: () => {
    serveHarvests();
    serveMachines([]);
    servePlantings();
    serveFarmFilters();
    servePartners();
  },
  fill: async () => {
    const step = await screen.findByRole("heading", { level: 2 });
    if (step.textContent === "De onde e para onde") {
      await choose("Talhão", "Talhão A");
      await press("Continuar");
      await screen.findByRole("heading", { level: 2, name: "A carga" });
    }
    await type("Peso líquido", "18000");
    await type("Peso final", "17460");
  },
  edit: () => type("Peso final", "17000"),
};

beforeEach(() => {
  resetNavigation();
  window.sessionStorage.clear();
  setActiveCompanyId("c1");
});

afterEach(() => vi.restoreAllMocks());

describeRegisterRetries([application, harvestRecord]);
