import { TZDate } from "@date-fns/tz";
import { format } from "date-fns";
import { z } from "zod";

import {
  DATE_MESSAGES,
  QUANTITY_MESSAGES,
  isInvalidNumber,
  moneySchema,
  optionalMoneySchema,
  type NumberFieldValue,
} from "@/lib/form-schemas";
import { TIME_ZONE } from "@/lib/formatters";
import { isGrain } from "@/lib/product-categories";
import { isCalendarDate } from "@/lib/validators";

import type { RegisterMovementBody } from "../api/movements";
import { COMPANY_OWNER, harvestIdOf, ownerIdOf } from "../lib/stock-params";
import { TEXT_MAX_LENGTH, TEXT_TOO_LONG } from "../lib/text-limits";

export const MANUAL_KINDS = ["entry", "exit", "transfer", "adjustment", "loss"] as const;
export type ManualKind = (typeof MANUAL_KINDS)[number];

export const TRANSFER_TYPES = ["correction", "free", "sale", "company"] as const;
export type TransferType = (typeof TRANSFER_TYPES)[number];

export const DIRECTIONS = ["increase", "decrease"] as const;
export type Direction = (typeof DIRECTIONS)[number];

export const MOVEMENT_MESSAGES = {
  kind: "Escolha o tipo de movimento.",
  transferType: "Escolha o tipo de transferência.",
  direction: "Escolha se o saldo aumenta ou diminui.",
  product: "Escolha o produto.",
  owner: "Escolha de quem é o estoque.",
  harvest: "Escolha a safra ou marque Sem safra.",
  cost: "Informe o custo. Use R$ 0,00 se não houver.",
  partner: "Escolha o parceiro.",
  samePartner: "Escolha outro parceiro para receber.",
  sameSides: "Escolha outro dono ou outra safra para o destino.",
  buyer: "Escolha o parceiro que comprou.",
  salePrice: "Informe o preço por saca.",
  destinationCompany: "Escolha a companhia de destino.",
  destinationProduct: "Escolha o produto no destino.",
  reason: "Informe o motivo.",
  date: DATE_MESSAGES.invalid,
  time: "Hora inválida. Use hh:mm.",
  dateRequired: "Informe a data.",
  future: "A data e a hora não podem ser no futuro.",
};

export type MovementFormInput = {
  kind: ManualKind | null;
  transferType: TransferType | null;
  direction: Direction | null;
  product: string | null;
  productCategory: string | null;
  owner: string;
  harvest: string | null;
  quantity: NumberFieldValue;
  cost: NumberFieldValue;
  pricesSale: boolean;
  salePrice: NumberFieldValue;
  usedInHarvest: string | null;
  destinationCompany: string | null;
  destinationProduct: string | null;
  destinationOwner: string | null;
  destinationHarvest: string | null;
  reason: string;
  counterparty: string | null;
  date: string;
  time: string;
  whenChanged: boolean;
};

export type MovementFormValues = Omit<
  MovementFormInput,
  "kind" | "product" | "quantity" | "cost" | "salePrice"
> & {
  kind: ManualKind;
  product: string;
  quantity: number;
  cost: number | null;
  salePrice: number | null;
  occurredAt: string | null;
};

const TIME = /^([01]\d|2[0-3]):([0-5]\d)$/;
const INSTANT_FORMAT = "yyyy-MM-dd'T'HH:mm:ssxxx";

export function isTime(value: string): boolean {
  return TIME.test(value);
}

export function brasiliaInstant(date: string, time: string): string {
  const [year, month, day] = date.split("-").map(Number);
  const [hours, minutes] = (time === "" ? "00:00" : time).split(":").map(Number);
  return format(new TZDate(year, month - 1, day, hours, minutes, 0, 0, TIME_ZONE), INSTANT_FORMAT);
}

export function takesCost(kind: ManualKind | null, direction: Direction | null): boolean {
  return kind === "entry" || (kind === "adjustment" && direction === "increase");
}

