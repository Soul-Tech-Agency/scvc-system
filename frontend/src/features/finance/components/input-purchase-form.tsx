"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useQueries, useQuery, useQueryClient } from "@tanstack/react-query";
import { CircleAlert, Plus, TriangleAlert } from "lucide-react";
import Link from "next/link";
import { useRouter } from "next/navigation";
import {
  memo,
  useCallback,
  useEffect,
  useId,
  useMemo,
  useRef,
  useState,
  type FocusEvent,
  type MouseEvent,
  type ReactNode,
} from "react";
import { useFieldArray, useForm, useFormState, useWatch, type UseFormReturn } from "react-hook-form";

import { DateInput } from "@/components/shared/date-input";
import { EarlierRecordActions } from "@/components/shared/earlier-record-actions";
import { ErrorAlert } from "@/components/shared/error-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { Form } from "@/components/shared/form";
import { FormActions } from "@/components/shared/form-actions";
import { FieldErrorMessage, FieldLabelText, FormField } from "@/components/shared/form-field";
import { Money } from "@/components/shared/formatted-values";
import { LabeledValue, LabeledValueList } from "@/components/shared/labeled-value";
import { LoadingState } from "@/components/shared/loading-state";
import { MoneyInput } from "@/components/shared/money-input";
import { useNegativeBalanceConfirm } from "@/components/shared/negative-balance-confirm";
import { NumberTextInput } from "@/components/shared/number-text-input";
import { WarningNote } from "@/components/shared/warning-note";
import { PageBreadcrumb } from "@/components/shared/page-breadcrumb";
import { PageHeader } from "@/components/shared/page-header";
import { PARTNERS_NO_PERMISSION, PartnerCombobox } from "@/components/shared/partner-combobox";
import { PRODUCTS_NO_PERMISSION, ProductCombobox } from "@/components/shared/product-combobox";
import { QuantityInput } from "@/components/shared/quantity-input";
import { REPEATED_BILL, isRepeatedBill } from "@/components/shared/repeated-bill";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Field, FieldLabel, FieldLegend, FieldSet } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { useActiveCompany, useCan } from "@/lib/account/active-company-context";
import { getActiveCompanyId } from "@/lib/active-company";
import { ApiError, errorMessage, isApiError } from "@/lib/api/api-error";
import {
  ALREADY_SAVED_MESSAGE,
  REGISTER_KEY_ERRORS,
  isFirstAnswerLost,
  isLostAnswer,
  mayHaveBeenSaved,
  useRegisterKey,
} from "@/lib/api/register-key";
import {
  REQUEST_REFUSALS,
  rereadIfChanged,
  SEE_REQUEST,
  launchedHref,
  overApprovalText,
  supplierHint,
  type ExpensePreset,
} from "@/lib/expense-preset";
import { formatCalendarDate, formatMoney } from "@/lib/formatters";
import type { ApiErrorOptions } from "@/lib/form-errors";
import { LONG_TOAST_DURATION, notify } from "@/lib/notify";
import { todayInBrasilia } from "@/lib/period";
import { invoiceKeys } from "@/lib/records/invoices";
import { partnerKeys } from "@/lib/records/partners";
import { productKeys, productQueryOptions } from "@/lib/records/products";
import { formatQuantity, parseQuantity, productUnitSymbol, quantityDecimalsMessage, type QuantityUnit } from "@/lib/units";
import { useFocusAfterSubmit } from "@/lib/use-focus-after-submit";
import { useMediaQuery } from "@/lib/use-media-query";
import { useRegisterOutcome } from "@/lib/use-register-outcome";
import { cn } from "@/lib/utils";
import { isCalendarDate } from "@/lib/validators";

import { payableFrom, useAccounts } from "../api/accounts";
import {
  REGISTER_INPUT_PURCHASE_PATH,
  useRegisterInputPurchase,
  type InputPurchaseDraft,
} from "../api/input-purchases";
import { cardKeys, categoryKeys, financeAccountKeys, financeSettingsKeys } from "../api/keys";
import { areInputReceiptsActive, useFinanceSettings } from "../api/settings";
import { CARD_TEXTS, paidOnCreditText } from "../lib/card-texts";
import { invoicePath } from "../documents/lib/paths";
import { CREDIT_CARDS_OFFERED } from "../lib/credit-cards";
import {
  NOTE_HAS_TICKET,
  NOTE_SALE_HAS_PURCHASE,
  notConvertedText,
  notedItemText,
  notedQuantity,
  suppliesDifferenceText,
} from "../lib/input-purchase-from-note";
import { ACCOUNTS_NO_PERMISSION, CATEGORIES_NO_PERMISSION } from "../lib/labels";
import { OPERATION_PATHS, inputPurchaseFromNotePath, inputPurchasePath } from "../lib/paths";
import { NOTE_IN_USE_CODES, lateNoteText, noteProducerText } from "../lib/purchase-from-note";
import { rowBlur } from "../lib/row-blur";
import { wholePackages } from "../lib/seed-packages";
import { unitCost } from "../lib/unit-cost";
import { useFocusOnSubmit } from "../lib/use-focus-on-submit";
import { paidWithOf, useClearGoneCard, usePayingCards, useSentPayment, type PayingCards } from "../lib/use-paid-with";
import { usePoliteText } from "../lib/use-polite-text";
import { PERIOD_CLOSED, errorMonth } from "../period-close/lib/errors";
import {
  INPUT_PURCHASE_MESSAGES,
  inputPurchaseFormSchema,
  itemsTotal,
  supplierTotal,
  type InputPurchaseFormInput,
  type InputPurchaseFormValues,
  type InputPurchaseItemInput,
  type Arrival,
} from "../schemas/input-purchase-schema";
import { AccountSelect } from "./account-select";
import { CardInstallmentsField } from "./card-installments-field";
import { CategorySelect } from "./category-select";
import { InfoNotice } from "./detail-parts";
import { ExpenseChangeAlert, installmentsAfter } from "./expense-change-alert";
import { InstallmentsField } from "./installments-field";
import { NoteIssuerLine, RefusedNoteLinks, SuppliesNoteNotice } from "./purchase-note-notices";
import { repeatedSuppliesContent } from "./repeated-supplies";
import { RadioField } from "@/components/shared/radio-field";

export const INPUT_PURCHASE_FORM_TEXTS = {
  title: "Registrar compra de insumos",
  breadcrumb: "Registrar compra",
  submit: "Registrar compra de insumos",
  another: "Registrar e adicionar outra",
  done: "Compra de insumos registrada.",
  cleared: "Formulário limpo.",
  items: "Itens",
  add: "Adicionar item",
  costHelp: "O valor de toda a quantidade, não o preço de uma unidade.",
  perPackage: "por embalagem",
  quantityCleared: "Quantidade apagada. Digite de novo.",
  grain: "É grão: use a compra de grão.",
  grainHint: "Use a compra de grão.",
  expenseHint: "Escolha uma categoria de despesa.",
  freight: "Frete",
  freightHelp: "O frete entra no custo dos produtos, dividido pelo valor de cada um. Depois de registrada a compra, ele não muda.",
  carrierAsk: "Para frete de transportadora, peça a um dono “Fretes: Criar”.",
  noFreight: "Sem frete",
  noteFreight: "Na mesma nota",
  carrierFreight: "De uma transportadora",
  carrierHelp: "A transportadora ganha uma conta a pagar própria, separada da conta do fornecedor.",
  payment: "Como foi pago",
  toPay: "A pagar",
  paid: "Já foi pago",
  arrival: "O insumo já chegou?",
  enteredStock:
    "Esta compra entrou no estoque agora. Se o insumo ainda não chegou, estorne a compra e registre de novo depois.",
  see: "Ver compra",
  arrivalUnread: "Não foi possível conferir se a compra pode ser registrada antes de o insumo chegar.",
};

