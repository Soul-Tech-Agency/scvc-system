import { z } from "zod";

import {
  dateSchema,
  moneySchema,
  nameSchema,
  type NumberFieldValue,
} from "@/lib/form-schemas";
import { formatCalendarDate } from "@/lib/formatters";

import { ACCOUNT_KINDS, type AccountKind } from "../lib/labels";

export const ACCOUNT_MESSAGES = {
  kind: "Escolha o tipo.",
  name: "Informe o nome da conta.",
  bankCode: "Informe o código do banco.",
  branch: "Informe a agência.",
  number: "Informe o número da conta.",
  openingBalance: "Informe o saldo inicial. Use R$ 0,00 se a conta começa zerada.",
  openingOn: "Informe a data do saldo inicial.",
  afterFirst: (date: string) =>
    `A data de abertura não pode ficar depois do primeiro lançamento (${formatCalendarDate(date)}).`,
};

const accountName = nameSchema({ requiredMessage: ACCOUNT_MESSAGES.name });
const openingBalance = moneySchema({
  positive: false,
  requiredMessage: ACCOUNT_MESSAGES.openingBalance,
});
const openingOn = dateSchema({ requiredMessage: ACCOUNT_MESSAGES.openingOn });

export type AccountFormInput = {
  kind: AccountKind | null;
  name: string;
  bank_code: string;
  branch: string;
  number: string;
  opening_balance: NumberFieldValue;
  negative: boolean;
  opening_on: string;
};

export type BankValues = { bank_code: string; branch: string; number: string };

export type AccountFormValues = {
  kind: AccountKind;
  name: string;
  bank: BankValues | null;
  opening_balance: number;
  opening_on: string;
};

type Issue = [keyof AccountFormInput, string];

function firstMessage(result: { success: boolean; error?: z.ZodError }, fallback: string): string {
  return result.error?.issues[0]?.message ?? fallback;
}

export const accountFormSchema = accountFormSchemaFor(null);

export function accountFormSchemaFor(latestOpeningOn: string | null) {
  return z
  .object({
    kind: z.enum(ACCOUNT_KINDS).nullable(),
    name: z.string(),
    bank_code: z.string(),
    branch: z.string(),
    number: z.string(),
    opening_balance: z.custom<NumberFieldValue>(),
    negative: z.boolean(),
    opening_on: z.string(),
  })
  .transform((values, context): AccountFormValues => {
    const issues: Issue[] = [];
    if (values.kind === null) issues.push(["kind", ACCOUNT_MESSAGES.kind]);
    const name = accountName.safeParse(values.name);
    if (!name.success) issues.push(["name", firstMessage(name, ACCOUNT_MESSAGES.name)]);
    const bank: BankValues = {
      bank_code: values.bank_code.trim(),
      branch: values.branch.trim(),
      number: values.number.trim(),
    };
    if (values.kind === "bank") {
      if (bank.bank_code === "") issues.push(["bank_code", ACCOUNT_MESSAGES.bankCode]);
      if (bank.branch === "") issues.push(["branch", ACCOUNT_MESSAGES.branch]);
      if (bank.number === "") issues.push(["number", ACCOUNT_MESSAGES.number]);
    }
    const balance = openingBalance.safeParse(values.opening_balance);
    if (!balance.success) {
      issues.push(["opening_balance", firstMessage(balance, ACCOUNT_MESSAGES.openingBalance)]);
    }
    const date = openingOn.safeParse(values.opening_on);
    if (!date.success) issues.push(["opening_on", firstMessage(date, ACCOUNT_MESSAGES.openingOn)]);
    else if (latestOpeningOn !== null && date.data > latestOpeningOn) {
      issues.push(["opening_on", ACCOUNT_MESSAGES.afterFirst(latestOpeningOn)]);
    }
    for (const [path, message] of issues) {
      context.addIssue({ code: "custom", message, path: [path], input: values[path] });
    }
    if (issues.length > 0 || values.kind === null || !name.success || !balance.success || !date.success) {
      return z.NEVER;
    }
    const cents = balance.data;
    return {
      kind: values.kind,
      name: name.data,
      bank: values.kind === "bank" ? bank : null,
      opening_balance: values.negative && cents !== 0 ? -cents : cents,
      opening_on: date.data,
    };
  });
}