export function takesOut(kind: ManualKind | null, direction: Direction | null): boolean {
  return (
    kind === "exit" ||
    kind === "loss" ||
    kind === "transfer" ||
    (kind === "adjustment" && direction === "decrease")
  );
}

function crossesCompanyStock(owner: string, destinationOwner: string | null): boolean {
  return (
    Boolean(owner && destinationOwner) &&
    (owner === COMPANY_OWNER) !== (destinationOwner === COMPANY_OWNER)
  );
}

export function needsReason(
  values: Pick<MovementFormInput, "kind" | "transferType" | "owner" | "destinationOwner">,
): boolean {
  const { kind, transferType, owner, destinationOwner } = values;
  if (kind === "transfer" && transferType === "correction") return crossesCompanyStock(owner, destinationOwner);
  return kind === "adjustment" || kind === "loss" || (kind === "transfer" && transferType === "free");
}

export function asksSalePrice(
  values: Pick<MovementFormInput, "kind" | "transferType" | "productCategory" | "pricesSale">,
): boolean {
  return (
    values.pricesSale &&
    values.kind === "transfer" &&
    values.transferType === "sale" &&
    isGrain(values.productCategory)
  );
}

type Issue = [keyof MovementFormInput, string];

const costSchema = optionalMoneySchema({ positive: false });

function costIssue(cost: NumberFieldValue): string | null {
  if (cost === null) return MOVEMENT_MESSAGES.cost;
  const parsed = costSchema.safeParse(cost);
  return parsed.success ? null : (parsed.error.issues[0]?.message ?? MOVEMENT_MESSAGES.cost);
}

const salePriceSchema = moneySchema({ requiredMessage: MOVEMENT_MESSAGES.salePrice });

function salePriceIssue(price: NumberFieldValue): string | null {
  const parsed = salePriceSchema.safeParse(price);
  return parsed.success ? null : (parsed.error.issues[0]?.message ?? MOVEMENT_MESSAGES.salePrice);
}

function quantityIssue(quantity: NumberFieldValue): string | null {
  if (quantity === null) return QUANTITY_MESSAGES.required;
  if (isInvalidNumber(quantity)) return quantity.invalid;
  return quantity > 0 ? null : QUANTITY_MESSAGES.positive;
}

function whenIssues(values: MovementFormInput, now: Date): Issue[] {
  if (!values.whenChanged) return [];
  const date = values.date.trim();
  const time = values.time.trim();
  const issues: Issue[] = [];
  if (date === "" && time !== "") issues.push(["date", MOVEMENT_MESSAGES.dateRequired]);
  if (date !== "" && !isCalendarDate(date)) issues.push(["date", MOVEMENT_MESSAGES.date]);
  if (time !== "" && !isTime(time)) issues.push(["time", MOVEMENT_MESSAGES.time]);
  if (issues.length === 0 && date !== "" && new Date(brasiliaInstant(date, time)) > now) {
    issues.push(["date", MOVEMENT_MESSAGES.future]);
  }
  return issues;
}

