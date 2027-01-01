import { screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse } from "msw";
import { NuqsTestingAdapter, type OnUrlUpdateFunction } from "nuqs/adapters/testing";
import type { ReactElement } from "react";

import type { ActiveCompany } from "@/lib/account/active-company-context";
import type { components } from "@/lib/api/schema";
import { aCompany, aPartnerDetail, aPartnerListItem } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { renderInCompany } from "@/test/render";

import { SERVER_CLOCK_PATH } from "../api/server-clock";
import type { TitleRow } from "../api/titles";
import { aTitle, accountTotals, anAccountDetail } from "./factories";

type AccountData = components["schemas"]["AccountData"];
type CardData = components["schemas"]["CardData"];
type CategoryData = components["schemas"]["CategoryData"];
type TransactionData = components["schemas"]["TransactionData"];
type SettingsData = components["schemas"]["SettingsData"];
type TitleData = components["schemas"]["TitleData"];
type TitleDetailData = components["schemas"]["TitleWithPaymentAccountData"];
type FreightData = components["schemas"]["FreightData"];
type InputPurchaseData = components["schemas"]["InputPurchaseData"];
type MovementData = components["schemas"]["MovementData"];
type TicketData = components["schemas"]["TicketData"];
type PartnerData = components["schemas"]["PartnerData"];
type ProductData = components["schemas"]["ProductData"];
type HarvestData = components["schemas"]["HarvestData"];
type CompanyData = components["schemas"]["CompanyData"];
type PlantingData = components["schemas"]["PlantingData"];
type BoardPriceData = components["schemas"]["BoardPriceData"];
type ContractData = components["schemas"]["ContractData"];
type FixationData = components["schemas"]["FixationData"];
type ContractLinkData = components["schemas"]["ContractLinkData"];
type PurchaseData = components["schemas"]["PurchaseData"];
type SaleData = components["schemas"]["SaleData"];
type WithdrawalData = components["schemas"]["WithdrawalData"];
type CompanyWithdrawalData = components["schemas"]["CompanyWithdrawalData"];
type CompanyWithdrawalTotals = components["schemas"]["CompanyWithdrawalTotals"];
type CommissionData = components["schemas"]["CommissionData"];
type CommissionTotalsData = components["schemas"]["CommissionTotalsData"];
type BrokerDebitData = components["schemas"]["BrokerDebitData"];

export type Served = { queries: URLSearchParams[]; bodies: unknown[] };

function served(): Served {
  return { queries: [], bodies: [] };
}

function meta(query: URLSearchParams, total: number) {
  return { page: Number(query.get("page") ?? 1), per_page: Number(query.get("per_page") ?? 20), total };
}

const NOT_FOUND = { error: { code: "not_found", message: "Registro não encontrado.", field: null } };

export function serveAccounts(rows: AccountData[], total?: number): Served {
  const record = served();
  server.use(
    http.get("/accounts", ({ request, response }) => {
      const query = new URL(request.url).searchParams;
      record.queries.push(query);
      return response(200).json({
        data: rows,
        meta: { ...meta(query, total ?? rows.length), totals: accountTotals(rows) },
      });
    }),
    http.get("/accounts/{id}", ({ params, response }) => {
      const account = rows.find((row) => row.id === params.id);
      return account ? response(200).json({ data: anAccountDetail(account) }) : response(404).json(NOT_FOUND);
    }),
  );
  return record;
}

export function serveCards(rows: CardData[]): Served {
  const record = served();
  server.use(
    http.get("/cards", ({ request, response }) => {
      const query = new URL(request.url).searchParams;
      record.queries.push(query);
      return response(200).json({ data: rows, meta: meta(query, rows.length) });
    }),
    http.get("/cards/{id}", ({ params, response }) => {
      const card = rows.find((row) => row.id === params.id);
      return card ? response(200).json({ data: card }) : response(404).json(NOT_FOUND);
    }),
  );
  return record;
}

export function serveCategories(rows: CategoryData[]): Served {
  const record = served();
  server.use(
    http.get("/categories", ({ request, response }) => {
      const query = new URL(request.url).searchParams;
      record.queries.push(query);
      const kind = query.get("kind");
      const data = kind ? rows.filter((row) => row.kind === kind) : rows;
      return response(200).json({ data, meta: meta(query, data.length) });
    }),
    http.get("/categories/{id}", ({ params, response }) => {
      const category = rows.find((row) => row.id === params.id);
      return category ? response(200).json({ data: { ...category, forgiven_payables: null } }) : response(404).json(NOT_FOUND);
    }),
  );
  return record;
}