const ARRIVAL_OPTIONS: { value: Arrival; label: string; description: string }[] = [
  {
    value: "arrived",
    label: "Já chegou",
    description:
      "Tudo o que está na compra entra no estoque agora, com a data da compra. Se chegou em outro dia, em partes ou com diferença, escolha “Ainda não chegou” e use “Receber”.",
  },
  {
    value: "waiting",
    label: "Ainda não chegou",
    description:
      "A conta a pagar é criada agora. O estoque só aumenta quando a chegada for registrada em “Receber”.",
  },
];

const EMPTY_ITEM: InputPurchaseItemInput = {
  product: null,
  unit: null,
  packageGrams: null,
  quantity: null,
  fromPackages: false,
  cost: null,
};

const SUPPLIER_TOTAL_FIELDS = ["items", "freight", "freightValue"] as const;

const API_ERRORS: ApiErrorOptions<InputPurchaseFormInput> = {
  codes: {
    category_kind_mismatch: "category",
    card_account_changed: "paidAccount",
    card_has_bills: "paidAccount",
    card_before_start: "paidOn",
    product_is_grain: "none",
    purchase_request_not_bought: "none",
    purchase_request_has_expense: "none",
    installments_total_mismatch: "none",
    input_receipt_unavailable: "alert",
    not_found: "alert",
    forbidden: "alert",
    conflict: "toast",
    ...REGISTER_KEY_ERRORS,
  },
  fields: {
    supplier_id: "supplier",
    purchased_on: "date",
    invoice_number: "invoice",
    category_id: "category",
    "freight.value": "freightValue",
    "freight.carrier_id": "freightCarrier",
    "freight.due_on": "freightDueOn",
    awaits_delivery: "arrival",
    "paid_from.account_id": "paidAccount",
    "paid_from.settled_on": "paidOn",
    "paid_from.card_id": "paidAccount",
    "paid_from.installments": "cardInstallments",
    paid_from: "paidAccount",
  },
};

const NOTE_API_ERRORS: ApiErrorOptions<InputPurchaseFormInput> = {
  codes: {
    ...API_ERRORS.codes,
    ...Object.fromEntries(NOTE_IN_USE_CODES.map((code) => [code, "alert"] as const)),
    [NOTE_HAS_TICKET]: "alert",
    [NOTE_SALE_HAS_PURCHASE]: "alert",
    fiscal_note_is_entry: "alert",
    [PERIOD_CLOSED]: "alert",
    [REPEATED_BILL]: "none",
  },
  fields: { ...API_ERRORS.fields, invoice_number: undefined },
};

function closedMonthOfDate(error: unknown, date: string): ApiError | null {
  if (!isApiError(error) || errorMonth(error, PERIOD_CLOSED) !== date.slice(0, 7)) return null;
  return new ApiError({ status: 422, code: "invalid", message: error.message, field: "purchased_on" });
}

export function titleDescriptionPreview(date: string, invoice: string): string | null {
  if (!isCalendarDate(date)) return null;
  const nota = invoice.trim() ? ` (NF ${invoice.trim()})` : "";
  return `A conta a pagar será descrita como “Compra de insumos${nota} em ${formatCalendarDate(date)}”.`;
}

export function supplierSentence(total: number): string {
  return `A pagar ao fornecedor, com o frete: ${formatMoney(total)}.`;
}

export function paidSentence(total: number, accountName: string, date: string): string {
  return `A conta a pagar nasce já paga: sai ${formatMoney(total)} da conta ${accountName} em ${formatCalendarDate(date)}.`;
}

function defaultsOf(today: string, keep?: { date: string; category: string | null }): InputPurchaseFormInput {
  const date = keep?.date ?? today;
  return {
    supplier: null,
    date,
    invoice: "",
    category: keep?.category ?? null,
    arrival: null,
    items: [EMPTY_ITEM],
    freight: "none",
    freightValue: null,
    freightCarrier: null,
    freightDueOn: "",
    payment: "installments",
    installments: [{ due_on: date, amount: null }],
    paidAccount: null,
    paidOn: date,
    cardInstallments: "1",
  };
}

export type OpeningNote = { draft: InputPurchaseDraft; newPartner: string | null };

function noteDefaults({ draft, newPartner }: OpeningNote, today: string): InputPurchaseFormInput {
  const { note, supplier, items, installments } = draft;
  const defaults = defaultsOf(today, { date: note.late ? today : note.issued_on, category: null });
  const lines = items.map((item, index): InputPurchaseItemInput => {
    const unit = productUnitSymbol(item.product?.unit);
    return {
      product: item.product?.id ?? null,
      unit,
      quantity: notedQuantity(item, unit),
      fromPackages: false,
      cost: item.cost,
      noteItem: index,
    };
  });
  return {
    ...defaults,
    supplier: newPartner ?? supplier?.id ?? null,
    invoice: note.number,
    items: lines.length > 0 ? lines : defaults.items,
    installments:
      installments.length > 0
        ? installments.map(({ due_on, amount }) => ({ due_on, amount }))
        : [{ due_on: defaults.date, amount: itemsTotal(lines) || null }],
  };
}

const STOCK_UNITS: Readonly<Record<string, QuantityUnit>> = { liter: "L", kilogram: "kg", unit: "un" };

const STOCK_UNIT_WORDS: Partial<Record<QuantityUnit, string>> = { L: "litros", kg: "quilos", un: "unidades" };

type Preset = ExpensePreset & { productUnit: QuantityUnit | null; packageGrams?: number | null };

function presetDefaults(preset: Preset, today: string): InputPurchaseFormInput {
  return {
    ...defaultsOf(today, { date: preset.boughtOn || today, category: null }),
    items: [
      {
        product: preset.productUnit === null ? null : preset.productId,
        unit: preset.productUnit,
        packageGrams: preset.packageGrams,
        quantity: stockQuantity(preset, preset.productUnit),
        cost: preset.amount,
        fromRequest: true,
      },
    ],
    installments: [{ due_on: preset.boughtOn || today, amount: preset.amount }],
  };
}

function stockQuantity(preset: ExpensePreset, unit: QuantityUnit | null): number | null {
  if (!unit || STOCK_UNITS[preset.unit] !== unit) return null;
  const quantity = parseQuantity(preset.quantity.replace(".", ","), unit);
  return quantity.status === "ok" ? quantity.value : null;
}

function requestQuantityNote(preset: Preset | null, unit: QuantityUnit | null): string | undefined {
  const word = unit ? STOCK_UNIT_WORDS[unit] : undefined;
  if (!preset || !word || STOCK_UNITS[preset.unit] === unit) return undefined;
  return `O pedido foi de ${preset.quantityText}. Digite a quantidade na unidade do estoque: ${word}.`;
}