function transferIssues(values: MovementFormInput, grain: boolean): Issue[] {
  const issues: Issue[] = [];
  switch (values.transferType) {
    case null:
      issues.push(["transferType", MOVEMENT_MESSAGES.transferType]);
      break;
    case "correction": {
      if (!values.destinationOwner) issues.push(["destinationOwner", MOVEMENT_MESSAGES.owner]);
      if (grain && values.destinationHarvest === null) {
        issues.push(["destinationHarvest", MOVEMENT_MESSAGES.harvest]);
      }
      const sameOwner = values.destinationOwner === values.owner;
      const sameHarvest =
        !grain || (values.destinationHarvest !== null && values.destinationHarvest === values.harvest);
      if (values.destinationOwner && sameOwner && sameHarvest) {
        issues.push(["destinationOwner", MOVEMENT_MESSAGES.sameSides]);
      }
      break;
    }
    case "free":
      if (values.owner === "" || values.owner === COMPANY_OWNER) {
        issues.push(["owner", MOVEMENT_MESSAGES.partner]);
      }
      if (!values.destinationOwner || values.destinationOwner === COMPANY_OWNER) {
        issues.push(["destinationOwner", MOVEMENT_MESSAGES.partner]);
      } else if (values.destinationOwner === values.owner) {
        issues.push(["destinationOwner", MOVEMENT_MESSAGES.samePartner]);
      }
      break;
    case "sale":
      if (!values.destinationOwner || values.destinationOwner === COMPANY_OWNER) {
        issues.push(["destinationOwner", MOVEMENT_MESSAGES.buyer]);
      }
      if (asksSalePrice(values)) {
        const price = salePriceIssue(values.salePrice);
        if (price) issues.push(["salePrice", price]);
      }
      break;
    case "company":
      if (values.destinationCompany === null) {
        issues.push(["destinationCompany", MOVEMENT_MESSAGES.destinationCompany]);
      }
      if (values.destinationProduct === null) {
        issues.push(["destinationProduct", MOVEMENT_MESSAGES.destinationProduct]);
      }
      if (grain && values.destinationHarvest === null) {
        issues.push(["destinationHarvest", MOVEMENT_MESSAGES.harvest]);
      }
      break;
  }
  return issues;
}

export function movementIssues(values: MovementFormInput, now: Date = new Date()): Issue[] {
  if (values.kind === null) return [["kind", MOVEMENT_MESSAGES.kind]];
  const issues: Issue[] = [];
  const grain = isGrain(values.productCategory);
  const sale = values.kind === "transfer" && values.transferType === "sale";
  if (values.kind === "adjustment" && values.direction === null) {
    issues.push(["direction", MOVEMENT_MESSAGES.direction]);
  }
  if (values.product === null) issues.push(["product", MOVEMENT_MESSAGES.product]);
  const free = values.kind === "transfer" && values.transferType === "free";
  if (!sale && !free && values.owner === "") issues.push(["owner", MOVEMENT_MESSAGES.owner]);
  if (grain && values.harvest === null) issues.push(["harvest", MOVEMENT_MESSAGES.harvest]);
  const quantity = quantityIssue(values.quantity);
  if (quantity) issues.push(["quantity", quantity]);
  const outsideGrain = values.productCategory !== null && !grain;
  if (takesCost(values.kind, values.direction) && outsideGrain) {
    const cost = costIssue(values.cost);
    if (cost) issues.push(["cost", cost]);
  }
  if (values.kind === "transfer") issues.push(...transferIssues(values, grain));
  if (needsReason(values) && values.reason.trim() === "") {
    issues.push(["reason", MOVEMENT_MESSAGES.reason]);
  }
  if (Array.from(cleanReason(values.reason) ?? "").length > TEXT_MAX_LENGTH) {
    issues.push(["reason", TEXT_TOO_LONG]);
  }
  issues.push(...whenIssues(values, now));
  return issues;
}

export const movementFormSchema = z
  .object({
    kind: z.enum(MANUAL_KINDS).nullable(),
    transferType: z.enum(TRANSFER_TYPES).nullable(),
    direction: z.enum(DIRECTIONS).nullable(),
    product: z.string().nullable(),
    productCategory: z.string().nullable(),
    owner: z.string(),
    harvest: z.string().nullable(),
    quantity: z.custom<NumberFieldValue>(() => true),
    cost: z.custom<NumberFieldValue>(() => true),
    pricesSale: z.boolean(),
    salePrice: z.custom<NumberFieldValue>(() => true),
    usedInHarvest: z.string().nullable(),
    destinationCompany: z.string().nullable(),
    destinationProduct: z.string().nullable(),
    destinationOwner: z.string().nullable(),
    destinationHarvest: z.string().nullable(),
    reason: z.string(),
    counterparty: z.string().nullable(),
    date: z.string(),
    time: z.string(),
    whenChanged: z.boolean(),
  })
  .transform((values, context): MovementFormValues => {
    const issues = movementIssues(values);
    for (const [path, message] of issues) {
      context.addIssue({ code: "custom", message, path: [path], input: values });
    }
    const { kind, product, quantity } = values;
    if (issues.length > 0 || kind === null || product === null || typeof quantity !== "number") {
      return z.NEVER;
    }
    const date = values.date.trim();
    const occurredAt =
      values.whenChanged && date !== "" ? brasiliaInstant(date, values.time.trim()) : null;
    const cost = typeof values.cost === "number" ? values.cost : null;
    const salePrice =
      asksSalePrice(values) && typeof values.salePrice === "number" ? values.salePrice : null;
    const destinationHarvest =
      values.transferType === "free" ? values.harvest : values.destinationHarvest;
    return {
      ...values,
      kind,
      product,
      quantity,
      cost,
      salePrice,
      destinationHarvest,
      occurredAt,
    };
  });

