import { z } from "zod";

import {
  DATE_MESSAGES,
  QUANTITY_MESSAGES,
  dateSchema,
  isInvalidNumber,
  type NumberFieldValue,
} from "@/lib/form-schemas";
import { valueOf } from "@/lib/grain-value";
import { gramsToSacaHundredths } from "@/lib/units";

import type { RegisterPurchaseBody, UpdatePurchaseBody } from "../api/purchases";
import type { PurchasePart } from "../lib/commercial";
import type { Pricing } from "../lib/contracts";
import type { InstallmentInput } from "../lib/installments";
import { brasiliaMoment, brasiliaParts, instantMoment, isTime } from "../lib/moment";
import {
  PRODUCER_NOTE_CHOICES,
  PRODUCER_NOTE_MESSAGES,
  producerNoteOf,
  type ProducerNoteChoice,
} from "../lib/producer-note";
import { purchaseMomentOf } from "../lib/purchase-moment";
import {
  WITHHOLDING_MESSAGES,
  leavesTaxOut,
  ratesReachWhole,
  withholdingBreakdown,
  withholdingReasonIssue,
  type WithholdingChoice,
} from "../lib/withholdings";
import { BOARD_PRICE_MESSAGES } from "./board-price-schema";
import type { ContractQuantityUnit } from "./contract-schema";
import { dueDateIssue } from "./due-date";
import { installmentIssues, installmentValues } from "./installments-schema";

export const PURCHASE_MESSAGES = {
  producer: "Escolha o produtor.",
  product: "Escolha o produto.",
  harvest: "Escolha a safra ou marque Sem safra.",
  date: "Informe a data da compra.",
  future: "A data não pode ser no futuro.",
  time: "Informe a hora da compra.",
  futureMoment: "A data e a hora da compra não podem estar no futuro.",
  pricing: "Escolha como a compra será precificada.",
  boardPrice: "Escolha a lousa.",
  noBoardPrice: "Lance a lousa ou digite o preço.",
  noBoardPriceInDialog: "Lance a lousa ou digite o preço.",
  boardPriceUnread: "A lousa ainda não foi carregada.",
  premium: "Informe o adicional. Use R$ 0,00 se não houver.",
  price: "Informe o preço por saca.",
  contract: "Escolha o contrato.",
  due: "O vencimento não pode ser antes da data da compra.",
};

export const WITHOUT_HARVEST = "sem-safra";

export const PURCHASE_PRICINGS = ["spot", "contract", "later"] as const;
export type PurchasePricing = (typeof PURCHASE_PRICINGS)[number];

export const PURCHASE_PAYMENTS = ["single", "installments"] as const;
export type PurchasePayment = (typeof PURCHASE_PAYMENTS)[number];

export type PurchasePriceInput = {
  pricing: PurchasePricing | null;
  boardPrice: string | null;
  boardPricePrice: number | null;
  boardPriceSince: string | null;
  boardPriceUnread?: boolean;
  premium: NumberFieldValue;
  price?: NumberFieldValue;
  due?: string | null;
  contract: string | null;
  contractPricing: Pricing | null;
  contractPrice: number | null;
  contractPremium: number | null;
  above?: number;
};

export type RemainingOf = (contractId: string | null) => number | null;

export type PurchaseFormInput = PurchasePriceInput & {
  producer: string | null;
  product: string | null;
  harvest: string | null;
  quantity: NumberFieldValue;
  unit: ContractQuantityUnit;
  date: string | null;
  time: string | null;
  producerNote: ProducerNoteChoice | null;
  noWithholdingConfirmed: boolean;
  payment: PurchasePayment;
  installments: InstallmentInput[];
  withholdings: WithholdingChoice[] | null;
  usualTaxes: WithholdingChoice[];
  withholdingReason: string;
};

export type AvailableOf = (input: Pick<PurchaseFormInput, "producer" | "product" | "harvest">) => number | null;

export type PurchaseFormValues = RegisterPurchaseBody;

export type PurchasePriceValues = UpdatePurchaseBody;

export const EMPTY_PRICE: PurchasePriceInput = {
  pricing: null,
  boardPrice: null,
  boardPricePrice: null,
  boardPriceSince: null,
  premium: 0,
  due: null,
  contract: null,
  contractPricing: null,
  contractPrice: null,
  contractPremium: null,
};

export function lousaPriceOf(input: PurchasePriceInput): number | null {
  return pricePerSackOf({ ...input, price: undefined });
}

