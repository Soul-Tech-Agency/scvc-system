import type { components } from "@/lib/api/schema";

type ScaleData = components["schemas"]["ScaleData"];
type TicketData = components["schemas"]["TicketData"];
type OpenTicketData = components["schemas"]["OpenTicketData"];
type TicketParticipantData = components["schemas"]["TicketParticipantData"];
type TicketProductData = components["schemas"]["TicketProductData"];
type TicketDiscountData = components["schemas"]["TicketDiscountData"];
type ParticipantAliasData = components["schemas"]["ParticipantAliasData"];
type ProductAliasData = components["schemas"]["ProductAliasData"];
type DiscountAliasData = components["schemas"]["DiscountAliasData"];
type ScaleRemovalData = components["schemas"]["ScaleRemovalData"];
type DoNotPostData = components["schemas"]["TicketDoNotPostData"];
type CoveringExitData = components["schemas"]["CoveringExitData"];
type TicketCorrectionData = components["schemas"]["TicketCorrectionData"];
type EntryReversalData = components["schemas"]["EntryReversalPreviewData"];
type EntryReversalUseData = components["schemas"]["EntryReversalUseData"];

export type CorrectionFixture = Omit<TicketCorrectionData, "source" | "changes" | "scale_change_id"> &
  Partial<Pick<TicketCorrectionData, "source" | "changes" | "scale_change_id">>;

export type TicketFixture = Omit<Partial<TicketData>, "corrections"> & {
  corrections?: CorrectionFixture[];
};

export function aCorrection(correction: CorrectionFixture): TicketCorrectionData {
  return {
    source: correction.user_id === null ? "scale" : "user",
    changes: null,
    scale_change_id: null,
    ...correction,
  };
}

export type ScaleRemovalFixture = Omit<ScaleRemovalData, "reasons" | "links"> & {
  reasons: string[];
  links?: {
    kind: string;
    reference: string | null;
    record_id: string | null;
    detail: Record<string, unknown> | null;
  }[];
};

export const SCALE_ID = "01960000-0000-7000-8000-000000000b01";
export const TICKET_ID = "01960000-0000-7000-8000-000000000e01";
export const EXIT_ID = "01960000-0000-7000-8000-000000000f09";
export const ME_ID = "01960000-0000-7000-8000-000000000001";

export function aScale(overrides: Partial<ScaleData> = {}): ScaleData {
  return {
    id: SCALE_ID,
    name: "Balança da matriz",
    responsible_user_id: "01960000-0000-7000-8000-000000000002",
    responsible_name: "Ana Souza",
    last_ticket_at: "2026-10-14T12:12:00Z",
    created_at: "2026-10-01T12:00:00Z",
    deleted_at: null,
    auto_reversal: {
      enabled: false,
      daily_cap: 3,
      used_last_24h: 0,
      since: null,
      enabled_by_user_id: null,
      enabled_by_name: null,
    },
    ...overrides,
  };
}

export function aTicketProduct(overrides: Partial<TicketProductData> = {}): TicketProductData {
  return {
    alias_id: "01960000-0000-7000-8000-000000000c03",
    name: "MILHO EM GRAO",
    external_id: "3",
    product_id: "01960000-0000-7000-8000-0000000000d1",
    product_name: "Milho",
    product_category: "grain",
    product_subcategory: "corn",
    product_unit: "kilogram",
    ...overrides,
  };
}

export function aTicketParticipant(overrides: Partial<TicketParticipantData> = {}): TicketParticipantData {
  return {
    alias_id: "01960000-0000-7000-8000-000000000c15",
    partner_type: "producer",
    name: "João da Silva",
    external_id: "15",
    partner_id: "01960000-0000-7000-8000-000000000a91",
    partner_name: "João da Silva",
    own_stock: false,
    ...overrides,
  };
}

export function aTicketDiscount(overrides: Partial<TicketDiscountData> = {}): TicketDiscountData {
  return {
    alias_id: "01960000-0000-7000-8000-000000000c01",
    name: "Umidade",
    external_id: "1",
    measured_value: "18.5",
    discount_percentage: "3",
    weight_kg: "540",
    ...overrides,
  };
}

export function aTicket({ corrections = [], ...overrides }: TicketFixture = {}): TicketData {
  return {
    stock_negative_balance: null,
    scale_removal: null,
    scale_change: null,
    id: TICKET_ID,
    scale_id: SCALE_ID,
    scale_name: "Balança da matriz",
    scale_responsible_user_id: "01960000-0000-7000-8000-000000000002",
    scale_responsible_name: "Ana Souza",
    external_id: "9981234",
    scale_code: "48213",
    direction: "inbound",
    tare_weight_kg: 14_500,
    gross_weight_kg: 32_500,
    net_weight_kg: 18_000,
    discount_weight_kg: "540",
    final_weight_kg: "17460",
    first_weighing_at: "2026-10-14T11:41:00Z",
    second_weighing_at: "2026-10-14T12:12:00Z",
    tractor_plate: "ABC1D23",
    trailer_plates: ["DEF2G34", "HIJ3K45"],
    third_party: false,
    corrected: false,
    corrections: corrections.map(aCorrection),
    stock_status: "posted",
    stock_weight_kg: "17460",
    stock_movement_id: "01960000-0000-7000-8000-000000000f01",
    stock_rejection: null,
    stock_rejection_title_id: null,
    closed_month: null,
    harvest_id: null,
    harvest_name: null,
    alerted_at: null,
    product: aTicketProduct(),
    participants: [aTicketParticipant()],
    discounts: [aTicketDiscount()],
    created_at: "2026-10-14T12:13:00Z",
    deleted_at: null,
    origin: "scale",
    manual: null,
    do_not_post: null,
    ...overrides,
  };
}