export function serveTransactions(
  pick: (query: URLSearchParams) => TransactionData[],
  total?: number,
): Served {
  const record = served();
  server.use(
    http.get("/transactions", ({ request, response }) => {
      const query = new URL(request.url).searchParams;
      record.queries.push(query);
      const rows = pick(query);
      return response(200).json({ data: rows, meta: meta(query, total ?? rows.length) });
    }),
  );
  return record;
}

export function serveSettings(settings: SettingsData, pendingWithdrawals = 0): Served {
  const record = served();
  server.use(
    http.get("/finance/settings", ({ response }) => response(200).json({ data: settings })),
    http.get("/withdrawals", ({ request, response }) => {
      const query = new URL(request.url).searchParams;
      record.queries.push(query);
      return response(200).json({ data: [], meta: meta(query, pendingWithdrawals) });
    }),
  );
  return record;
}

export function serveDefaultDue(read: (on: string) => Partial<components["schemas"]["DefaultDueData"]>): Served {
  const record = served();
  server.use(
    http.get("/finance/default-due", ({ request, response }) => {
      const query = new URL(request.url).searchParams;
      record.queries.push(query);
      return response(200).json({ data: { sale: null, purchase: null, ...read(query.get("on") ?? "") } });
    }),
  );
  return record;
}

export function servePartners(rows: PartnerData[]): Served {
  const record = served();
  server.use(
    http.get("/partners", ({ request, response }) => {
      const query = new URL(request.url).searchParams;
      record.queries.push(query);
      return response(200).json({ data: rows.map(aPartnerListItem), meta: meta(query, rows.length) });
    }),
    http.get("/partners/{id}", ({ params, response }) => {
      const partner = rows.find((row) => row.id === params.id);
      return partner ? response(200).json({ data: aPartnerDetail(partner) }) : response(404).json(NOT_FOUND);
    }),
  );
  return record;
}

export function serveProducts(rows: ProductData[]): Served {
  const record = served();
  server.use(
    http.get("/products", ({ request, response }) => {
      const query = new URL(request.url).searchParams;
      record.queries.push(query);
      return response(200).json({ data: rows, meta: meta(query, rows.length) });
    }),
    http.get("/products/{id}", ({ params, response }) => {
      const product = rows.find((row) => row.id === params.id);
      return product ? response(200).json({ data: product }) : response(404).json(NOT_FOUND);
    }),
  );
  return record;
}

export function serveTitles(
  pick: (query: URLSearchParams) => TitleData[],
  {
    total,
    totals = { open_amount: 0, overdue_amount: 0 },
    overdue = { count: 0, amount: 0 },
  }: {
    total?: number;
    totals?: { open_amount: number; overdue_amount: number };
    overdue?: { count: number; amount: number };
  } = {},
): Served {
  const record = served();
  server.use(
    http.get("/titles", ({ request, response }) => {
      const query = new URL(request.url).searchParams;
      record.queries.push(query);
      if (query.get("status") === "overdue" && query.get("per_page") === "1") {
        return response(200).json({
          data: [],
          meta: { ...meta(query, overdue.count), totals: { open_amount: overdue.amount, overdue_amount: overdue.amount } },
        });
      }
      const rows = pick(query);
      return response(200).json({ data: rows, meta: { ...meta(query, total ?? rows.length), totals } });
    }),
  );
  return record;
}

export function servePayables(rows: TitleRow[], totals = { open_amount: 0, overdue_amount: 0 }): Served {
  const record = served();
  server.use(
    http.get("/payables", ({ request, response }) => {
      const query = new URL(request.url).searchParams;
      record.queries.push(query);
      return response(200).json({ data: rows, meta: { ...meta(query, rows.length), totals } });
    }),
  );
  return record;
}

export function serveTitle(read: () => TitleDetailData): Served {
  const record = served();
  server.use(
    http.get("/titles/{id}", ({ response }) => {
      record.queries.push(new URLSearchParams());
      return response(200).json({ data: read() });
    }),
  );
  return record;
}

