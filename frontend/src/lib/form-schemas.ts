import { z } from "zod";

import {
  contactKind,
  normalizeCep,
  normalizeDocument,
  onlyDigits,
  toApiContact,
  toApiPhone,
} from "@/lib/masks";
import {
  checkDocument,
  checkPhone,
  isCalendarDate,
  isValidCep,
} from "@/lib/validators";

export type InvalidNumber = { readonly invalid: string };

export type NumberFieldValue = number | null | InvalidNumber;

export function isInvalidNumber(value: unknown): value is InvalidNumber {
  return (
    typeof value === "object" &&
    value !== null &&
    "invalid" in value &&
    typeof value.invalid === "string"
  );
}

function isWholeNumberOrNull(value: unknown): value is number | null {
  return value === null || (typeof value === "number" && Number.isSafeInteger(value));
}

function isNumberFieldValue(value: unknown): value is NumberFieldValue {
  return isWholeNumberOrNull(value) || isInvalidNumber(value);
}

export const MONEY_MESSAGES = {
  required: "Informe um valor.",
  positive: "Informe um valor maior que zero.",
};

export const QUANTITY_MESSAGES = {
  required: "Informe a quantidade.",
  positive: "A quantidade deve ser maior que zero.",
};

export const DOCUMENT_MESSAGES = {
  required: "Informe um CPF ou CNPJ.",
  cpf: "CPF inválido. Confira os números.",
  cnpj: "CNPJ inválido. Confira os caracteres.",
  incomplete: "Documento incompleto. Um CPF tem 11 caracteres e um CNPJ tem 14.",
};

export const PHONE_MESSAGES = {
  required: "Informe o telefone com DDD.",
  invalid: "Confira o telefone. Exemplo: (14) 99999-9999.",
};

export const NAME_MAX_LENGTH = 200;

export const NAME_MESSAGES = {
  invalid: "O nome tem caracteres inválidos.",
  tooLong: "O nome deve ter no máximo 200 caracteres.",
};

export const EMAIL_MESSAGES = {
  required: "Informe seu e-mail.",
  invalid: "Confira o e-mail. Exemplo: nome@empresa.com.br.",
};

export const CONTACT_MESSAGES = {
  required: "Informe seu e-mail ou celular.",
  email: EMAIL_MESSAGES.invalid,
  phone: "Informe o celular com DDD. Exemplo: (14) 99999-9999.",
  phoneInvalid: "Confira o celular. Exemplo: (14) 99999-9999.",
};

export const CEP_MESSAGES = {
  required: "Informe o CEP.",
  invalid: "CEP inválido. Use 8 números.",
};

export const DATE_MESSAGES = {
  required: "Informe uma data.",
  invalid: "Data inválida. Use dd/mm/aaaa.",
};

type NumberOptions = {
  positive?: boolean;
  requiredMessage?: string;
};

type Messages = { required: string; positive: string };

function numberSchema<TInput extends NumberFieldValue>(
  isInput: (value: unknown) => value is TInput,
  messages: Messages,
  optional: boolean,
  options: NumberOptions,
) {
  const { positive = true, requiredMessage = messages.required } = options;
  return z
    .custom<TInput>(isInput, { error: requiredMessage })
    .transform((value: NumberFieldValue, context) => {
      if (value === null) {
        if (optional) return null;
        context.addIssue({ code: "custom", message: requiredMessage, input: value });
        return z.NEVER;
      }
      if (isInvalidNumber(value)) {
        context.addIssue({ code: "custom", message: value.invalid, input: value });
        return z.NEVER;
      }
      if (value < 0 || (positive && value === 0)) {
        context.addIssue({ code: "custom", message: messages.positive, input: value });
        return z.NEVER;
      }
      return value;
    });
}

export function moneySchema(options: NumberOptions = {}) {
  return numberSchema(isWholeNumberOrNull, MONEY_MESSAGES, false, options).pipe(z.number());
}

export function optionalMoneySchema(options: NumberOptions = {}) {
  return numberSchema(isWholeNumberOrNull, MONEY_MESSAGES, true, options).pipe(z.number().nullable());
}

export function quantitySchema(options: NumberOptions = {}) {
  return numberSchema(isNumberFieldValue, QUANTITY_MESSAGES, false, options).pipe(z.number());
}

export function optionalQuantitySchema(options: NumberOptions = {}) {
  return numberSchema(isNumberFieldValue, QUANTITY_MESSAGES, true, options).pipe(
    z.number().nullable(),
  );
}

type TextOptions = { requiredMessage?: string };

function textSchema(
  optional: boolean,
  requiredMessage: string,
  normalize: (value: string) => string,
  problem: (value: string) => string | null,
) {
  return z.string({ error: requiredMessage }).transform((raw, context) => {
    const value = normalize(raw);
    if (value === "") {
      if (optional) return null;
      context.addIssue({ code: "custom", message: requiredMessage, input: raw });
      return z.NEVER;
    }
    const message = problem(value);
    if (message) {
      context.addIssue({ code: "custom", message, input: raw });
      return z.NEVER;
    }
    return value;
  });
}