export function anEntryUse(overrides: Partial<EntryReversalUseData> = {}): EntryReversalUseData {
  return {
    kind: "purchase",
    movement_id: "01960000-0000-7000-8000-000000000f11",
    purchase_id: "01960000-0000-7000-8000-0000000000c1",
    occurred_at: "2026-10-12T15:00:00Z",
    quantity: 27_000_000,
    description: "Compra de Milho, Ana",
    ...overrides,
  };
}

export function anEntryReversal(overrides: Partial<EntryReversalData> = {}): EntryReversalData {
  return {
    used: true,
    owner_name: "Ana",
    own_stock: false,
    product_name: "Milho",
    category: "grain",
    unit: "kilogram",
    harvest_name: "Milho 2026",
    entry_quantity: 30_000_000,
    balance_now: 3_000_000,
    balance_after: -27_000_000,
    purchased_quantity: 27_000_000,
    uses: [anEntryUse()],
    uses_total: 1,
    blockers: [],
    can_accept: true,
    who_can: ["ticket:update", "movement:create", "stock_balance:read"],
    preview_token: "token-1",
    ...overrides,
  };
}

export function anOpenTicket(overrides: Partial<OpenTicketData> = {}): OpenTicketData {
  return {
    scale_id: SCALE_ID,
    scale_name: "Balança da matriz",
    external_id: "9101",
    situation: "weighing",
    scale_code: "48300",
    direction: "inbound",
    product_name: "SOJA",
    producer_name: "Produtor Um",
    customer_name: null,
    tractor_plate: "ABC1D23",
    gross_weight_kg: 33_000,
    tare_weight_kg: null,
    first_weighing_at: "2026-10-13T17:20:00Z",
    reported_at: new Date().toISOString(),
    ...overrides,
  };
}

export function aDoNotPost(overrides: Partial<DoNotPostData> = {}): DoNotPostData {
  return {
    covered_by: "movement",
    covered_by_id: EXIT_ID,
    marked_at: "2026-12-27T13:40:00Z",
    user_id: "01960000-0000-7000-8000-000000000002",
    user_name: "Ana Souza",
    reason: "Venda digitada antes da balança voltar",
    covered_quantity_kg: "17460",
    difference_kg: null,
    exit_free_kg: null,
    ...overrides,
  };
}

export function aCoveringExit(overrides: Partial<CoveringExitData> = {}): CoveringExitData {
  return {
    covered_by: "movement",
    covered_by_id: EXIT_ID,
    code: null,
    occurred_at: "2026-10-14T13:00:00Z",
    partner_id: "p9",
    partner_name: "Cooperativa Sul",
    quantity_kg: "17460",
    free_kg: "17460",
    difference_kg: "0",
    covers: [],
    moved_from_ticket_id: null,
    ...overrides,
  };
}

export function anOwnExitTicket(overrides: TicketFixture = {}): TicketData {
  return aTicket({
    direction: "outbound",
    stock_status: "reverted",
    stock_movement_id: null,
    participants: [aTicketParticipant({ own_stock: true, partner_id: null, partner_name: null })],
    ...overrides,
  });
}

export function aParticipantAlias(overrides: Partial<ParticipantAliasData> = {}): ParticipantAliasData {
  return {
    id: "01960000-0000-7000-8000-000000000c15",
    scale_id: SCALE_ID,
    scale_name: "Balança da matriz",
    partner_type: "producer",
    external_id: "15",
    name: "Magno",
    partner_id: null,
    partner_name: null,
    own_stock: false,
    created_at: "2026-10-14T12:13:00Z",
    ...overrides,
  };
}

export function aProductAlias(overrides: Partial<ProductAliasData> = {}): ProductAliasData {
  return {
    id: "01960000-0000-7000-8000-000000000c03",
    scale_id: SCALE_ID,
    scale_name: "Balança da matriz",
    external_id: "3",
    name: "MILHO EM GRAO",
    product_id: null,
    product_name: null,
    no_stock: false,
    product_category: null,
    product_subcategory: null,
    product_unit: null,
    created_at: "2026-10-14T12:13:00Z",
    ...overrides,
  };
}

export function aDiscountAlias(overrides: Partial<DiscountAliasData> = {}): DiscountAliasData {
  return {
    id: "01960000-0000-7000-8000-000000000c01",
    scale_id: SCALE_ID,
    scale_name: "Balança da matriz",
    external_id: "1",
    name: "Umidade",
    moisture: true,
    impurity: false,
    created_at: "2026-10-14T12:13:00Z",
    ...overrides,
  };
}

export function aScaleRemoval(overrides: Partial<ScaleRemovalFixture> = {}): ScaleRemovalData {
  const removal: ScaleRemovalFixture = {
    id: "01960000-0000-7000-8000-000000000e91",
    status: "in_review",
    origin: "app_report",
    outcome: "pending",
    automatic: false,
    detected_at: "2026-12-03T13:50:00Z",
    removed_at_scale_at: "2026-12-03T13:47:00Z",
    removed_by_scale_user: "Operador Teste",
    reasons: ["linked"],
    links: [],
    links_checked_at: "2026-12-03T13:51:00Z",
    reason: null,
    reason_note: null,
    reason_set_at: null,
    reason_set_by: null,
    resolved_at: null,
    resolved_by: null,
    reversed_at: null,
    returned_at: null,
    reposted_at: null,
    events: [],
    ...overrides,
  };
  return removal as unknown as ScaleRemovalData;
}