export function serveFreights(pick: (query: URLSearchParams) => FreightData[], total?: number): Served {
  const record = served();
  server.use(
    http.get("/freights", ({ request, response }) => {
      const query = new URL(request.url).searchParams;
      record.queries.push(query);
      const rows = pick(query);
      return response(200).json({ data: rows, meta: meta(query, total ?? rows.length) });
    }),
  );
  return record;
}

export function serveFreight(read: () => FreightData): Served {
  const record = served();
  server.use(http.get("/freights/{id}", ({ response }) => response(200).json({ data: read() })));
  return record;
}

export function serveInputPurchases(
  pick: (query: URLSearchParams) => InputPurchaseData[],
  total?: number,
): Served {
  const record = served();
  server.use(
    http.get("/input-purchases", ({ request, response }) => {
      const query = new URL(request.url).searchParams;
      record.queries.push(query);
      const rows = pick(query);
      return response(200).json({ data: rows, meta: meta(query, total ?? rows.length) });
    }),
  );
  return record;
}

export function serveInputPurchase(read: () => InputPurchaseData): Served {
  const record = served();
  server.use(
    http.get("/input-purchases/{id}", ({ response }) => {
      record.queries.push(new URLSearchParams());
      return response(200).json({ data: read() });
    }),
  );
  return record;
}

export function serveMovements(pick: (query: URLSearchParams) => MovementData[]): Served {
  const record = served();
  server.use(
    http.get("/movements", ({ request, response }) => {
      const query = new URL(request.url).searchParams;
      record.queries.push(query);
      const rows = pick(query);
      return response(200).json({ data: rows, meta: meta(query, rows.length) });
    }),
  );
  return record;
}

export function serveTickets(rows: TicketData[]): Served {
  const record = served();
  server.use(
    http.get("/tickets", ({ request, response }) => {
      const query = new URL(request.url).searchParams;
      record.queries.push(query);
      const code = query.get("scale_code");
      const data = code ? rows.filter((row) => row.scale_code === code) : rows;
      return response(200).json({ data, meta: meta(query, data.length) });
    }),
    http.get("/tickets/{id}", ({ params, response }) => {
      const ticket = rows.find((row) => row.id === params.id);
      return ticket ? response(200).json({ data: ticket }) : response(404).json(NOT_FOUND);
    }),
  );
  return record;
}

export function servePlantings(rows: PlantingData[]): Served {
  const record = served();
  server.use(
    http.get("/plantings", ({ request, response }) => {
      const query = new URL(request.url).searchParams;
      record.queries.push(query);
      const harvest = query.get("harvest_id");
      const data = harvest ? rows.filter((row) => row.harvest_id === harvest) : rows;
      return response(200).json({ data, meta: meta(query, data.length) });
    }),
    http.get("/plantings/{id}", ({ params, response }) => {
      const planting = rows.find((row) => row.id === params.id);
      return planting ? response(200).json({ data: planting }) : response(404).json(NOT_FOUND);
    }),
  );
  return record;
}

export function serveHarvests(rows: HarvestData[]): Served {
  const record = served();
  server.use(
    http.get("/harvests", ({ request, response }) => {
      const query = new URL(request.url).searchParams;
      record.queries.push(query);
      const crop = query.get("crop");
      const data = crop ? rows.filter((row) => row.crop === crop) : rows;
      return response(200).json({ data, meta: meta(query, data.length) });
    }),
    http.get("/harvests/{id}", ({ params, response }) => {
      const harvest = rows.find((row) => row.id === params.id);
      return harvest ? response(200).json({ data: harvest }) : response(404).json(NOT_FOUND);
    }),
  );
  return record;
}

export function serveServerClock(ahead = 0) {
  server.use(
    http.untyped.head(
      `${window.location.origin}${SERVER_CLOCK_PATH}`,
      () => new HttpResponse(null, { headers: { Date: new Date(Date.now() + ahead).toUTCString() } }),
    ),
  );
}

export function serveBoardPrices(
  pick: (query: URLSearchParams) => BoardPriceData[],
  total?: (query: URLSearchParams, rows: BoardPriceData[]) => number,
): Served {
  const record = served();
  serveServerClock();
  server.use(
    http.get("/board-prices", ({ request, response }) => {
      const query = new URL(request.url).searchParams;
      record.queries.push(query);
      const rows = pick(query);
      return response(200).json({ data: rows, meta: meta(query, total ? total(query, rows) : rows.length) });
    }),
  );
  return record;
}