const CONTROL_CHARACTERS = /[\u0000-\u001f\u007f-\u009f]+/g;

export function cleanReason(text: string): string | null {
  const cleaned = text.replace(CONTROL_CHARACTERS, " ").replace(/ {2,}/g, " ").trim();
  return cleaned === "" ? null : cleaned;
}

type Line = RegisterMovementBody["lines"][number];

function transferLines(values: MovementFormValues, grain: boolean): Line[] {
  const harvestOf = (harvest: string | null) => (grain ? harvestIdOf(harvest) : null);
  const quantity = values.quantity;
  if (values.transferType === "sale") {
    return [
      { product_id: values.product, owner_id: null, harvest_id: harvestOf(values.harvest), quantity },
      {
        product_id: values.product,
        owner_id: ownerIdOf(values.destinationOwner ?? COMPANY_OWNER),
        harvest_id: harvestOf(values.harvest),
        quantity,
      },
    ];
  }
  const origin: Line = {
    product_id: values.product,
    owner_id: ownerIdOf(values.owner),
    harvest_id: harvestOf(values.harvest),
    quantity,
  };
  if (values.transferType === "company") {
    return [
      origin,
      {
        company_id: values.destinationCompany,
        product_id: values.destinationProduct ?? values.product,
        owner_id: ownerIdOf(values.destinationOwner ?? COMPANY_OWNER),
        harvest_id: harvestOf(values.destinationHarvest),
        quantity,
      },
    ];
  }
  return [
    origin,
    {
      product_id: values.product,
      owner_id: ownerIdOf(values.destinationOwner ?? COMPANY_OWNER),
      harvest_id: harvestOf(values.destinationHarvest),
      quantity,
    },
  ];
}

export function movementBody(values: MovementFormValues): RegisterMovementBody {
  const grain = isGrain(values.productCategory);
  const body: RegisterMovementBody = { kind: values.kind, lines: [] };
  const reason = cleanReason(values.reason);
  if (reason) body.reason = reason;
  if (values.occurredAt) body.occurred_at = values.occurredAt;
  if (values.kind === "transfer") {
    body.lines = transferLines(values, grain);
    if (values.transferType === "sale") body.transfer_purpose = "sale";
    if (values.transferType === "correction" || values.transferType === "free") {
      body.transfer_purpose = "correction";
    }
    if (values.transferType === "free") body.without_charge = true;
    if (values.salePrice !== null) body.price_per_sack = values.salePrice;
    return body;
  }
  const line: Line = {
    product_id: values.product,
    owner_id: ownerIdOf(values.owner),
    harvest_id: grain ? harvestIdOf(values.harvest) : null,
    quantity: values.quantity,
  };
  if (takesCost(values.kind, values.direction) && !grain) line.cost = values.cost ?? 0;
  body.lines = [line];
  if (values.kind === "adjustment" && values.direction) body.direction = values.direction;
  if (values.kind === "exit" && values.counterparty) body.counterparty_id = values.counterparty;
  if ((values.kind === "exit" || values.kind === "loss") && !grain && values.usedInHarvest) {
    body.used_in_harvest_id = values.usedInHarvest;
  }
  return body;
}
