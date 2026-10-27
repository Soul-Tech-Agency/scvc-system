import { z } from "zod";

import { dateSchema, moneySchema, type NumberFieldValue } from "@/lib/form-schemas";

export const TRANSACTION_KINDS = ["entrada", "saida", "transferencia"] as const;
export type TransactionKind = (typeof TRANSACTION_KINDS)[number];

export const TRANSACTION_MESSAGES = {
  kind: "Escolha o tipo de lançamento.",
  account: "Escolha a conta.",
  origin: "Escolha a conta de origem.",
  destination: "Escolha a conta de destino.",
  sameAccount: "Escolha uma conta diferente da de origem.",
  amount: "Informe o valor.",
  date: "Informe a data.",
  description: "Informe a descrição.",
  category: "Escolha a categoria.",
};

export const TRANSFER_DESCRIPTION = "Transferência entre contas";

export type TransactionFormInput = {
  kind: TransactionKind | null;
  account: string | null;
  toAccount: string | null;
  amount: NumberFieldValue;
  date: string;
  description: string;
  category: string | null;
  planting: string | null;
};

type Common = { account: string; amount: number; date: string; description: string };

export type TransactionFormValues =
  | (Common & { kind: "entrada" | "saida"; category: string; planting: string | null })
  | (Common & { kind: "transferencia"; toAccount: string });

type Issue = [keyof TransactionFormInput, string];

const amountSchema = moneySchema({ requiredMessage: TRANSACTION_MESSAGES.amount });
const occurredOn = dateSchema({ requiredMessage: TRANSACTION_MESSAGES.date });

function firstMessage(error: z.ZodError | undefined, fallback: string): string {
  return error?.issues[0]?.message ?? fallback;
}

export const transactionFormSchema = z
  .object({
    kind: z.enum(TRANSACTION_KINDS).nullable(),
    account: z.string().nullable(),
    toAccount: z.string().nullable(),
    amount: z.custom<NumberFieldValue>(),
    date: z.string(),
    description: z.string(),
    category: z.string().nullable(),
    planting: z.string().nullable(),
  })
  .transform((values, context): TransactionFormValues => {
    const issues: Issue[] = [];
    const transfer = values.kind === "transferencia";
    if (values.kind === null) {
      issues.push(["kind", TRANSACTION_MESSAGES.kind]);
    } else {
      if (values.account === null) {
        issues.push(["account", transfer ? TRANSACTION_MESSAGES.origin : TRANSACTION_MESSAGES.account]);
      }
      if (transfer) {
        if (values.toAccount === null) issues.push(["toAccount", TRANSACTION_MESSAGES.destination]);
        else if (values.toAccount === values.account) {
          issues.push(["toAccount", TRANSACTION_MESSAGES.sameAccount]);
        }
      } else if (values.category === null) {
        issues.push(["category", TRANSACTION_MESSAGES.category]);
      }
    }
    const amount = amountSchema.safeParse(values.amount);
    if (!amount.success) issues.push(["amount", firstMessage(amount.error, TRANSACTION_MESSAGES.amount)]);
    const date = occurredOn.safeParse(values.date);
    if (!date.success) issues.push(["date", firstMessage(date.error, TRANSACTION_MESSAGES.date)]);
    const description = values.description.trim();
    if (description === "") issues.push(["description", TRANSACTION_MESSAGES.description]);
    for (const [path, message] of issues) {
      context.addIssue({ code: "custom", message, path: [path], input: values[path] });
    }
    if (
      issues.length > 0 ||
      values.kind === null ||
      values.account === null ||
      !amount.success ||
      !date.success
    ) {
      return z.NEVER;
    }
    const common: Common = {
      account: values.account,
      amount: amount.data,
      date: date.data,
      description,
    };
    if (values.kind === "transferencia") {
      return { ...common, kind: values.kind, toAccount: values.toAccount ?? "" };
    }
    return {
      ...common,
      kind: values.kind,
      category: values.category ?? "",
      planting: values.kind === "saida" ? values.planting : null,
    };
  });