export function serveContracts(
  pick: (query: URLSearchParams) => ContractData[],
  total?: (query: URLSearchParams, rows: ContractData[]) => number,
): Served {
  const record = served();
  server.use(
    http.get("/contracts", ({ request, response }) => {
      const query = new URL(request.url).searchParams;
      record.queries.push(query);
      const rows = pick(query);
      return response(200).json({ data: rows, meta: meta(query, total ? total(query, rows) : rows.length) });
    }),
  );
  return record;
}

export function serveContract(read: (id: string) => ContractData | null): Served {
  const record = served();
  server.use(
    http.get("/contracts/{id}", ({ params, response }) => {
      record.queries.push(new URLSearchParams({ id: String(params.id) }));
      const contract = read(String(params.id));
      return contract ? response(200).json({ data: contract }) : response(404).json(NOT_FOUND);
    }),
  );
  return record;
}

export function serveFixations(read: () => FixationData[]): Served {
  const record = served();
  server.use(
    http.get("/fixations", ({ request, response }) => {
      const query = new URL(request.url).searchParams;
      record.queries.push(query);
      const rows = read();
      return response(200).json({ data: rows, meta: meta(query, rows.length) });
    }),
  );
  return record;
}

export function serveContractLinks(read: (query: URLSearchParams) => ContractLinkData[]): Served {
  const record = served();
  server.use(
    http.get("/contract-links", ({ request, response }) => {
      const query = new URL(request.url).searchParams;
      record.queries.push(query);
      const rows = read(query);
      return response(200).json({ data: rows, meta: meta(query, rows.length) });
    }),
  );
  return record;
}

export function servePurchases(
  read: (query: URLSearchParams) => PurchaseData[],
  total?: (query: URLSearchParams, rows: PurchaseData[]) => number,
): Served {
  const record = served();
  server.use(
    http.get("/purchases", ({ request, response }) => {
      const query = new URL(request.url).searchParams;
      record.queries.push(query);
      const rows = read(query);
      return response(200).json({ data: rows, meta: meta(query, total ? total(query, rows) : rows.length) });
    }),
  );
  return record;
}

export async function answerNote(answer = "Sim, a nota já está aqui") {
  await userEvent.click(screen.getByRole("radio", { name: answer }));
}

export const TAX_REASON = "Produtor isento por liminar";

export async function giveTaxReason() {
  await userEvent.type(screen.getByRole("textbox", { name: "Por que esta compra fica sem o imposto?" }), TAX_REASON);
}

export function servePurchase(read: () => PurchaseData): Served {
  const record = served();
  server.use(
    http.get("/purchases/{id}", ({ response }) => {
      record.queries.push(new URLSearchParams());
      return response(200).json({ data: read() });
    }),
  );
  return record;
}

export function serveSales(
  read: (query: URLSearchParams) => SaleData[],
  total?: (query: URLSearchParams, rows: SaleData[]) => number,
): Served {
  const record = served();
  server.use(
    http.get("/sales", ({ request, response }) => {
      const query = new URL(request.url).searchParams;
      record.queries.push(query);
      const rows = read(query);
      return response(200).json({ data: rows, meta: meta(query, total ? total(query, rows) : rows.length) });
    }),
  );
  return record;
}

export function serveSale(read: () => SaleData): Served {
  const record = served();
  server.use(
    http.get("/sales/{id}", ({ response }) => {
      record.queries.push(new URLSearchParams());
      return response(200).json({ data: read() });
    }),
  );
  return record;
}

export function serveWithdrawals(
  read: (query: URLSearchParams) => WithdrawalData[],
  total?: (query: URLSearchParams, rows: WithdrawalData[]) => number,
): Served {
  const record = served();
  server.use(
    http.get("/withdrawals", ({ request, response }) => {
      const query = new URL(request.url).searchParams;
      record.queries.push(query);
      const rows = read(query);
      return response(200).json({ data: rows, meta: meta(query, total ? total(query, rows) : rows.length) });
    }),
  );
  return record;
}

export function serveWithdrawal(read: () => WithdrawalData): Served {
  const record = served();
  server.use(
    http.get("/withdrawals/{id}", ({ response }) => {
      record.queries.push(new URLSearchParams());
      return response(200).json({ data: read() });
    }),
  );
  return record;
}