function itemIndexOf(field: string | null): number | null {
  const match = field ? /items(?:\[|\.)(\d+)/.exec(field) : null;
  return match ? Number(match[1]) : null;
}

type PurchaseForm = UseFormReturn<InputPurchaseFormInput, unknown, InputPurchaseFormValues>;

function PackagesField({
  id,
  label,
  value,
  hasQuantity,
  describedBy,
  onChange,
  onBlur,
}: {
  id: string;
  label: ReactNode;
  value: number | null;
  hasQuantity: boolean;
  describedBy: string | undefined;
  onChange: (value: number | null) => void;
  onBlur: (event: FocusEvent<HTMLInputElement>) => void;
}) {
  const [refused, setRefused] = useState<string | null>(null);
  if (refused !== null && hasQuantity) setRefused(null);
  const invalid = refused !== null;
  const errorId = `${id}-error`;
  return (
    <Field data-invalid={invalid || undefined} className="mt-2">
      <FieldLabel htmlFor={id}>
        <FieldLabelText label={label} optional />
      </FieldLabel>
      <NumberTextInput
        id={id}
        inputMode="numeric"
        className="text-right tabular-nums"
        aria-invalid={invalid || undefined}
        aria-describedby={invalid ? errorId : describedBy}
        value={refused ?? (value === null ? "" : String(value))}
        sanitize={(text) => text.replace(/[^\d.,]/g, "")}
        onChange={(text) => {
          const whole = !/[.,]/.test(text);
          setRefused(whole ? null : text);
          onChange(whole && text !== "" ? Number(text) : null);
        }}
        onBlur={onBlur}
      />
      {invalid ? <FieldErrorMessage id={errorId} message={quantityDecimalsMessage("un")} /> : null}
    </Field>
  );
}

const describedBy = (base: string | undefined, ...extra: string[]) =>
  [base, ...extra].filter(Boolean).join(" ") || undefined;

const ItemRow = memo(function ItemRow({
  form,
  index,
  preset,
  draft,
  notedPackages,
  isDesktop,
  isOnly,
  helpId,
  totalId,
  onRemove,
  onSpeak,
}: {
  form: PurchaseForm;
  index: number;
  preset: Preset | null;
  draft: InputPurchaseDraft | null;
  notedPackages: Readonly<Record<string, number | null>>;
  isDesktop: boolean;
  isOnly: boolean;
  helpId: string;
  totalId: string;
  onRemove: (index: number) => void;
  onSpeak: (text: string) => void;
}) {
  const item: InputPurchaseItemInput | undefined = useWatch({ control: form.control, name: `items.${index}` });
  const packageGramsOf = (each: InputPurchaseItemInput | undefined): number | null =>
    (each?.packageGrams === undefined ? notedPackages[each?.product ?? ""] : each.packageGrams) ?? null;
  const notedItemOf = (each: InputPurchaseItemInput | undefined) =>
    each?.noteItem === undefined ? undefined : draft?.items[each.noteItem];
  const live = () => index < form.getValues("items").length;
  const noted = notedItemOf(item);
  const notedId = `${helpId}-noted-${index}`;
  const unit = item?.unit ?? null;
  const quantity = typeof item?.quantity === "number" ? item.quantity : null;
  const cost = typeof item?.cost === "number" ? item.cost : null;
  const perUnit = unit ? unitCost(cost, quantity, unit) : null;
  const perUnitId = `${helpId}-per-${index}`;
  const packageGrams = packageGramsOf(item);
  const packages = wholePackages(quantity, packageGrams);
  const perPackage = unitCost(cost, packages, "un");
  const packagesId = `${helpId}-packages-${index}`;
  const perPackageId = `${packagesId}-per`;
  const ofItem = <span className="sr-only">{`do item ${index + 1}`}</span>;

  const typePackages = (grams: number | null) => {
    if (grams !== null && !Number.isSafeInteger(grams)) return;
    form.setValue(`items.${index}.fromPackages`, grams !== null);
    form.setValue(`items.${index}.quantity`, grams, { shouldDirty: true, shouldValidate: grams !== null });
    onSpeak(grams === null ? "" : `Item ${index + 1}: ${formatQuantity(grams, "kg")}`);
  };

  const leavePackages = () => {
    const name = `items.${index}.quantity` as const;
    form.setValue(name, form.getValues(name), { shouldTouch: true, shouldValidate: true });
  };

  const productField = (
    <FormField
      control={form.control}
      name={`items.${index}.product`}
      hideLabel={isDesktop}
      label={<>Produto {ofItem}</>}
      errorHint={(type) => (type === "product_is_grain" ? INPUT_PURCHASE_FORM_TEXTS.grainHint : null)}
      note={
        noted ? (
          <span id={notedId} className="wrap-anywhere">
            {notedItemText(noted)}
            {noted.is_grain && item?.product === null ? (
              <span className="block">{INPUT_PURCHASE_FORM_TEXTS.grain}</span>
            ) : null}
          </span>
        ) : undefined
      }
      render={({ field, controlProps }) => (
        <ProductCombobox
          {...controlProps}
          ref={field.ref}
          value={field.value}
          createInNewTab={draft !== null}
          optionState={(product) =>
            product.category === "grain" ? { disabled: true, note: INPUT_PURCHASE_FORM_TEXTS.grain } : undefined
          }
          onChange={(next, product) => {
            const current = form.getValues(`items.${index}`);
            const nextUnit = product ? productUnitSymbol(product.unit) : null;
            const nextGrams = product?.package_grams ?? null;
            if (nextUnit !== current.unit || (current.fromPackages && nextGrams !== packageGramsOf(current))) {
              const converted = notedQuantity(notedItemOf(current), nextUnit);
              form.setValue(`items.${index}.unit`, nextUnit);
              form.setValue(`items.${index}.quantity`, converted, { shouldValidate: converted !== null });
              if (converted !== null && nextUnit) {
                form.setValue(`items.${index}.fromPackages`, false);
                onSpeak(`Item ${index + 1}: ${formatQuantity(converted, nextUnit)}`);
              } else if (current.fromPackages && nextUnit) {
                onSpeak(`Item ${index + 1}: ${INPUT_PURCHASE_FORM_TEXTS.quantityCleared}`);
              }
            }
            form.setValue(`items.${index}.packageGrams`, nextGrams);
            field.onChange(next);
          }}
          onBlur={rowBlur(field.onBlur, live)}
        />
      )}
    />
  );

  const quantityField = (
    <div className="flex flex-col gap-1">
      <FormField
        control={form.control}
        name={`items.${index}.quantity`}
        hideLabel={isDesktop}
        note={
          unit && item?.fromPackages && quantity === null
            ? INPUT_PURCHASE_FORM_TEXTS.quantityCleared
            : item?.fromRequest
              ? requestQuantityNote(preset, unit)
              : noted && unit
                ? notConvertedText(noted, unit)
                : undefined
        }
        label={<>Quantidade {ofItem}</>}
        render={({ field, controlProps }) =>
          unit ? (
            <QuantityInput
              {...controlProps}
              aria-describedby={describedBy(
                controlProps["aria-describedby"],
                noted ? notedId : "",
                perUnit !== null ? perUnitId : "",
              )}
              ref={field.ref}
              name={field.name}
              unit={unit}
              value={field.value}
              onChange={(next) => {
                if (item?.fromPackages) {
                  form.setValue(`items.${index}.fromPackages`, false);
                  onSpeak("");
                }
                field.onChange(next);
              }}
              onBlur={(event) => {
                if (event.relatedTarget?.id !== packagesId) rowBlur(field.onBlur, live)();
              }}
            />
          ) : (
            <Input {...controlProps} ref={field.ref} name={field.name} value="" disabled readOnly />
          )
        }
      />
      {unit && packageGrams ? (
        <PackagesField
          id={packagesId}
          label={
            <>
              {`Embalagens de ${formatQuantity(packageGrams, "kg")}`} {ofItem}
            </>
          }
          value={packages}
          hasQuantity={item?.quantity != null}
          describedBy={perPackage === null ? undefined : perPackageId}
          onChange={(next) => typePackages(next === null ? null : next * packageGrams)}
          onBlur={(event) => {
            if (event.relatedTarget?.getAttribute("name") !== `items.${index}.quantity`) {
              rowBlur(leavePackages, live)();
            }
          }}
        />
      ) : null}
      {perUnit !== null && unit ? (
        <p id={perUnitId} className="text-sm text-muted-foreground">
          <Money value={perUnit} per={unit} />
        </p>
      ) : null}
      {perPackage !== null ? (
        <p id={perPackageId} className="text-sm text-muted-foreground">
          <Money value={perPackage} /> {INPUT_PURCHASE_FORM_TEXTS.perPackage}
        </p>
      ) : null}
    </div>
  );

  const costField = (
    <FormField
      control={form.control}
      name={`items.${index}.cost`}
      hideLabel={isDesktop}
      label={<>Custo total {ofItem}</>}
      description={isDesktop ? undefined : INPUT_PURCHASE_FORM_TEXTS.costHelp}
      render={({ field, controlProps }) => (
        <MoneyInput
          {...controlProps}
          aria-describedby={describedBy(
            controlProps["aria-describedby"],
            noted ? notedId : "",
            isDesktop ? helpId : "",
            totalId,
          )}
          ref={field.ref}
          name={field.name}
          value={field.value}
          onChange={field.onChange}
          onBlur={rowBlur(field.onBlur, live)}
        />
      )}
    />
  );

  const removeButton = isOnly ? null : (
    <Button
      type="button"
      variant="ghost"
      size="sm"
      aria-label={`Remover o item ${index + 1}`}
      onClick={() => onRemove(index)}
      className="max-md:h-11 max-md:w-full"
    >
      Remover
    </Button>
  );

  return isDesktop ? (
    <TableRow className="hover:bg-transparent">
      <TableCell className="w-2/5 px-3 py-2 align-top whitespace-normal">{productField}</TableCell>
      <TableCell className="px-3 py-2 align-top whitespace-normal">{quantityField}</TableCell>
      <TableCell className="px-3 py-2 align-top whitespace-normal">{costField}</TableCell>
      <TableCell className="px-3 py-2 text-right align-top">{removeButton}</TableCell>
    </TableRow>
  ) : (
    <li className="flex flex-col gap-3 surface p-3">
      <p className="text-sm font-medium">{`Item ${index + 1}`}</p>
      {productField}
      {quantityField}
      {costField}
      {removeButton}
    </li>
  );
});

function ItemsTotal({ form, id, spoken }: { form: PurchaseForm; id: string; spoken: string }) {
  const totalLine = useRef<HTMLParagraphElement | null>(null);
  const total = useWatch({ control: form.control, name: "items", compute: (items) => itemsTotal(items ?? []) });
  const { submitCount } = useFormState({ control: form.control });
  const totalText = `Total da compra: ${formatMoney(total)}`;
  const polite = usePoliteText(totalText);
  const quantityStatus = usePoliteText(spoken);
  const totalInvalid = submitCount > 0 && total <= 0;
  useFocusOnSubmit(totalLine, totalInvalid, submitCount);
  return (
    <div className="flex flex-col gap-1">
      <p
        id={id}
        ref={totalLine}
        tabIndex={-1}
        data-invalid={totalInvalid ? "true" : undefined}
        className={cn(
          "rounded-sm font-medium tabular-nums focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background",
          totalInvalid && "text-destructive",
        )}
      >
        {totalInvalid ? <CircleAlert aria-hidden="true" className="mr-1.5 inline size-4" /> : null}
        {totalText}
      </p>
      <p role="status" className="sr-only">
        {polite}
      </p>
      <p role="status" className="sr-only">
        {quantityStatus}
      </p>
      {totalInvalid ? <FieldErrorMessage id={`${id}-error`} message={INPUT_PURCHASE_MESSAGES.total} /> : null}
    </div>
  );
}

function ItemsField({
  form,
  preset,
  draft,
}: {
  form: PurchaseForm;
  preset: Preset | null;
  draft: InputPurchaseDraft | null;
}) {
  const canReadProducts = useCan("product:read");
  const helpId = useId();
  const totalId = useId();
  const isDesktop = useMediaQuery("(min-width: 768px)", true);
  const { fields, append, remove } = useFieldArray({ control: form.control, name: "items" });
  const [spoken, setSpoken] = useState("");

  const notedProducts = [...new Set((draft?.items ?? []).flatMap(({ product }) => (product ? [product.id] : [])))];
  const notedPackages = useQueries({
    queries: notedProducts.map((id) => ({ ...productQueryOptions(id), enabled: canReadProducts })),
    combine: (results): Record<string, number | null> =>
      Object.fromEntries(results.map(({ data }, place) => [notedProducts[place], data?.package_grams ?? null])),
  });

  const removeItem = useCallback(
    (index: number) => {
      const last = form.getValues("items").length - 1;
      remove(index);
      if (draft) setSpoken(`Item ${index + 1} removido.`);
      const target = Math.max(Math.min(index, last - 1), 0);
      window.setTimeout(() => form.setFocus(`items.${target}.product`), 0);
    },
    [form, remove, draft],
  );

  const rows = fields.map((row, index) => (
    <ItemRow
      key={row.id}
      form={form}
      index={index}
      preset={preset}
      draft={draft}
      notedPackages={notedPackages}
      isDesktop={isDesktop}
      isOnly={fields.length === 1}
      helpId={helpId}
      totalId={totalId}
      onRemove={removeItem}
      onSpeak={setSpoken}
    />
  ));

  return (
    <FieldSet className="min-w-0 gap-3">
      <FieldLegend variant="label" className="mb-0">
        {INPUT_PURCHASE_FORM_TEXTS.items}
      </FieldLegend>
      {isDesktop ? (
        <div className="surface">
          <Table>
            <caption className="sr-only">{INPUT_PURCHASE_FORM_TEXTS.items}</caption>
            <TableHeader>
              <TableRow className="hover:bg-transparent">
                <TableHead scope="col" className="rounded-tl-lg bg-muted px-3">
                  Produto
                </TableHead>
                <TableHead scope="col" className="bg-muted px-3">
                  Quantidade
                </TableHead>
                <TableHead scope="col" className="bg-muted px-3 whitespace-normal">
                  <span className="block">Custo total</span>
                  <span id={helpId} className="block text-xs font-normal text-muted-foreground">
                    {INPUT_PURCHASE_FORM_TEXTS.costHelp}
                  </span>
                </TableHead>
                <TableHead scope="col" className="rounded-tr-lg bg-muted px-3">
                  <span className="sr-only">Ações</span>
                </TableHead>
              </TableRow>
            </TableHeader>
            <TableBody>{rows}</TableBody>
          </Table>
        </div>
      ) : (
        <ul aria-label={INPUT_PURCHASE_FORM_TEXTS.items} className="flex flex-col gap-3">
          {rows}
        </ul>
      )}
      <div>
        <Button
          type="button"
          variant="outline"
          onClick={() => append(EMPTY_ITEM, { focusName: `items.${fields.length}.product` })}
          className="max-md:w-full"
        >
          <Plus aria-hidden="true" data-icon="inline-start" />
          {INPUT_PURCHASE_FORM_TEXTS.add}
        </Button>
      </div>
      <ItemsTotal form={form} id={totalId} spoken={spoken} />
    </FieldSet>
  );
}

function NoteDifference({
  form,
  note,
  total,
}: {
  form: PurchaseForm;
  note: InputPurchaseDraft["note"];
  total: number;
}) {
  const hasEveryCost = useWatch({
    control: form.control,
    name: "items",
    compute: (items) => items.every(({ cost }) => typeof cost === "number"),
  });
  const text = hasEveryCost ? suppliesDifferenceText(note, total) : null;
  const polite = usePoliteText(text ?? "");
  return (
    <div>
      {text ? <WarningNote>{text}</WarningNote> : null}
      <p role="status" className="sr-only">
        {polite}
      </p>
    </div>
  );
}

function FreightFields({ form, total }: { form: PurchaseForm; total: number }) {
  const canCreateFreight = useCan("freight:create");
  const freight = useWatch({ control: form.control, name: "freight" });
  return (
    <div className="flex flex-col gap-3">
      <RadioField
        control={form.control}
        name="freight"
        legend={INPUT_PURCHASE_FORM_TEXTS.freight}
        description={
          canCreateFreight
            ? INPUT_PURCHASE_FORM_TEXTS.freightHelp
            : `${INPUT_PURCHASE_FORM_TEXTS.freightHelp} ${INPUT_PURCHASE_FORM_TEXTS.carrierAsk}`
        }
        options={[
          { value: "none", label: INPUT_PURCHASE_FORM_TEXTS.noFreight },
          { value: "note", label: INPUT_PURCHASE_FORM_TEXTS.noteFreight },
          ...(canCreateFreight ? [{ value: "carrier", label: INPUT_PURCHASE_FORM_TEXTS.carrierFreight }] : []),
        ]}
        onValueChange={(next) => {
          if (next === "carrier" && form.getValues("freightDueOn") === "") {
            form.setValue("freightDueOn", form.getValues("date"));
          }
        }}
        className={canCreateFreight ? "md:grid-cols-3" : "md:grid-cols-2"}
      />
      {freight === "none" ? null : (
        <div className="grid grid-cols-1 gap-4 *:min-w-0 md:grid-cols-2">
          <FormField
            control={form.control}
            name="freightValue"
            label="Valor do frete"
            render={({ field, controlProps }) => (
              <MoneyInput
                {...controlProps}
                ref={field.ref}
                name={field.name}
                value={field.value}
                onChange={field.onChange}
                onBlur={field.onBlur}
              />
            )}
          />
          {freight === "carrier" ? (
            <>
              <FormField
                control={form.control}
                name="freightDueOn"
                label="Vencimento do frete"
                render={({ field, controlProps }) => (
                  <DateInput
                    {...controlProps}
                    ref={field.ref}
                    name={field.name}
                    value={field.value}
                    onChange={field.onChange}
                    onBlur={field.onBlur}
                  />
                )}
              />
              <FormField
                control={form.control}
                name="freightCarrier"
                label="Transportadora"
                description={INPUT_PURCHASE_FORM_TEXTS.carrierHelp}
                render={({ field, controlProps }) => (
                  <PartnerCombobox
                    {...controlProps}
                    ref={field.ref}
                    value={field.value}
                    onChange={(next) => field.onChange(next)}
                    onBlur={field.onBlur}
                  />
                )}
              />
            </>
          ) : null}
        </div>
      )}
      {freight === "note" ? <p className="font-medium tabular-nums">{supplierSentence(total)}</p> : null}
    </div>
  );
}

function PaidFields({
  form,
  total,
  cards,
  onPaidOnChange,
}: {
  form: PurchaseForm;
  total: number;
  cards: PayingCards;
  onPaidOnChange: () => void;
}) {
  const canReadAccounts = useCan("account:read");
  const accounts = useAccounts(undefined, { enabled: canReadAccounts });
  const accountId = useWatch({ control: form.control, name: "paidAccount" });
  const paidOn = useWatch({ control: form.control, name: "paidOn" });
  const cardInstallments = useWatch({ control: form.control, name: "cardInstallments" });
  const card = cards.find(accountId);
  const touched = useRef(false);
  const { rows: list, only: onlyAccount } = payableFrom(accounts.data);
  const account = list.find((each) => each.id === accountId) ?? null;
  useClearGoneCard(accountId, cards, () => {
    touched.current = true;
    form.setValue("paidAccount", null);
  });

  useEffect(() => {
    if (touched.current || onlyAccount === null || cards.isPending || cards.rows.length > 0) return;
    touched.current = true;
    if (form.getValues("paidAccount") === null) form.setValue("paidAccount", onlyAccount);
  }, [onlyAccount, cards.isPending, cards.rows.length, form]);

  return (
    <div className="flex flex-col gap-3">
      <div className="grid grid-cols-1 gap-4 *:min-w-0 md:grid-cols-2">
        <FormField
          control={form.control}
          name="paidAccount"
          label={cards.rows.length > 0 ? CARD_TEXTS.paidWith : "Pago com a conta"}
          render={({ field, controlProps }) => (
            <AccountSelect
              {...controlProps}
              cards
              creditCards={CREDIT_CARDS_OFFERED}
              savedCard={card}
              ref={field.ref}
              value={field.value}
              onChange={(next) => {
                touched.current = true;
                field.onChange(next);
              }}
              onBlur={field.onBlur}
            />
          )}
        />
        <FormField
          control={form.control}
          name="paidOn"
          label="Data do pagamento"
          render={({ field, controlProps }) => (
            <DateInput
              {...controlProps}
              ref={field.ref}
              name={field.name}
              value={field.value}
              onChange={(next) => {
                onPaidOnChange();
                field.onChange(next);
              }}
              onBlur={field.onBlur}
            />
          )}
        />
      </div>
      <CardInstallmentsField
        control={form.control}
        name="cardInstallments"
        card={card}
        installments={cardInstallments}
        amount={total}
        date={paidOn}
      />
      {(card || account) && total > 0 && isCalendarDate(paidOn) ? (
        <p className="text-sm wrap-anywhere">
          {card?.credit
            ? paidOnCreditText(card.name, total)
            : paidSentence(total, card?.bank_account_name ?? account?.name ?? "", paidOn)}
        </p>
      ) : null}
    </div>
  );
}

export function InputPurchaseForm({
  preset = null,
  productGone = false,
  opening = null,
}: {
  preset?: Preset | null;
  productGone?: boolean;
  opening?: OpeningNote | null;
}) {
  const draft = opening?.draft ?? null;
  const router = useRouter();
  const queryClient = useQueryClient();
  const formId = useId();
  const [today] = useState(() => todayInBrasilia());
  const sentPayment = useSentPayment();
  const cards = usePayingCards(sentPayment.card);
  const settings = useFinanceSettings();
  const receiptsActive = areInputReceiptsActive(settings.data);
  const [waits, setWaits] = useState(false);
  const asksArrival = receiptsActive || waits;
  const schema = useMemo(
    () =>
      inputPurchaseFormSchema(today, {
        withCards: cards.rows.length > 0,
        isCreditCard: cards.isCredit,
        asksArrival,
      }),
    [today, cards.rows.length, cards.isCredit, asksArrival],
  );
  const form = useForm<InputPurchaseFormInput, unknown, InputPurchaseFormValues>({
    resolver: zodResolver(schema),
    mode: "onTouched",
    defaultValues: opening
      ? noteDefaults(opening, today)
      : preset
        ? presetDefaults(preset, today)
        : defaultsOf(today),
  });
  const register = useRegisterInputPurchase();
  const { companyId, renew: renewKey } = useRegisterKey(REGISTER_INPUT_PURCHASE_PATH);
  const outcome = useRegisterOutcome();
  const canReadPartners = useCan("partner:read");
  const canReadProducts = useCan("product:read");
  const canReadCategories = useCan("category:read");
  const canReadAccounts = useCan("account:read");
  const canReadPurchases = useCan("input_purchase:read");
  const leavePath = canReadPurchases ? OPERATION_PATHS.inputPurchases : "/";
  const notePath = draft ? invoicePath(draft.note.id) : null;
  const canLinkNotes = useCan("invoice:update");
  const isFarm = useActiveCompany()?.company.kind === "farm";
  const focusLater = useFocusAfterSubmit(form.control);
  const repeated = useNegativeBalanceConfirm({ onBack: () => focusLater(() => form.setFocus("supplier")) });
  const confirmedRepeat = useRef<string | null>(null);
  const [nothingSaved, setNothingSaved] = useState(true);
  const [noteRefusal, setNoteRefusal] = useState<unknown>(null);
  const another = useRef(false);
  const lastAnother = useRef(false);
  const answerLost = useRef(false);
  const focusAfterSave = useRef(false);
  const focusProduct = useRef<number | null>(null);
  const focusArrival = useRef(false);
  const [resetKey, setResetKey] = useState(0);
  const [status, setStatus] = useState("");
  const [refusal, setRefusal] = useState<string | null>(null);
  const [enteredStock, setEnteredStock] = useState<string | null>(null);
  const enteredAlert = useRef<HTMLDivElement>(null);
  const [taken, setTaken] = useState(false);
  const payment = useWatch({ control: form.control, name: "payment" });
  const date = useWatch({ control: form.control, name: "date" });
  const invoice = useWatch({ control: form.control, name: "invoice" });
  const supplier = useWatch({ control: form.control, name: "supplier" });
  const total = useWatch({
    control: form.control,
    name: SUPPLIER_TOTAL_FIELDS,
    compute: ([items, freight, freightValue]) => supplierTotal({ items, freight, freightValue }),
  });
  const overApproval = overApprovalText(total, preset?.approvalFrom);
  const preview = titleDescriptionPreview(date, invoice);
  const supplierText = draft
    ? noteProducerText({ producer: draft.supplier, issuer_name: draft.issuer_name }, supplier)
    : null;
  const paidOnTouched = useRef(false);
  const { isSubmitting } = form.formState;

  const blockers = [
    ...(canReadPartners ? [] : [PARTNERS_NO_PERMISSION]),
    ...(canReadProducts ? [] : [PRODUCTS_NO_PERMISSION]),
    ...(canReadCategories ? [] : [CATEGORIES_NO_PERMISSION]),
    ...(payment === "paid" && !canReadAccounts ? [ACCOUNTS_NO_PERMISSION] : []),
  ];
  const blocked = blockers.length > 0 || enteredStock !== null || settings.isLoadingError;

  const startsOnCategory = opening !== null && (opening.newPartner ?? opening.draft.supplier) !== null;

  useEffect(() => {
    form.setFocus(startsOnCategory ? "category" : "supplier");
  }, [form, startsOnCategory]);

  useEffect(() => {
    if (isSubmitting || !focusAfterSave.current) return;
    focusAfterSave.current = false;
    form.setFocus("supplier");
  }, [isSubmitting, form]);

  useEffect(() => {
    if (!isSubmitting && enteredStock !== null) enteredAlert.current?.focus();
  }, [isSubmitting, enteredStock]);

  useEffect(() => {
    if (isSubmitting || !asksArrival || !focusArrival.current) return;
    focusArrival.current = false;
    form.setFocus("arrival");
  }, [isSubmitting, asksArrival, form]);

  useEffect(() => {
    const index = focusProduct.current;
    if (isSubmitting || index === null) return;
    focusProduct.current = null;
    form.setFocus(`items.${index}.product`);
  }, [isSubmitting, form]);

  useEffect(() => {
    if (paidOnTouched.current || !isCalendarDate(date)) return;
    if (form.getValues("paidOn") !== date) form.setValue("paidOn", date);
  }, [date, form]);

  const refreshPickers = () =>
    Promise.all([
      queryClient.invalidateQueries({ queryKey: partnerKeys.all }),
      queryClient.invalidateQueries({ queryKey: productKeys.all }),
      queryClient.invalidateQueries({ queryKey: categoryKeys.all }),
      queryClient.invalidateQueries({ queryKey: financeAccountKeys.all }),
      queryClient.invalidateQueries({ queryKey: cardKeys.all }),
    ]);

  const placeError = (error: unknown) => {
    if (!isApiError(error)) return;
    if (draft && error.status === 422) {
      setNoteRefusal(error);
      void queryClient.invalidateQueries({ queryKey: invoiceKeys.all });
    }
    if (error.status === 404 || error.status === 409 || error.code === "category_kind_mismatch") {
      void refreshPickers();
    }
    if (REQUEST_REFUSALS.has(error.code)) setRefusal(error.message);
    if (error.code === "input_receipt_unavailable") {
      void queryClient.invalidateQueries({ queryKey: financeSettingsKeys.detail() });
    }
    if (error.code === "product_is_grain") {
      void queryClient.invalidateQueries({ queryKey: productKeys.all });
      const index = itemIndexOf(error.field) ?? 0;
      form.setError(`items.${index}.product`, { type: "product_is_grain", message: error.message });
      focusProduct.current = index;
    }
    if (error.code === "installments_total_mismatch") {
      form.setError("root.installments", { type: error.code, message: error.message });
    }
  };

  const onSubmit = async (valid: InputPurchaseFormValues) => {
    setStatus("");
    setRefusal(null);
    const again = another.current;
    another.current = false;
    lastAnother.current = again;
    if (blocked) return;
    const read = settings.data ? settings : await settings.refetch();
    if (!read.data) throw read.error;
    if (areInputReceiptsActive(read.data) && valid.awaitsDelivery === undefined) {
      focusArrival.current = true;
      throw new ApiError({
        status: 422,
        code: "invalid",
        message: INPUT_PURCHASE_MESSAGES.arrival,
        field: "awaits_delivery",
      });
    }
    const choice = valid.payment.mode === "paid" ? valid.payment.account : "";
    const paid = sentPayment.of(
      choice,
      paidWithOf(choice, cards.find(choice), valid.payment.mode === "paid" ? valid.payment.cardInstallments : undefined),
    );
    let saved: Awaited<ReturnType<typeof register.mutateAsync>>;
    const typed = JSON.stringify(valid);
    const save = (confirmed: boolean) =>
      register.mutateAsync({
        answerLost: answerLost.current,
        supplier_id: valid.supplier,
        purchased_on: valid.date,
        category_id: valid.category,
        items: valid.items,
        ...(valid.awaitsDelivery === undefined ? {} : { awaits_delivery: valid.awaitsDelivery }),
        ...(valid.freight ? { freight: valid.freight } : {}),
        ...(preset ? { purchase_request_id: preset.requestId, purchase_request_version: preset.version } : {}),
        ...(valid.invoice ? { invoice_number: valid.invoice } : {}),
        ...(valid.payment.mode === "installments"
          ? { installments: valid.payment.installments }
          : { paid_from: { ...paid, settled_on: valid.payment.paidOn } }),
        ...(draft ? { fiscal_invoice_id: draft.note.id } : {}),
        ...(confirmed ? { confirm_duplicate: true } : {}),
      });
    const saveConfirmed = () => {
      confirmedRepeat.current = typed;
      return save(true);
    };
    try {
      saved =
        confirmedRepeat.current === typed
          ? await saveConfirmed()
          : await save(false).catch((refusal: unknown) => {
              if (!draft || !isRepeatedBill(refusal) || outcome.hasLeft()) throw refusal;
              return repeated.ask(refusal, saveConfirmed, repeatedSuppliesContent(refusal, canLinkNotes));
            });
    } catch (error) {
      if (isFirstAnswerLost(error)) answerLost.current = true;
      if (!isLostAnswer(error)) confirmedRepeat.current = null;
      if (mayHaveBeenSaved(error)) setNothingSaved(false);
      sentPayment.refused(error, choice, paid, cards.find(choice));
      if (isApiError(error) && error.code === "card_account_changed") form.setValue("paidAccount", null);
      placeError(error);
      if (outcome.refusedAfterLeaving(error)) return;
      await rereadIfChanged(error, preset);
      throw (draft && closedMonthOfDate(error, valid.date)) || error;
    }
    answerLost.current = false;
    confirmedRepeat.current = null;
    sentPayment.forget();
    const { purchase, alreadySaved } = saved;
    if (valid.awaitsDelivery && purchase.awaits_delivery !== true) {
      if (outcome.signedOut()) return;
      if (outcome.hasLeft()) {
        notify.info(INPUT_PURCHASE_FORM_TEXTS.enteredStock, { duration: LONG_TOAST_DURATION });
        return;
      }
      form.reset(form.getValues());
      setNothingSaved(false);
      setEnteredStock(purchase.id);
      return;
    }
    outcome.saved(alreadySaved, INPUT_PURCHASE_FORM_TEXTS.done);
    if (outcome.hasLeft()) return;
    const activeCompanyId = getActiveCompanyId();
    if (activeCompanyId && activeCompanyId !== companyId) {
      router.push(leavePath);
      return;
    }
    if (preset) {
      router.push(launchedHref(preset));
      return;
    }
    if (notePath) {
      router.replace(canReadPurchases ? inputPurchasePath(purchase.id) : notePath);
      return;
    }
    if (!again) {
      router.push(canReadPurchases ? inputPurchasePath(purchase.id) : leavePath);
      return;
    }
    form.reset(defaultsOf(today, { date: valid.date, category: valid.category }));
    setWaits(false);
    paidOnTouched.current = false;
    setResetKey((key) => key + 1);
    focusAfterSave.current = true;
    setStatus(
      `${alreadySaved ? ALREADY_SAVED_MESSAGE : INPUT_PURCHASE_FORM_TEXTS.done} ${INPUT_PURCHASE_FORM_TEXTS.cleared}`,
    );
  };

  const submitAnother = () => {
    another.current = true;
    const element = document.getElementById(formId);
    if (element instanceof HTMLFormElement) element.requestSubmit();
  };

  const requestLine = () => form.getValues("items").findIndex((item) => item.fromRequest);

  const takeChange = (next: ExpensePreset) => {
    if (!preset) return;
    const typed = { shouldDirty: true };
    if (next.storeName !== preset.storeName) form.setValue("supplier", null, typed);
    const line = requestLine();
    if (line >= 0) {
      if (next.productId !== preset.productId) {
        form.setValue(`items.${line}.product`, null, typed);
        form.setValue(`items.${line}.unit`, null, typed);
        form.setValue(`items.${line}.quantity`, null, typed);
        form.setValue(`items.${line}.fromPackages`, false);
      } else if (next.quantityText !== preset.quantityText) {
        form.setValue(`items.${line}.quantity`, stockQuantity(next, form.getValues(`items.${line}.unit`)), typed);
        form.setValue(`items.${line}.fromPackages`, false);
      }
      form.setValue(`items.${line}.cost`, next.amount, typed);
    }
    setTaken(true);
    form.setValue("date", next.boughtOn || today, typed);
    form.setValue("installments", installmentsAfter(form.getValues("installments"), preset, next, today), typed);
  };

  const resetIntent = (event: MouseEvent<HTMLDivElement>) => {
    if (event.target instanceof Element && event.target.closest('button[type="submit"]')) {
      another.current = false;
    }
  };

  return (
    <div className="mx-auto w-full max-w-3xl" onClickCapture={resetIntent}>
      <PageHeader
        title={INPUT_PURCHASE_FORM_TEXTS.title}
        breadcrumb={
          <PageBreadcrumb
            trail={[{ label: "Compras de insumos", href: canReadPurchases ? OPERATION_PATHS.inputPurchases : undefined }]}
            current={INPUT_PURCHASE_FORM_TEXTS.breadcrumb}
          />
        }
        actions={preset || draft ? null : (
          <Button
            type="button"
            variant="outline"
            className="w-full md:hidden"
            disabled={blocked}
            onClick={submitAnother}
          >
            {INPUT_PURCHASE_FORM_TEXTS.another}
          </Button>
        )}
      />
      {preset?.notice}
      <p role="status" className="sr-only">
        {status}
      </p>
      <Form
        id={formId}
        form={form}
        onSubmit={onSubmit}
        apiErrors={draft ? NOTE_API_ERRORS : API_ERRORS}
        errorSummary
        className="gap-4"
      >
        {enteredStock !== null ? (
          <Alert ref={enteredAlert} variant="warning" tabIndex={-1}>
            <TriangleAlert aria-hidden="true" />
            <AlertDescription className="flex flex-col items-start gap-3">
              <p>{INPUT_PURCHASE_FORM_TEXTS.enteredStock}</p>
              {canReadPurchases ? (
                <Button asChild variant="outline" className="text-foreground no-underline!">
                  <Link href={inputPurchasePath(enteredStock)}>{INPUT_PURCHASE_FORM_TEXTS.see}</Link>
                </Button>
              ) : null}
            </AlertDescription>
          </Alert>
        ) : null}
        {preset?.change ? (
          <ExpenseChangeAlert
            change={preset.change}
            onTake={takeChange}
            onDecided={() => form.setFocus(`items.${Math.max(requestLine(), 0)}.cost`)}
          />
        ) : null}
        {refusal && preset ? (
          <Alert variant="destructive" role="alert">
            <CircleAlert aria-hidden="true" />
            <AlertDescription className="flex flex-col items-start gap-3">
              <p>{refusal}</p>
              <Button asChild variant="outline" className="text-foreground no-underline!">
                <Link href={preset.requestHref}>{SEE_REQUEST}</Link>
              </Button>
            </AlertDescription>
          </Alert>
        ) : null}
        {productGone ? (
          <Alert variant="warning">
            <TriangleAlert aria-hidden="true" />
            <AlertDescription>O produto do pedido não existe mais. Escolha o produto.</AlertDescription>
          </Alert>
        ) : null}
        <EarlierRecordActions
          href={canReadPurchases ? OPERATION_PATHS.inputPurchases : undefined}
          label="Ver compras de insumos"
          onRegisterAsNew={() => {
            renewKey();
            sentPayment.forget();
            if (cards.isGone(form.getValues("paidAccount"))) form.setValue("paidAccount", null);
            answerLost.current = false;
            another.current = lastAnother.current;
          }}
        />
        {draft ? <RefusedNoteLinks noteId={draft.note.id} refusal={noteRefusal} /> : null}
        {draft ? (
          <SuppliesNoteNotice
            draft={draft}
            nothingSaved={nothingSaved}
            weighs={!isFarm}
            entersWhole={settings.data !== undefined && !asksArrival}
          />
        ) : null}
        <InfoNotice messages={blockers} />
        <div className="grid grid-cols-1 gap-4 *:min-w-0 md:grid-cols-2">
          <FormField
            control={form.control}
            name="supplier"
            label="Fornecedor"
            description={preset?.storeName ? supplierHint(preset.storeName) : undefined}
            note={
              draft && supplierText ? (
                <NoteIssuerLine
                  noteId={draft.note.id}
                  text={supplierText}
                  unknown={draft.supplier === null && supplier === null}
                  returnTo={inputPurchaseFromNotePath(draft.note.id)}
                />
              ) : undefined
            }
            render={({ field, controlProps }) => (
              <PartnerCombobox
                {...controlProps}
                ref={field.ref}
                value={field.value}
                onChange={(next) => field.onChange(next)}
                onBlur={field.onBlur}
                createInNewTab={draft !== null}
                {...(preset ? { typeFirst: "supplier" as const, initialSearch: preset.storeName ?? undefined } : {})}
              />
            )}
          />
          <FormField
            control={form.control}
            name="date"
            label="Data da compra"
            note={draft ? lateNoteText({ ...draft.note, issued_at: null }, date === today) : undefined}
            render={({ field, controlProps }) => (
              <DateInput
                {...controlProps}
                ref={field.ref}
                name={field.name}
                value={field.value}
                onChange={field.onChange}
                onBlur={field.onBlur}
              />
            )}
          />
          {draft ? (
            <LabeledValueList>
              <LabeledValue
                label="Nota"
                value={draft.note.number}
                className="sm:flex sm:flex-col sm:items-start sm:gap-1"
              />
            </LabeledValueList>
          ) : (
            <FormField
              control={form.control}
              name="invoice"
              label="Nota"
              optional
              render={({ field, controlProps }) => (
                <Input {...controlProps} {...field} autoComplete="off" maxLength={200} />
              )}
            />
          )}
          <FormField
            control={form.control}
            name="category"
            label="Categoria"
            errorHint={(type) =>
              type === "category_kind_mismatch" ? INPUT_PURCHASE_FORM_TEXTS.expenseHint : null
            }
            render={({ field, controlProps }) => (
              <CategorySelect
                {...controlProps}
                ref={field.ref}
                kind="expense"
                value={field.value}
                onChange={(next) => field.onChange(next)}
                onBlur={field.onBlur}
              />
            )}
          />
        </div>
        {settings.isLoadingError ? (
          <ErrorAlert message={INPUT_PURCHASE_FORM_TEXTS.arrivalUnread} onRetry={() => void settings.refetch()} />
        ) : null}
        {asksArrival ? (
          <RadioField
            control={form.control}
            name="arrival"
            legend={INPUT_PURCHASE_FORM_TEXTS.arrival}
            options={ARRIVAL_OPTIONS}
            onValueChange={(value) => setWaits(value === "waiting")}
          />
        ) : null}
        <ItemsField key={`items-${resetKey}`} form={form} preset={preset} draft={draft} />
        <FreightFields key={`freight-${resetKey}`} form={form} total={total} />
        {draft ? <NoteDifference form={form} note={draft.note} total={total} /> : null}
        {preset?.approvalFrom ? <div role="status">{overApproval ? <WarningNote>{overApproval}</WarningNote> : null}</div> : null}
        <RadioField
          control={form.control}
          name="payment"
          legend={INPUT_PURCHASE_FORM_TEXTS.payment}
          options={[
            { value: "installments", label: INPUT_PURCHASE_FORM_TEXTS.toPay },
            { value: "paid", label: INPUT_PURCHASE_FORM_TEXTS.paid },
          ]}
          className="md:grid-cols-2"
        />
        {payment === "installments" ? (
          <InstallmentsField
            key={`installments-${resetKey}`}
            expectedTotal={total > 0 ? total : null}
            defaultDueOn={isCalendarDate(date) ? date : today}
            showMismatch={taken}
            initialAutomatic={!draft?.installments.length}
          />
        ) : (
          <PaidFields
            form={form}
            total={total}
            cards={cards}
            onPaidOnChange={() => {
              paidOnTouched.current = true;
            }}
          />
        )}
        {preview ? <p className="text-sm text-muted-foreground">{preview}</p> : null}
        <FormActions
          submitLabel={INPUT_PURCHASE_FORM_TEXTS.submit}
          pendingLabel="Registrando…"
          onCancel={() => router.push(preset ? preset.requestHref : (notePath ?? leavePath))}
          submitDisabled={blocked || preset?.change?.kept === false}
          secondaryAction={
            preset || draft ? undefined : (
              <Button type="button" variant="secondary" disabled={blocked} onClick={submitAnother}>
                {INPUT_PURCHASE_FORM_TEXTS.another}
              </Button>
            )
          }
        />
      </Form>
      {repeated.dialog}
    </div>
  );
}

function PresetForm({ preset, productId }: { preset: ExpensePreset; productId: string }) {
  const product = useQuery(productQueryOptions(productId));
  const gone = isApiError(product.error) && product.error.status === 404;
  if (product.isPending) return <LoadingState rows={5} />;
  if (!product.data && !gone) return <ErrorAlert message={errorMessage(product.error)} onRetry={() => void product.refetch()} />;
  const unit = gone ? null : productUnitSymbol(product.data?.unit);
  return (
    <InputPurchaseForm
      preset={{ ...preset, productUnit: unit, packageGrams: product.data?.package_grams }}
      productGone={gone}
    />
  );
}

export function InputPurchaseFormPage({ preset = null }: { preset?: ExpensePreset | null }) {
  const canCreate = useCan("input_purchase:create");
  const canReadProducts = useCan("product:read");
  const companyId = useActiveCompany()?.company.id;
  const [productId] = useState(preset?.productId);
  if (!canCreate) return <ForbiddenState />;
  if (preset && productId && canReadProducts) return <PresetForm key={companyId} preset={preset} productId={productId} />;
  return <InputPurchaseForm key={companyId} preset={preset ? { ...preset, productUnit: null } : null} productGone={false} />;
}
