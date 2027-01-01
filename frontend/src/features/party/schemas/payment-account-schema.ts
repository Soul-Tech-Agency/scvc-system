import { z } from "zod";

import {
  EMAIL_MESSAGES,
  documentSchema,
  emailSchema,
  nameSchema,
  phoneSchema,
} from "@/lib/form-schemas";
import {
  BANK_ACCOUNT_KINDS,
  PAYMENT_METHODS,
  PIX_KEY_TYPES,
  type BankAccountKind,
  type PaymentMethod,
  type PixKeyType,
} from "@/lib/payment-accounts";

export const NOTES_MAX_LENGTH = 10_000;

export const PAYMENT_ACCOUNT_MESSAGES = {
  method: "Escolha a forma de pagamento.",
  keyType: "Escolha o tipo da chave.",
  emailRequired: "Informe o e-mail.",
  emailInvalid: EMAIL_MESSAGES.invalid,
  randomRequired: "Informe a chave aleatória.",
  randomInvalid: "Confira a chave aleatória. Ela tem letras e números separados por hífens.",
  bankCode: "Informe o código do banco.",
  branch: "Informe a agência.",
  number: "Informe o número da conta, com o dígito.",
  accountKind: "Escolha o tipo de conta.",
  holderName: "Informe o nome do titular.",
  notesTooLong: "Use no máximo 10.000 caracteres.",
};

export const HOLDER_KINDS = ["partner", "other"] as const;
export type HolderKind = (typeof HOLDER_KINDS)[number];

const RANDOM_KEY = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/;

const emailKeySchema = emailSchema({ requiredMessage: PAYMENT_ACCOUNT_MESSAGES.emailRequired });
const documentKeySchema = documentSchema();
const phoneKeySchema = phoneSchema();
const holderNameSchema = nameSchema({ requiredMessage: PAYMENT_ACCOUNT_MESSAGES.holderName });
const holderDocumentSchema = documentSchema();

type Checked = { value: string } | { problem: string };

function checked(result: z.ZodSafeParseResult<string>): Checked {
  if (result.success) return { value: result.data };
  return { problem: result.error.issues[0]?.message ?? "" };
}

function randomKey(raw: string): Checked {
  const value = raw.trim().toLowerCase();
  if (value === "") return { problem: PAYMENT_ACCOUNT_MESSAGES.randomRequired };
  return RANDOM_KEY.test(value) ? { value } : { problem: PAYMENT_ACCOUNT_MESSAGES.randomInvalid };
}

export function checkPixKey(keyType: PixKeyType, raw: string): Checked {
  switch (keyType) {
    case "document":
      return checked(documentKeySchema.safeParse(raw));
    case "phone":
      return checked(phoneKeySchema.safeParse(raw));
    case "email":
      return checked(emailKeySchema.safeParse(raw));
    case "random":
      return randomKey(raw);
  }
}

function oneOf<T extends string>(values: readonly T[]) {
  return z.custom<T | "">(
    (value) =>
      value === "" || (typeof value === "string" && (values as readonly string[]).includes(value)),
  );
}

const fields = z.object({
  method: oneOf<PaymentMethod>(PAYMENT_METHODS),
  pix_key_type: oneOf<PixKeyType>(PIX_KEY_TYPES),
  pix_key: z.string(),
  bank_code: z.string(),
  branch: z.string(),
  number: z.string(),
  account_kind: oneOf<BankAccountKind>(BANK_ACCOUNT_KINDS),
  holder_kind: z.enum(HOLDER_KINDS),
  holder_name: z.string(),
  holder_document: z.string(),
  notes: z.string(),
  primary: z.boolean(),
});

export type PaymentAccountInput = z.input<typeof fields>;

export type PaymentAccountValues = {
  method: PaymentMethod;
  pix: { key_type: PixKeyType; key: string } | null;
  bank_account: { bank_code: string; branch: string; number: string; kind: BankAccountKind } | null;
  holder: { name: string; document: string } | null;
  notes: string | null;
  primary: boolean;
};

