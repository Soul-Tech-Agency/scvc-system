import { z } from "zod";

import {
  ACCESS_KEY_MESSAGES,
  NCM_MESSAGES,
  accessKeyMessage,
  ncmMessage,
  normalizeAccessKey,
  normalizeNcm,
} from "@/lib/fiscal-formats";
import { MONEY_CAP_CENTS, MONEY_TOO_LARGE_MESSAGE } from "@/lib/money";
import { MONTH_MESSAGES, isYearMonth } from "@/lib/month";
import {
  PERCENT_MESSAGES,
  isRateInRange,
  rateFromHundredths,
  rateHundredths,
} from "@/lib/percent";

import {
  contactKind,
  normalizeCep,
  normalizeDocument,
  onlyDigits,
  toApiContact,
  toApiPhone,
} from "@/lib/masks";
import { AREA_MESSAGES, DECIMAL_QUANTITY_MESSAGES } from "@/lib/units";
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
  tooLarge: MONEY_TOO_LARGE_MESSAGE,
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
  return numberSchema(isNumberFieldValue, MONEY_MESSAGES, false, options).pipe(
    z.number().max(MONEY_CAP_CENTS, { error: MONEY_TOO_LARGE_MESSAGE }),
  );
}

export function optionalMoneySchema(options: NumberOptions = {}) {
  return numberSchema(isNumberFieldValue, MONEY_MESSAGES, true, options).pipe(
    z.number().max(MONEY_CAP_CENTS, { error: MONEY_TOO_LARGE_MESSAGE }).nullable(),
  );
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

export type PercentFieldValue = string | null | InvalidNumber;

export function isPercentFieldValue(value: unknown): value is PercentFieldValue {
  return value === null || typeof value === "string" || isInvalidNumber(value);
}

export function percentSchema({ requiredMessage = PERCENT_MESSAGES.required }: TextOptions = {}) {
  return z
    .custom<PercentFieldValue>(isPercentFieldValue, { error: requiredMessage })
    .transform((value: PercentFieldValue, context): string => {
      if (value === null) {
        context.addIssue({ code: "custom", message: requiredMessage, input: value });
        return z.NEVER;
      }
      if (isInvalidNumber(value)) {
        context.addIssue({ code: "custom", message: value.invalid, input: value });
        return z.NEVER;
      }
      const hundredths = rateHundredths(value);
      if (hundredths === null || !isRateInRange(hundredths)) {
        context.addIssue({ code: "custom", message: PERCENT_MESSAGES.range, input: value });
        return z.NEVER;
      }
      return rateFromHundredths(hundredths);
    })
    .pipe(z.string());
}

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

export const ADDRESS_MESSAGES = {
  zip: CEP_MESSAGES.required,
  zipInvalid: CEP_MESSAGES.invalid,
  street: "Informe a rua.",
  number: "Informe o número. Use S/N se não houver.",
  district: "Informe o bairro.",
  state: "Escolha a UF.",
  city: "Informe o município.",
  cityChoice: "Escolha o município.",
  cityCode: "Informe o código IBGE do município.",
  cityCodeInvalid: "Código IBGE inválido. Use 7 números.",
};

export type AddressFormValues = {
  zip: string;
  street: string;
  number: string;
  complement: string;
  district: string;
  state: string;
  city: string;
  city_code: string;
};

export type AddressValue = {
  zip: string;
  street: string;
  number: string;
  complement: string | null;
  district: string;
  state: string;
  city: string;
  city_code: string;
};

export const EMPTY_ADDRESS: AddressFormValues = {
  zip: "",
  street: "",
  number: "",
  complement: "",
  district: "",
  state: "",
  city: "",
  city_code: "",
};

const CITY_CODE = /^\d{7}$/;

export function addressFormValues(address: AddressValue | null | undefined): AddressFormValues {
  if (!address) return EMPTY_ADDRESS;
  return { ...address, complement: address.complement ?? "" };
}

function addressValue(raw: AddressFormValues): AddressValue {
  return {
    zip: normalizeCep(raw.zip),
    street: raw.street.trim(),
    number: raw.number.trim(),
    complement: raw.complement.trim() || null,
    district: raw.district.trim(),
    state: raw.state,
    city: raw.city.trim(),
    city_code: raw.city_code.trim(),
  };
}

function addressIssues(value: AddressValue): [keyof AddressFormValues, string][] {
  const issues: [keyof AddressFormValues, string][] = [];
  if (value.zip === "") issues.push(["zip", ADDRESS_MESSAGES.zip]);
  else if (!isValidCep(value.zip)) issues.push(["zip", ADDRESS_MESSAGES.zipInvalid]);
  if (value.street === "") issues.push(["street", ADDRESS_MESSAGES.street]);
  if (value.number === "") issues.push(["number", ADDRESS_MESSAGES.number]);
  if (value.district === "") issues.push(["district", ADDRESS_MESSAGES.district]);
  if (value.state === "") issues.push(["state", ADDRESS_MESSAGES.state]);
  if (value.city === "") issues.push(["city", ADDRESS_MESSAGES.city]);
  if (value.city_code === "") issues.push(["city_code", ADDRESS_MESSAGES.cityCode]);
  else if (!CITY_CODE.test(value.city_code)) {
    issues.push(["city_code", ADDRESS_MESSAGES.cityCodeInvalid]);
  }
  return issues;
}

const addressInput = z.object({
  zip: z.string(),
  street: z.string(),
  number: z.string(),
  complement: z.string(),
  district: z.string(),
  state: z.string(),
  city: z.string(),
  city_code: z.string(),
});

function addressTransform(optional: boolean) {
  return (raw: AddressFormValues, context: z.RefinementCtx): AddressValue | null => {
    const value = addressValue(raw);
    const filled = Object.values(value).some((each) => each !== null && each !== "");
    if (!filled && optional) return null;
    const issues = addressIssues(value);
    for (const [field, message] of issues) {
      context.addIssue({ code: "custom", message, path: [field], input: raw[field] });
    }
    return issues.length > 0 ? z.NEVER : value;
  };
}

export function addressSchema() {
  return addressInput.transform(addressTransform(false)).pipe(z.custom<AddressValue>());
}

export function optionalAddressSchema() {
  return addressInput.transform(addressTransform(true)).pipe(z.custom<AddressValue | null>());
}

export function dateSchema({ requiredMessage = DATE_MESSAGES.required }: TextOptions = {}) {
  return textSchema(false, requiredMessage, trimmed, dateProblem).pipe(z.string());
}

export function optionalDateSchema({ requiredMessage = DATE_MESSAGES.required }: TextOptions = {}) {
  return textSchema(true, requiredMessage, trimmed, dateProblem).pipe(
    z.string().nullable(),
  );
}

export function ncmSchema({ requiredMessage = NCM_MESSAGES.required }: TextOptions = {}) {
  return textSchema(false, requiredMessage, normalizeNcm, ncmMessage).pipe(z.string());
}

export function optionalNcmSchema({ requiredMessage = NCM_MESSAGES.required }: TextOptions = {}) {
  return textSchema(true, requiredMessage, normalizeNcm, ncmMessage).pipe(z.string().nullable());
}

export function accessKeySchema({ requiredMessage = ACCESS_KEY_MESSAGES.required }: TextOptions = {}) {
  return textSchema(false, requiredMessage, normalizeAccessKey, accessKeyMessage).pipe(z.string());
}

export function optionalAccessKeySchema({
  requiredMessage = ACCESS_KEY_MESSAGES.required,
}: TextOptions = {}) {
  return textSchema(true, requiredMessage, normalizeAccessKey, accessKeyMessage).pipe(
    z.string().nullable(),
  );
}

export type FileFieldValue = File | null | InvalidNumber;

function isFileFieldValue(value: unknown): value is FileFieldValue {
  return value === null || value instanceof File || isInvalidNumber(value);
}

function fileFieldSchema(optional: boolean, requiredMessage: string) {
  return z
    .custom<FileFieldValue>(isFileFieldValue, { error: requiredMessage })
    .transform((value: FileFieldValue, context) => {
      if (isInvalidNumber(value)) {
        context.addIssue({ code: "custom", message: value.invalid, input: value });
        return z.NEVER;
      }
      if (value === null && !optional) {
        context.addIssue({ code: "custom", message: requiredMessage, input: value });
        return z.NEVER;
      }
      return value;
    });
}

export function fileSchema({ requiredMessage }: { requiredMessage: string }) {
  return fileFieldSchema(false, requiredMessage).pipe(z.instanceof(File));
}

export function optionalFileSchema() {
  return fileFieldSchema(true, "").pipe(z.instanceof(File).nullable());
}

function monthProblem(value: string): string | null {
  return isYearMonth(value) ? null : MONTH_MESSAGES.invalid;
}

export function monthSchema({ requiredMessage = MONTH_MESSAGES.required }: TextOptions = {}) {
  return textSchema(false, requiredMessage, trimmed, monthProblem).pipe(z.string());
}

export function optionalMonthSchema({ requiredMessage = MONTH_MESSAGES.required }: TextOptions = {}) {
  return textSchema(true, requiredMessage, trimmed, monthProblem).pipe(z.string().nullable());
}

export function areaSchema(options: NumberOptions = {}) {
  return numberSchema(isNumberFieldValue, AREA_MESSAGES, false, options).pipe(z.number());
}

export function optionalAreaSchema(options: NumberOptions = {}) {
  return numberSchema(isNumberFieldValue, AREA_MESSAGES, true, options).pipe(z.number().nullable());
}

export type DecimalFieldValue = string | null | InvalidNumber;

export function isDecimalFieldValue(value: unknown): value is DecimalFieldValue {
  return value === null || typeof value === "string" || isInvalidNumber(value);
}

function decimalFieldSchema(optional: boolean, requiredMessage: string) {
  return z
    .custom<DecimalFieldValue>(isDecimalFieldValue, { error: requiredMessage })
    .transform((value: DecimalFieldValue, context) => {
      if (isInvalidNumber(value)) {
        context.addIssue({ code: "custom", message: value.invalid, input: value });
        return z.NEVER;
      }
      if (value === null || value === "") {
        if (optional) return null;
        context.addIssue({ code: "custom", message: requiredMessage, input: value });
        return z.NEVER;
      }
      return value;
    });
}

export function decimalSchema({ requiredMessage }: { requiredMessage: string }) {
  return decimalFieldSchema(false, requiredMessage).pipe(z.string());
}

export function optionalDecimalSchema() {
  return decimalFieldSchema(true, "").pipe(z.string().nullable());
}

export type DecimalQuantityValue = {
  quantity: DecimalFieldValue;
  unit: string | null;
};

export function isDecimalQuantityValue(value: unknown): value is DecimalQuantityValue {
  return (
    typeof value === "object" &&
    value !== null &&
    "quantity" in value &&
    "unit" in value &&
    isDecimalFieldValue(value.quantity) &&
    (value.unit === null || typeof value.unit === "string")
  );
}

export function decimalQuantitySchema() {
  return z
    .custom<DecimalQuantityValue>(isDecimalQuantityValue, {
      error: DECIMAL_QUANTITY_MESSAGES.required,
    })
    .transform((value: DecimalQuantityValue, context) => {
      const { quantity, unit } = value;
      if (isInvalidNumber(quantity)) {
        context.addIssue({ code: "custom", message: quantity.invalid, input: value, path: ["quantity"] });
        return z.NEVER;
      }
      if (quantity === null || quantity === "" || !/[1-9]/.test(quantity)) {
        context.addIssue({
          code: "custom",
          message: DECIMAL_QUANTITY_MESSAGES.required,
          input: value,
          path: ["quantity"],
        });
        return z.NEVER;
      }
      if (unit === null || unit === "") {
        context.addIssue({ code: "custom", message: DECIMAL_QUANTITY_MESSAGES.unit, input: value, path: ["unit"] });
        return z.NEVER;
      }
      return { quantity, unit };
    });
}