export function pricePerSackOf(input: PurchasePriceInput): number | null {
  if (needsBoardPrice(input) && input.price !== undefined) {
    return typeof input.price === "number" ? input.price : null;
  }
  if (input.pricing === "spot") {
    return input.boardPricePrice !== null && typeof input.premium === "number"
      ? input.boardPricePrice + input.premium
      : null;
  }
  if (input.pricing === "contract") {
    if (input.contractPricing === "fixed") {
      const typed = input.above ? input.price : undefined;
      return typed === undefined || typeof typed === "number" ? input.contractPrice : null;
    }
    if (input.contractPricing === "to_be_fixed" && input.boardPricePrice !== null) {
      return input.boardPricePrice + (input.contractPremium ?? 0);
    }
  }
  return null;
}

export function purchaseValueOf(quantity: NumberFieldValue, price: number | null): number | null {
  if (typeof quantity !== "number" || quantity <= 0 || price === null) return null;
  return valueOf(quantity, price);
}

export function purchaseQuantityOf<T extends NumberFieldValue>(
  { quantity, unit }: { quantity: T; unit: ContractQuantityUnit },
  available: number | null,
  remaining: number | null,
): T | number {
  if (unit !== "sc" || typeof quantity !== "number" || quantity <= 0 || available === null || available <= 0) {
    return quantity;
  }
  const readsAsBalance = gramsToSacaHundredths(quantity) === gramsToSacaHundredths(available);
  const wouldPassContract = remaining !== null && quantity <= remaining && available > remaining;
  return readsAsBalance && !wouldPassContract ? available : quantity;
}

export function aboveContractOf(
  input: Pick<PurchasePriceInput, "pricing" | "contractPricing">,
  quantity: NumberFieldValue | undefined,
  remaining: number | null,
): number {
  if (input.pricing !== "contract" || input.contractPricing !== "fixed") return 0;
  return typeof quantity === "number" && remaining !== null ? Math.max(0, quantity - remaining) : 0;
}

function priceAboveOf(input: PurchasePriceInput): number | null {
  return input.above && typeof input.price === "number" && input.price !== input.contractPrice ? input.price : null;
}

export function purchasePartsOf(input: PurchasePriceInput, quantity: NumberFieldValue): PurchasePart[] | null {
  const price = priceAboveOf(input);
  const above = input.above ?? 0;
  if (price === null || input.contractPrice === null || typeof quantity !== "number") return null;
  return [
    { quantity: quantity - above, price: input.contractPrice, above: false },
    { quantity: above, price, above: true },
  ]
    .filter((part) => part.quantity > 0)
    .map((part) => ({ ...part, value: valueOf(part.quantity, part.price) }));
}

export function purchaseGrossOf(input: PurchasePriceInput, quantity: NumberFieldValue): number | null {
  const parts = purchasePartsOf(input, quantity);
  return parts
    ? parts.reduce((total, part) => total + part.value, 0)
    : purchaseValueOf(quantity, pricePerSackOf(input));
}

export function needsBoardPrice(input: Pick<PurchasePriceInput, "pricing" | "contractPricing">): boolean {
  return input.pricing === "spot" || (input.pricing === "contract" && input.contractPricing === "to_be_fixed");
}

type Issue = { path: (string | number)[]; message: string };

export function priceIssues(input: PurchasePriceInput, missingBoardPrice = PURCHASE_MESSAGES.boardPrice): Issue[] {
  const issues: Issue[] = [];
  if (input.pricing === null) {
    issues.push({ path: ["pricing"], message: PURCHASE_MESSAGES.pricing });
    return issues;
  }
  if (input.pricing === "contract" && input.contract === null) {
    issues.push({ path: ["contract"], message: PURCHASE_MESSAGES.contract });
  }
  const typed = (needsBoardPrice(input) || Boolean(input.above)) && input.price !== undefined;
  if (typed) {
    if (input.price === null || input.price === undefined) issues.push({ path: ["price"], message: PURCHASE_MESSAGES.price });
    else if (isInvalidNumber(input.price)) issues.push({ path: ["price"], message: input.price.invalid });
    else if (input.price <= 0) issues.push({ path: ["price"], message: PURCHASE_MESSAGES.price });
  }
  if (needsBoardPrice(input) && input.boardPrice === null && !typed) {
    issues.push({
      path: ["boardPrice"],
      message: input.boardPriceUnread ? PURCHASE_MESSAGES.boardPriceUnread : missingBoardPrice,
    });
  }
  if (input.pricing === "spot" && !typed) {
    if (input.premium === null) issues.push({ path: ["premium"], message: PURCHASE_MESSAGES.premium });
    else if (isInvalidNumber(input.premium)) issues.push({ path: ["premium"], message: input.premium.invalid });
    else if (input.premium < 0) issues.push({ path: ["premium"], message: PURCHASE_MESSAGES.premium });
  }
  return issues;
}