export const EMPTY_PAYMENT_ACCOUNT: PaymentAccountInput = {
  method: "",
  pix_key_type: "",
  pix_key: "",
  bank_code: "",
  branch: "",
  number: "",
  account_kind: "",
  holder_kind: "partner",
  holder_name: "",
  holder_document: "",
  notes: "",
  primary: false,
};

type Issue = { path: keyof PaymentAccountInput; message: string };

function issuesOf(values: PaymentAccountInput): Issue[] {
  const issues: Issue[] = [];
  const add = (path: Issue["path"], message: string) => issues.push({ path, message });
  if (values.method === "") add("method", PAYMENT_ACCOUNT_MESSAGES.method);
  if (values.method === "pix") {
    if (values.pix_key_type === "") {
      add("pix_key_type", PAYMENT_ACCOUNT_MESSAGES.keyType);
    } else {
      const key = checkPixKey(values.pix_key_type, values.pix_key);
      if ("problem" in key) add("pix_key", key.problem);
    }
  }
  if (values.method === "bank_account") {
    if (values.bank_code.trim() === "") add("bank_code", PAYMENT_ACCOUNT_MESSAGES.bankCode);
    if (values.branch.trim() === "") add("branch", PAYMENT_ACCOUNT_MESSAGES.branch);
    if (values.number.trim() === "") add("number", PAYMENT_ACCOUNT_MESSAGES.number);
    if (values.account_kind === "") add("account_kind", PAYMENT_ACCOUNT_MESSAGES.accountKind);
  }
  if (values.holder_kind === "other") {
    const name = checked(holderNameSchema.safeParse(values.holder_name));
    if ("problem" in name) add("holder_name", name.problem);
    const document = checked(holderDocumentSchema.safeParse(values.holder_document));
    if ("problem" in document) add("holder_document", document.problem);
  }
  if ([...values.notes.trim()].length > NOTES_MAX_LENGTH) {
    add("notes", PAYMENT_ACCOUNT_MESSAGES.notesTooLong);
  }
  return issues;
}

function pixOf(values: PaymentAccountInput): PaymentAccountValues["pix"] {
  if (values.method !== "pix" || values.pix_key_type === "") return null;
  const key = checkPixKey(values.pix_key_type, values.pix_key);
  return "value" in key ? { key_type: values.pix_key_type, key: key.value } : null;
}

function bankAccountOf(values: PaymentAccountInput): PaymentAccountValues["bank_account"] {
  if (values.method !== "bank_account" || values.account_kind === "") return null;
  return {
    bank_code: values.bank_code.trim(),
    branch: values.branch.trim(),
    number: values.number.trim(),
    kind: values.account_kind,
  };
}

function holderOf(values: PaymentAccountInput): PaymentAccountValues["holder"] {
  if (values.holder_kind !== "other") return null;
  const name = checked(holderNameSchema.safeParse(values.holder_name));
  const document = checked(holderDocumentSchema.safeParse(values.holder_document));
  if (!("value" in name) || !("value" in document)) return null;
  return { name: name.value, document: document.value };
}

export const paymentAccountSchema = fields
  .superRefine((values, context) => {
    for (const issue of issuesOf(values)) {
      context.addIssue({ code: "custom", path: [issue.path], message: issue.message });
    }
  })
  .transform((values, context): PaymentAccountValues => {
    if (values.method === "") {
      context.addIssue({ code: "custom", path: ["method"], message: PAYMENT_ACCOUNT_MESSAGES.method });
      return z.NEVER;
    }
    const notes = values.notes.trim();
    return {
      method: values.method,
      pix: pixOf(values),
      bank_account: bankAccountOf(values),
      holder: holderOf(values),
      notes: notes === "" ? null : notes,
      primary: values.primary,
    };
  });
