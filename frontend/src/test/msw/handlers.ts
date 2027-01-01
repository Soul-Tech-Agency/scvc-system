import { HttpResponse, http as rawHttp } from "msw";

import { API_URL, http } from "./http";

const nothingLinked = { data: [], undo_refused: null };

export const handlers = [
  rawHttp.get(`${API_URL}/titles/:id/documents`, () =>
    HttpResponse.json({ data: { own: [], settlements: [], by_type: {} } }),
  ),
  rawHttp.get(`${API_URL}/documents/duplicates`, () =>
    HttpResponse.json({ duplicates: [], restricted_count: 0 }),
  ),
  http.get("/permissions", ({ response }) =>
    response(200).json({ data: [], implied: {}, not_configured: [] }),
  ),
  http.get("/employee-payments/advance-split", ({ response }) => response(200).json({ data: null })),
  http.get("/employee-payments/month-salary", ({ response }) =>
    response(200).json({
      data: { will_launch: false, has_advances: false, left_amount: null, advances_amount: 0 },
    }),
  ),
  http.get("/payroll/cost-centers", ({ response }) => response(200).json({ data: [] })),
  http.get("/health", ({ response }) =>
    response(200).json({ data: { status: "ok" } }),
  ),
  http.get("/company-exports", ({ response }) =>
    response(200).json({ data: [], meta: { page: 1, per_page: 100, total: 0 } }),
  ),
  http.get("/fiscal-profile", ({ response }) =>
    response(404).json({ error: { code: "not_found", message: "Registro não encontrado.", field: null } }),
  ),
  http.get("/invoices/{id}/future-delivery", ({ response }) =>
    response(200).json({
      data: {
        kind: null,
        company_role: null,
        invoice_note: null,
        link_suggestion: null,
        another_input_purchase: false,
      },
    }),
  ),
  http.get("/producer-withholdings/{producer_id}", ({ params, response }) =>
    response(200).json({ data: { producer_id: params.producer_id, producer_name: null, taxes: [] } }),
  ),
  http.get("/cards", ({ response }) =>
    response(200).json({ data: [], meta: { page: 1, per_page: 100, total: 0 } }),
  ),
  http.get("/broker-debits", ({ response }) =>
    response(200).json({ data: [], meta: { page: 1, per_page: 20, total: 0 } }),
  ),
  http.get("/purchase-requests/{id}/quotes/{quote_id}/files", ({ response }) =>
    response(200).json({ data: [], meta: { can_send: true } }),
  ),
  http.get("/input-purchases/alike", ({ response }) => response(200).json({ data: { total: 0, purchases: [] } })),
  http.get("/plantings/{id}/costs", ({ response }) =>
    response(404).json({ error: { code: "not_found", message: "Registro não encontrado.", field: null } }),
  ),
  http.get("/harvests", ({ response }) =>
    response(200).json({ data: [], meta: { page: 1, per_page: 100, total: 0 } }),
  ),
  http.get("/machines", ({ response }) =>
    response(200).json({ data: [], meta: { page: 1, per_page: 100, total: 0 } }),
  ),
  http.get("/finance/reports/contracts-totals", ({ response }) =>
    response(200).json({ company_kind: "grain_merchant", groups: [] }),
  ),
  http.get("/purchase-withholdings", ({ response }) =>
    response(200).json({ data: [], meta: { page: 1, per_page: 20, total: 0, totals: [] } }),
  ),
  http.get("/purchase-withholdings/guides", ({ response }) =>
    response(200).json({ data: [], meta: { in_force: 0, paid: 0, open: 0, count: 0, reversed_count: 0 } }),
  ),
  http.get("/harvest-closings", ({ response }) =>
    response(200).json({ data: [], meta: { page: 1, per_page: 25, total: 0 } }),
  ),
  http.get("/printable-forms/templates", ({ response }) =>
    response(200).json({ data: [], meta: { page: 1, per_page: 20, total: 0 } }),
  ),
  http.get("/procurement/settings", ({ response }) =>
    response(200).json({ data: { approval_required: false, approval_from: null } }),
  ),
  http.get("/purchase-requests", ({ response }) =>
    response(200).json({ data: [], meta: { page: 1, per_page: 1, total: 0 } }),
  ),
  http.get("/intercompany-settlements/differing", ({ response }) => response(200).json({ data: [] })),
  http.get("/contracts/notices", ({ response }) => response(200).json({ data: [] })),
  http.get("/sales", ({ request, response }) =>
    new URL(request.url).searchParams.has("awaiting_contract")
      ? response(200).json({ data: [], meta: { page: 1, per_page: 1, total: 0 } })
      : undefined,
  ),
  http.get("/time-sheets/notices", ({ response }) =>
    response(200).json({ data: { incomplete: [], own_adjustments: [], own_closings: [], own_expected_changes: [] } }),
  ),
  http.get("/period-closes/reopened", ({ response }) => response(200).json({ data: [] })),
  http.get("/period-closes/changed", ({ response }) => response(200).json({ data: [] })),
  http.get("/movements", ({ response }) =>
    response(200).json({ data: [], meta: { page: 1, per_page: 100, total: 0 } }),
  ),
  http.get("/movements/at-grain-merchants", ({ response }) => response(200).json({ data: [] })),
  http.get("/movements/changes", ({ response }) => response(200).json({ data: [], total: 0 })),
  http.get("/movements/{id}/reversal-preview", ({ response }) =>
    response(404).json({ error: { code: "not_found", message: "Registro não encontrado.", field: null } }),
  ),
  http.get("/change-records", ({ response }) =>
    response(200).json({ data: [], meta: { page: 1, per_page: 100, total: 0 } }),
  ),
  http.get("/payment-account-changes", ({ response }) => response(200).json({ data: [], total: 0 })),
  http.get("/payment-account-changes/companies", ({ response }) => response(200).json({ data: [] })),
  http.get("/withholding-notices", ({ response }) => response(200).json({ data: [] })),
  http.get("/finance/settings", ({ response }) =>
    response(200).json({
      data: {
        shareholder_withdrawals_fee_free: false,
        drying_cleaning_fee_per_sack: null,
        withdrawal_markup_per_sack: 1_000,
        shareholders: [],
        buyer_payment_business_days: null,
        producer_payment_business_days: null,
        shortfall_charge_term_business_days: null,
      },
    }),
  ),
  http.get("/shareholder-farms", ({ response }) => response(200).json({ data: [] })),
  http.get("/finance/default-due", ({ response }) => response(200).json({ data: { sale: null, purchase: null } })),
  http.get("/tickets", ({ response }) =>
    response(200).json({ data: [], meta: { page: 1, per_page: 20, total: 0 } }),
  ),
  http.get("/open-tickets", ({ response }) =>
    response(200).json({ data: [], meta: { page: 1, per_page: 100, total: 0 }, last_reported_at: null }),
  ),
  http.get("/tickets/{id}/links", ({ response }) => response(200).json(nothingLinked)),
  http.get("/discount-aliases/{id}/received-tickets", ({ response }) =>
    response(200).json({ data: { tickets: 0, with_two_moistures: 0 } }),
  ),
  http.get("/stock-balances", ({ response }) =>
    response(200).json({ data: [], meta: { page: 1, per_page: 20, total: 0 } }),
  ),
  http.get("/residue-report", ({ response }) => response(200).json({ data: { ever_produced: false, products: [] } })),
  http.get("/scale-reviews/summary", ({ response }) =>
    response(200).json({ data: { removals: 0, changes: 0, reasons_pending: 0, months_closed: 0, awaiting_links: 0, rejected: 0, possible_duplicates: 0, can_decide: true } }),
  ),
  http.get("/tasks/mine/notice", ({ response }) =>
    response(200).json({ data: { new: 0, due_today: 0, overdue: 0, total: 0 } }),
  ),
];