export function priceBodyOf(input: PurchasePriceInput): UpdatePurchaseBody {
  const due = input.due == null ? {} : { due_on: input.due };
  if (needsBoardPrice(input) && typeof input.price === "number") {
    if (input.pricing === "spot") {
      return { spot_price: { board_price_id: input.boardPrice }, price_per_sack: input.price, ...due };
    }
    if (input.contract !== null) {
      return { contract: { contract_id: input.contract, board_price_id: input.boardPrice }, price_per_sack: input.price };
    }
  }
  if (input.pricing === "spot") {
    return {
      spot_price: {
        board_price_id: input.boardPrice,
        premium: typeof input.premium === "number" ? input.premium : 0,
      },
      ...due,
    };
  }
  if (input.pricing === "contract" && input.contract !== null) {
    const priceAbove = priceAboveOf(input);
    return {
      contract: {
        contract_id: input.contract,
        ...(input.contractPricing === "to_be_fixed" ? { board_price_id: input.boardPrice } : {}),
      },
      price_per_sack: priceAbove ?? undefined,
      over_contract_quantity: priceAbove === null ? undefined : input.above,
    };
  }
  return {};
}

const priceShape = {
  pricing: z.enum(PURCHASE_PRICINGS).nullable(),
  boardPrice: z.string().nullable(),
  boardPricePrice: z.number().nullable(),
  boardPriceSince: z.string().nullable(),
  boardPriceUnread: z.boolean().optional(),
  premium: z.custom<NumberFieldValue>(),
  price: z.custom<NumberFieldValue>().optional(),
  due: z.string().nullish(),
  contract: z.string().nullable(),
  contractPricing: z.custom<Pricing | null>(),
  contractPrice: z.number().nullable(),
  contractPremium: z.number().nullable(),
};

export function purchasePriceSchema(
  quantity: number,
  remainingOf: RemainingOf,
  missingBoardPrice?: string,
  purchasedOn?: string,
) {
  return z.object(priceShape).transform((values, context): PurchasePriceValues => {
    const price = {
      ...values,
      due: values.pricing === "spot" ? values.due : null,
      above: aboveContractOf(values, quantity, remainingOf(values.contract)),
    };
    const issues = priceIssues(price, missingBoardPrice);
    const dueIssue = dueDateIssue(price.due, purchasedOn, PURCHASE_MESSAGES.due);
    if (dueIssue) issues.push({ path: ["due"], message: dueIssue });
    for (const issue of issues) context.addIssue({ code: "custom", message: issue.message, path: issue.path, input: values });
    if (issues.length > 0) return z.NEVER;
    return priceBodyOf(price);
  });
}

const purchaseDate = dateSchema({ requiredMessage: PURCHASE_MESSAGES.date });

export type SentMoment = { purchased_on: string; purchased_at: string };

function sentMoment(
  typed: Pick<PurchaseFormInput, "date" | "time" | "boardPriceSince">,
  now: number,
  add: (path: string[], message: string) => void,
): SentMoment | null {
  const { date, time, at } = purchaseMomentOf(typed, now);
  if (at === "latest") {
    const since = typed.boardPriceSince ? Date.parse(typed.boardPriceSince) + 1 : 0;
    const instant = Math.max(now, since);
    return { purchased_on: brasiliaParts(new Date(instant)).date, purchased_at: instantMoment(instant) };
  }
  const day = purchaseDate.safeParse(date);
  const future = day.success && day.data > brasiliaParts(new Date(now)).date;
  if (!day.success) add(["date"], day.error.issues[0]?.message ?? DATE_MESSAGES.invalid);
  else if (future) add(["date"], PURCHASE_MESSAGES.future);
  if (time === "") add(["time"], PURCHASE_MESSAGES.time);
  else if (!isTime(time)) add(["time"], BOARD_PRICE_MESSAGES.time);
  else if (at !== null && at > now && !future) add(["time"], PURCHASE_MESSAGES.futureMoment);
  return at === null ? null : { purchased_on: date, purchased_at: brasiliaMoment(date, time) };
}

