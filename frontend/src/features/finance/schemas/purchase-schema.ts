import { z } from "zod";

import {
  DATE_MESSAGES,
  QUANTITY_MESSAGES,
  dateSchema,
  isInvalidNumber,
  type NumberFieldValue,
} from "@/lib/form-schemas";

import type { RegisterPurchaseBody, UpdatePurchaseBody } from "../api/purchases";
import type { Pricing } from "../lib/contracts";
import { valueOf } from "../lib/grain-value";
import type { InstallmentInput } from "../lib/installments";
import {
  WITHHOLDING_MESSAGES,
  ratesReachWhole,
  withholdingBreakdown,
  type WithholdingChoice,
} from "../lib/withholdings";
import type { ContractQuantityUnit } from "./contract-schema";
import { installmentIssues, installmentValues } from "./installments-schema";

export const PURCHASE_MESSAGES = {
  producer: "Escolha o produtor.",
  product: "Escolha o produto.",
  harvest: "Escolha a safra ou marque Sem safra.",
  date: "Informe a data da compra.",
  future: "A data não pode ser no futuro.",
  pricing: "Escolha como a compra será precificada.",
  boardPrice: "Escolha a lousa.",
  premium: "Informe o adicional. Use R$ 0,00 se não houver.",
  contract: "Escolha o contrato.",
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
  premium: NumberFieldValue;
  contract: string | null;
  contractPricing: Pricing | null;
  contractPrice: number | null;
  contractPremium: number | null;
};

export type PurchaseFormInput = PurchasePriceInput & {
  producer: string | null;
  product: string | null;
  harvest: string | null;
  quantity: NumberFieldValue;
  unit: ContractQuantityUnit;
  date: string;
  payment: PurchasePayment;
  installments: InstallmentInput[];
  withholdings: WithholdingChoice[] | null;
};

export type PurchaseFormValues = RegisterPurchaseBody;

export type PurchasePriceValues = UpdatePurchaseBody;

export const EMPTY_PRICE: PurchasePriceInput = {
  pricing: null,
  boardPrice: null,
  boardPricePrice: null,
  premium: 0,
  contract: null,
  contractPricing: null,
  contractPrice: null,
  contractPremium: null,
};

export function pricePerSackOf(input: PurchasePriceInput): number | null {
  if (input.pricing === "spot") {
    return input.boardPricePrice !== null && typeof input.premium === "number"
      ? input.boardPricePrice + input.premium
      : null;
  }
  if (input.pricing === "contract") {
    if (input.contractPricing === "fixed") return input.contractPrice;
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

export function needsBoardPrice(input: Pick<PurchasePriceInput, "pricing" | "contractPricing">): boolean {
  return input.pricing === "spot" || (input.pricing === "contract" && input.contractPricing === "to_be_fixed");
}

type Issue = { path: (string | number)[]; message: string };

export function priceIssues(input: PurchasePriceInput): Issue[] {
  const issues: Issue[] = [];
  if (input.pricing === null) {
    issues.push({ path: ["pricing"], message: PURCHASE_MESSAGES.pricing });
    return issues;
  }
  if (input.pricing === "contract" && input.contract === null) {
    issues.push({ path: ["contract"], message: PURCHASE_MESSAGES.contract });
  }
  if (needsBoardPrice(input) && input.boardPrice === null) {
    issues.push({ path: ["boardPrice"], message: PURCHASE_MESSAGES.boardPrice });
  }
  if (input.pricing === "spot") {
    if (input.premium === null) issues.push({ path: ["premium"], message: PURCHASE_MESSAGES.premium });
    else if (isInvalidNumber(input.premium)) issues.push({ path: ["premium"], message: input.premium.invalid });
    else if (input.premium < 0) issues.push({ path: ["premium"], message: PURCHASE_MESSAGES.premium });
  }
  return issues;
}

export function priceBodyOf(input: PurchasePriceInput): UpdatePurchaseBody {
  if (input.pricing === "spot") {
    return {
      spot_price: {
        board_price_id: input.boardPrice,
        premium: typeof input.premium === "number" ? input.premium : 0,
      },
    };
  }
  if (input.pricing === "contract" && input.contract !== null) {
    return {
      contract: {
        contract_id: input.contract,
        ...(input.contractPricing === "to_be_fixed" ? { board_price_id: input.boardPrice } : {}),
      },
    };
  }
  return {};
}

const priceShape = {
  pricing: z.enum(PURCHASE_PRICINGS).nullable(),
  boardPrice: z.string().nullable(),
  boardPricePrice: z.number().nullable(),
  premium: z.custom<NumberFieldValue>(),
  contract: z.string().nullable(),
  contractPricing: z.custom<Pricing | null>(),
  contractPrice: z.number().nullable(),
  contractPremium: z.number().nullable(),
};

export const purchasePriceSchema = z.object(priceShape).transform((values, context): PurchasePriceValues => {
  const issues = priceIssues(values);
  for (const issue of issues) context.addIssue({ code: "custom", message: issue.message, path: issue.path, input: values });
  if (issues.length > 0) return z.NEVER;
  return priceBodyOf(values);
});

const purchaseDate = dateSchema({ requiredMessage: PURCHASE_MESSAGES.date });

export function purchaseFormSchema(today: string) {
  return z
    .object({
      ...priceShape,
      producer: z.string().nullable(),
      product: z.string().nullable(),
      harvest: z.string().nullable(),
      quantity: z.custom<NumberFieldValue>(),
      unit: z.enum(["sc", "kg"]),
      date: z.string(),
      payment: z.enum(PURCHASE_PAYMENTS),
      installments: z.array(z.custom<InstallmentInput>()),
      withholdings: z.custom<WithholdingChoice[] | null>(),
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
      const quantity = values.quantity;
      if (quantity === null) add(["quantity"], QUANTITY_MESSAGES.required);
      else if (isInvalidNumber(quantity)) add(["quantity"], quantity.invalid);
      else if (quantity <= 0) add(["quantity"], QUANTITY_MESSAGES.positive);
      const date = purchaseDate.safeParse(values.date);
      if (!date.success) add(["date"], date.error.issues[0]?.message ?? DATE_MESSAGES.invalid);
      else if (date.data > today) add(["date"], PURCHASE_MESSAGES.future);
      for (const issue of priceIssues(values)) add(issue.path, issue.message);
      const withholdings = values.withholdings ?? null;
      if (withholdings && ratesReachWhole(withholdings)) add(["withholdings"], WITHHOLDING_MESSAGES.atOrAbove100);
      const priced = values.pricing === "spot" || values.pricing === "contract";
      const split = priced && values.payment === "installments";
      if (split) {
        const gross = purchaseValueOf(values.quantity, pricePerSackOf(values));
        const expected = withholdingBreakdown(gross, withholdings ?? []).net;
        for (const issue of installmentIssues(values.installments, expected)) {
          add(["installments", ...issue.path], issue.message);
        }
      }
      if (failed || !date.success || typeof quantity !== "number") return z.NEVER;
      return {
        producer_id: values.producer ?? "",
        product_id: values.product ?? "",
        harvest_id: values.harvest === WITHOUT_HARVEST ? null : values.harvest,
        quantity,
        purchased_on: date.data,
        ...priceBodyOf(values),
        ...(withholdings ? { withholding_tax_ids: withholdings.map((choice) => choice.tax_id) } : {}),
        ...(split ? { installments: installmentValues(values.installments) } : {}),
      };
    });
}