export function serveNextNumbers(numbers: Partial<Record<"sale" | "purchase", string>> = {}): Served {
  const record = served();
  server.use(
    http.get("/contracts/next-number", ({ request, response }) => {
      const query = new URL(request.url).searchParams;
      record.queries.push(query);
      const kind = query.get("kind") === "sale" ? "sale" : "purchase";
      const number = numbers[kind];
      return number
        ? response(200).json({ data: { number } })
        : response(500).json({ error: { code: "internal", message: "Erro interno. Tente novamente.", field: null } });
    }),
  );
  return record;
}

export function serveCommissions(
  read: (query: URLSearchParams) => CommissionData[],
  totals: CommissionTotalsData = { earned: 0, without_due_date: 0, open: 0, settled: 0 },
): Served {
  const record = served();
  server.use(
    http.get("/commissions", ({ request, response }) => {
      const query = new URL(request.url).searchParams;
      record.queries.push(query);
      const rows = read(query);
      return response(200).json({ data: rows, meta: { ...meta(query, rows.length), totals } });
    }),
  );
  return record;
}

export function serveBrokerDebits(read: (query: URLSearchParams) => BrokerDebitData[]): Served {
  const record = served();
  server.use(
    http.get("/broker-debits", ({ request, response }) => {
      const query = new URL(request.url).searchParams;
      record.queries.push(query);
      const rows = read(query);
      return response(200).json({ data: rows, meta: meta(query, rows.length) });
    }),
  );
  return record;
}

export function serveCompanyWithdrawals(
  read: (query: URLSearchParams) => CompanyWithdrawalData[],
  totals: Partial<CompanyWithdrawalTotals> = {},
): Served {
  const record = served();
  server.use(
    http.get("/company-withdrawals", ({ request, response }) => {
      const query = new URL(request.url).searchParams;
      record.queries.push(query);
      const rows = read(query);
      return response(200).json({
        data: rows,
        meta: {
          ...meta(query, rows.length),
          totals: { quantity: 2_400_000, cost: 472_000, quantity_without_cost: 0, ...totals },
        },
      });
    }),
  );
  return record;
}

export function serveNoInvoices(): void {
  server.use(
    http.get("/invoices", ({ response }) => response(200).json({ data: [], meta: { page: 1, per_page: 100, total: 0 } })),
    http.get("/titles/{id}", ({ response }) =>
      response(200).json({
        data: aTitle({ indicators: { missing_invoice: true, missing_receipt: false, receipt_mismatch: false } }),
      }),
    ),
  );
}

export function lastQuery(record: Served): URLSearchParams {
  const query = record.queries.at(-1);
  if (!query) throw new Error("No request was made");
  return query;
}

export const activeCompany = aCompany();
export const farmCompany = aCompany({ name: "Fazenda Boa Vista", kind: "farm" });

export function renderPage(
  ui: ReactElement,
  {
    membership,
    searchParams = "",
    onUrlUpdate,
    company = activeCompany,
    userId,
  }: {
    company?: CompanyData;
    membership?: ActiveCompany["membership"];
    searchParams?: string;
    onUrlUpdate?: OnUrlUpdateFunction;
    userId?: string;
  } = {},
) {
  return renderInCompany(
    <NuqsTestingAdapter searchParams={searchParams} onUrlUpdate={onUrlUpdate} hasMemory>
      {ui}
    </NuqsTestingAdapter>,
    { company, userId, ...(membership ? { membership } : {}) },
  );
}

export async function giveReason(reason = "Lançada em duplicidade.") {
  await userEvent.type(await screen.findByRole("textbox", { name: "Motivo do estorno" }), reason);
}

export async function chooseBeyondStock(choice: "Sobra técnica" | "Cobrir com entrada" = "Sobra técnica") {
  await userEvent.click(await screen.findByRole("radio", { name: choice }));
}

export type EncontroRowData = components["schemas"]["EncontroListItemData"];

export function serveEncontros(read: () => EncontroRowData[], total?: number): Served {
  const record = served();
  server.use(
    http.get("/offsets", ({ request, response }) => {
      const query = new URL(request.url).searchParams;
      record.queries.push(query);
      const rows = read();
      return response(200).json({ data: rows, meta: meta(query, total ?? rows.length) });
    }),
    http.get("/offsets/encontro-authors", ({ response }) => response(200).json({ data: [] })),
  );
  return record;
}