export function purchaseFormSchema(
  now: () => number,
  held: SentMoment | null = null,
  remainingOf: RemainingOf = () => null,
  availableOf: AvailableOf = () => null,
) {
  return z
    .object({
      ...priceShape,
      producer: z.string().nullable(),
      product: z.string().nullable(),
      harvest: z.string().nullable(),
      quantity: z.custom<NumberFieldValue>(),
      unit: z.enum(["sc", "kg"]),
      date: z.string().nullable(),
      time: z.string().nullable(),
      producerNote: z.enum(PRODUCER_NOTE_CHOICES).nullable(),
      noWithholdingConfirmed: z.boolean(),
      payment: z.enum(PURCHASE_PAYMENTS),
      installments: z.array(z.custom<InstallmentInput>()),
      withholdings: z.custom<WithholdingChoice[] | null>(),
      usualTaxes: z.array(z.custom<WithholdingChoice>()),
      withholdingReason: z.string(),
    })
    .transform((values, context): PurchaseFormValues => {
      let failed = false;
      const add = (path: (string | number)[], message: string) => {
        failed = true;
        context.addIssue({ code: "custom", message, path, input: values });
      };
      if (values.producer === null) add(["producer"], PURCHASE_MESSAGES.producer);
      if (values.product === null) add(["product"], PURCHASE_MESSAGES.product);
      if (values.harvest === null) add(["harvest"], PURCHASE_MESSAGES.harvest);
      const remaining = remainingOf(values.pricing === "contract" ? values.contract : null);
      const quantity = purchaseQuantityOf(values, availableOf(values), remaining);
      if (quantity === null) add(["quantity"], QUANTITY_MESSAGES.required);
      else if (isInvalidNumber(quantity)) add(["quantity"], quantity.invalid);
      else if (quantity <= 0) add(["quantity"], QUANTITY_MESSAGES.positive);
      const moment = held ?? sentMoment(values, now(), add);
      const price = {
        ...values,
        due: values.pricing === "spot" && values.payment === "single" ? values.due : null,
        above: aboveContractOf(values, quantity, remaining),
      };
      for (const issue of priceIssues(price, PURCHASE_MESSAGES.noBoardPrice)) {
        if (moment || issue.path[0] !== "boardPrice") add(issue.path, issue.message);
      }
      const dueIssue = dueDateIssue(price.due, moment?.purchased_on, PURCHASE_MESSAGES.due);
      if (dueIssue) add(["due"], dueIssue);
      const note = values.producerNote;
      if (note === null) add(["producerNote"], PRODUCER_NOTE_MESSAGES.required);
      if (note === "without" && !values.noWithholdingConfirmed) {
        add(["noWithholdingConfirmed"], PRODUCER_NOTE_MESSAGES.confirm);
      }
      const withholdings = note === "without" ? [] : (values.withholdings ?? null);
      if (withholdings && ratesReachWhole(withholdings)) add(["withholdings"], WITHHOLDING_MESSAGES.atOrAbove100);
      const leftOut = note !== "without" && withholdings !== null && leavesTaxOut(values.usualTaxes, withholdings);
      const reasonIssue = leftOut ? withholdingReasonIssue(values.withholdingReason, WITHHOLDING_MESSAGES.leftOut) : null;
      if (reasonIssue) add(["withholdingReason"], reasonIssue);
      const priced = values.pricing === "spot" || values.pricing === "contract";
      const split = priced && values.payment === "installments";
      if (split) {
        const gross = purchaseGrossOf(price, quantity);
        const expected = withholdingBreakdown(gross, withholdings ?? []).net;
        for (const issue of installmentIssues(values.installments, expected)) {
          add(["installments", ...issue.path], issue.message);
        }
      }
      if (failed || !moment || typeof quantity !== "number" || note === null) return z.NEVER;
      return {
        producer_id: values.producer ?? "",
        product_id: values.product ?? "",
        harvest_id: values.harvest === WITHOUT_HARVEST ? null : values.harvest,
        quantity,
        ...moment,
        ...priceBodyOf(price),
        producer_note: producerNoteOf(note),
        ...(withholdings ? { withholding_tax_ids: withholdings.map((choice) => choice.tax_id) } : {}),
        ...(leftOut ? { withholding_reason: values.withholdingReason.trim() } : {}),
        ...(split ? { installments: installmentValues(values.installments) } : {}),
      };
    });
}