function documentProblem(value: string): string | null {
  const check = checkDocument(value);
  if (check === "invalid-cpf") return DOCUMENT_MESSAGES.cpf;
  if (check === "invalid-cnpj") return DOCUMENT_MESSAGES.cnpj;
  if (check === "incomplete") return DOCUMENT_MESSAGES.incomplete;
  return null;
}

export function documentSchema({ requiredMessage = DOCUMENT_MESSAGES.required }: TextOptions = {}) {
  return textSchema(false, requiredMessage, normalizeDocument, documentProblem).pipe(z.string());
}

export function optionalDocumentSchema({ requiredMessage = DOCUMENT_MESSAGES.required }: TextOptions = {}) {
  return textSchema(true, requiredMessage, normalizeDocument, documentProblem).pipe(
    z.string().nullable(),
  );
}

function phoneProblem(shortMessage: string) {
  return (value: string): string | null => {
    const check = checkPhone(value);
    if (check === "short") return shortMessage;
    if (check === "invalid") return PHONE_MESSAGES.invalid;
    return null;
  };
}

export function phoneSchema({ requiredMessage = PHONE_MESSAGES.required }: TextOptions = {}) {
  return textSchema(false, requiredMessage, toApiPhone, phoneProblem(requiredMessage)).pipe(
    z.string(),
  );
}

export function optionalPhoneSchema({ requiredMessage = PHONE_MESSAGES.required }: TextOptions = {}) {
  return textSchema(true, requiredMessage, toApiPhone, phoneProblem(requiredMessage)).pipe(
    z.string().nullable(),
  );
}

const CONTROL_CHARACTER = /[\u0000-\u001f\u007f]/;
const EMAIL = /^[^\s@]+@[^\s@]+$/;

function nameProblem(value: string): string | null {
  if (CONTROL_CHARACTER.test(value)) return NAME_MESSAGES.invalid;
  if ([...value].length > NAME_MAX_LENGTH) return NAME_MESSAGES.tooLong;
  return null;
}

export function nameSchema({ requiredMessage }: { requiredMessage: string }) {
  return textSchema(false, requiredMessage, (value) => value.trim(), nameProblem).pipe(
    z.string(),
  );
}

function emailProblem(value: string): string | null {
  return EMAIL.test(value) ? null : EMAIL_MESSAGES.invalid;
}

export function emailSchema({ requiredMessage = EMAIL_MESSAGES.required }: TextOptions = {}) {
  return textSchema(
    false,
    requiredMessage,
    (value) => value.trim().toLowerCase(),
    emailProblem,
  ).pipe(z.string());
}

function contactProblem(text: string): string | null {
  const kind = contactKind(text);
  if (kind === "email") return EMAIL.test(text.trim().toLowerCase()) ? null : CONTACT_MESSAGES.email;
  if (kind === "unknown") return CONTACT_MESSAGES.phoneInvalid;
  if (onlyDigits(text) === "") return CONTACT_MESSAGES.phone;
  const check = checkPhone(text);
  if (check === "empty" || check === "short") return CONTACT_MESSAGES.phone;
  if (check === "invalid") return CONTACT_MESSAGES.phoneInvalid;
  return null;
}

export function contactSchema({ requiredMessage = CONTACT_MESSAGES.required }: TextOptions = {}) {
  return z
    .string({ error: requiredMessage })
    .transform((raw, context) => {
      if (raw.trim() === "") {
        context.addIssue({ code: "custom", message: requiredMessage, input: raw });
        return z.NEVER;
      }
      const message = contactProblem(raw);
      if (message) {
        context.addIssue({ code: "custom", message, input: raw });
        return z.NEVER;
      }
      return toApiContact(raw);
    })
    .pipe(z.string());
}

function cepProblem(value: string): string | null {
  return isValidCep(value) ? null : CEP_MESSAGES.invalid;
}

export function cepSchema({ requiredMessage = CEP_MESSAGES.required }: TextOptions = {}) {
  return textSchema(false, requiredMessage, normalizeCep, cepProblem).pipe(z.string());
}

export function optionalCepSchema({ requiredMessage = CEP_MESSAGES.required }: TextOptions = {}) {
  return textSchema(true, requiredMessage, normalizeCep, cepProblem).pipe(
    z.string().nullable(),
  );
}

function dateProblem(value: string): string | null {
  return isCalendarDate(value) ? null : DATE_MESSAGES.invalid;
}

function trimmed(value: string): string {
  return value.trim();
}

export function dateSchema({ requiredMessage = DATE_MESSAGES.required }: TextOptions = {}) {
  return textSchema(false, requiredMessage, trimmed, dateProblem).pipe(z.string());
}

export function optionalDateSchema({ requiredMessage = DATE_MESSAGES.required }: TextOptions = {}) {
  return textSchema(true, requiredMessage, trimmed, dateProblem).pipe(
    z.string().nullable(),
  );
}
