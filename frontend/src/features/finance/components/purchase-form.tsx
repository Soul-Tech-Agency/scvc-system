"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { TriangleAlert } from "lucide-react";
import { useRouter } from "next/navigation";
import { parseAsString, useQueryStates } from "nuqs";
import {
  useCallback,
  useEffect,
  useEffectEvent,
  useId,
  useMemo,
  useRef,
  useState,
  useSyncExternalStore,
  type MouseEvent,
  type ReactNode,
} from "react";
import { useForm, useFormState, useWatch, type UseFormReturn } from "react-hook-form";

import { ClosedHarvestHint } from "@/components/shared/closed-harvest-hint";
import { DateInput } from "@/components/shared/date-input";
import { EarlierRecordActions } from "@/components/shared/earlier-record-actions";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { Form } from "@/components/shared/form";
import { FormActions } from "@/components/shared/form-actions";
import { FormField } from "@/components/shared/form-field";
import { Money } from "@/components/shared/formatted-values";
import { HARVESTS_NO_PERMISSION, HarvestSelect, WITHOUT_HARVEST_LABEL } from "@/components/shared/harvest-select";
import { LabeledValue, LabeledValueList } from "@/components/shared/labeled-value";
import { PageBreadcrumb } from "@/components/shared/page-breadcrumb";
import { PageHeader } from "@/components/shared/page-header";
import { PARTNERS_NO_PERMISSION, PartnerCombobox } from "@/components/shared/partner-combobox";
import { PRODUCTS_NO_PERMISSION, ProductCombobox } from "@/components/shared/product-combobox";
import { QuantityInput } from "@/components/shared/quantity-input";
import { TimeInput } from "@/components/shared/time-input";
import { Button } from "@/components/ui/button";
import { Separator } from "@/components/ui/separator";
import { Skeleton } from "@/components/ui/skeleton";
import { useActiveCompany, useCan } from "@/lib/account/active-company-context";
import { getActiveCompanyId } from "@/lib/active-company";
import { isApiError } from "@/lib/api/api-error";
import {
  ALREADY_SAVED_MESSAGE,
  REGISTER_KEY_ERRORS,
  isFirstAnswerLost,
  isLostAnswer,
  mayHaveBeenSaved,
  useRegisterKey,
} from "@/lib/api/register-key";
import { formatCalendarDate, formatMoney } from "@/lib/formatters";
import type { ApiErrorOptions } from "@/lib/form-errors";
import { isInvalidNumber } from "@/lib/form-schemas";
import { formatPercent } from "@/lib/percent";
import { todayInBrasilia } from "@/lib/period";
import { GRAIN_CATEGORY } from "@/lib/product-categories";
import { harvestClosingKeys } from "@/lib/records/finance-keys";
import { harvestKeys } from "@/lib/records/harvests";
import { invoiceKeys } from "@/lib/records/invoices";
import { partnerKeys } from "@/lib/records/partners";
import { productKeys, productQueryOptions } from "@/lib/records/products";
import { stockBalanceKeys, stockBalanceListQueryOptions, type StockBalance } from "@/lib/records/stock-balances";
import { formatQuantity } from "@/lib/units";
import { useInitialFocus } from "@/lib/use-initial-focus";
import { useRegisterOutcome } from "@/lib/use-register-outcome";
import { cn } from "@/lib/utils";
import { isCalendarDate } from "@/lib/validators";

import { contractQueryOptions, type Contract } from "../api/contracts";
import { boardPriceKeys, contractKeys, producerWithholdingKeys } from "../api/keys";
import {
  REGISTER_PURCHASE_PATH,
  purchaseDraftQueryOptions,
  useRegisterPurchase,
  type Purchase,
  type PurchaseDraft,
} from "../api/purchases";
import { useClockOffset } from "../api/server-clock";
import { ticketQueryOptions } from "../api/stock";
import {
  useProducerWithholdings,
  type ProducerWithholdingTax,
  type ProducerWithholdings,
} from "../api/withholdings";
import { invoicePath } from "../documents/lib/paths";
import {
  LATER_DUE_SENTENCE,
  contractDueDate,
  contractDueSentence,
  installmentsDueSentence,
  partOrigin,
  partsText,
} from "../lib/commercial";
import { offerOnArrival } from "../lib/advance-offers";
import { isPricing, termsOf } from "../lib/contracts";
import { COMMERCIAL_PATHS, WITHOUT_HARVEST_PARAM, contractPath, purchasePath } from "../lib/paths";
import { brasiliaParts } from "../lib/moment";
import { isForbidden, isNotFound } from "../lib/page-errors";
import { PRODUCER_NOTE_TEXTS, guideText, withoutNoteText } from "../lib/producer-note";
import {
  NOTE_IN_USE_CODES,
  draftWithTicket,
  lateNoteText,
  noteMoment,
  noteProducerText,
  noteProductText,
  noteQuantityText,
  noteTotalText,
} from "../lib/purchase-from-note";
import {
  filledByTicketText,
  purchaseTicketOf,
  purchaseUnitOf,
  type PurchaseTicket,
} from "../lib/purchase-from-ticket";
import { purchaseMomentOf, type PurchaseMoment } from "../lib/purchase-moment";
import { useMissingHarvest, useMissingPartner, useMissingProduct } from "../lib/missing-records";
import { usePoliteText } from "../lib/use-polite-text";
import {
  WITHHOLDING_REASON_TEXTS,
  WITHHOLDING_TEXTS,
  leavesTaxOut,
  withholdingBreakdown,
  withholdingSourceLine,
  type WithholdingChoice,
  type WithholdingOption,
} from "../lib/withholdings";
import { QUANTITY_UNITS } from "../schemas/contract-schema";
import {
  EMPTY_PRICE,
  WITHOUT_HARVEST,
  aboveContractOf,
  needsBoardPrice,
  pricePerSackOf,
  purchaseFormSchema,
  purchaseGrossOf,
  purchasePartsOf,
  purchaseQuantityOf,
  type AvailableOf,
  type PurchaseFormInput,
  type PurchaseFormValues,
  type PurchasePriceInput,
  type SentMoment,
} from "../schemas/purchase-schema";
import { BOARD_PRICE_SELECT_TEXTS } from "./board-price-select";
import { ClosedHarvestNotice } from "./closed-harvest-notice";
import { CONTRACT_SELECT_TEXTS } from "./contract-select";
import { InfoNotice } from "./detail-parts";
import { DueDateField, useDueDate } from "./due-date-field";
import { InstallmentsField } from "./installments-field";
import { isOverContract } from "./over-contract-confirm";
import { AboveBalanceOffers, PURCHASE_ABOVE_BALANCE, producerBalanceText } from "./purchase-above-balance";
import {
  NoteIssuerLine,
  NoteNotOpened,
  NoteNotice,
  PurchaseOfNoteLink,
  purchaseOfRefusedNote,
} from "./purchase-note-notices";
import {
  remainingOfContract,
  useContractRemaining,
  usePurchaseOverContract,
  type SentContract,
} from "./purchase-over-contract";
import { PurchasePriceFields, announcementFor, useChosenContract } from "./purchase-price-fields";
import { AlreadySoldNotice, TicketNotFound, TicketUnreadable } from "./purchase-ticket-notices";
import { RadioField } from "@/components/shared/radio-field";
import { WithholdingReasonField } from "./withholding-reason-field";
import { WithholdingTaxesField } from "./withholding-taxes-field";
import { WithoutNoteConfirm } from "./without-note-confirm";

export const PURCHASE_FORM_TEXTS = {
  title: "Registrar compra",
  list: "Compras de grão",
  about: "A compra",
  price: "O preço",
  payment: "O pagamento",
  summary: "Resumo",
  producer: "Produtor",
  product: "Produto",
  harvest: "Safra",
  date: "Data da compra",
  time: "Hora da compra",
  timeHelp: "A compra usa a última lousa lançada.",
  checkClock: "Confira o relógio deste aparelho ou digite a hora da compra.",
  quantity: "Quantidade",
  available: "Disponível:",
  useAll: "Usar tudo",
  suggested: "Sugerida",
  howToPay: "Como pagar",
  single: "Uma conta, no vencimento",
  split: "Parcelar",
  splitReplaces: "As parcelas que você definir valem no lugar do prazo do contrato.",
  notThisContract: "Esta compra não é deste contrato? Registrar uma compra comum",
  submit: "Registrar compra",
  submitFixation: "Registrar fixação",
  pending: "Registrando…",
  another: "Registrar e adicionar outra",
  done: "Compra registrada.",
  doneFixation: "Fixação registrada.",
  cleared: "Formulário limpo.",
  splitShown: "Campos das parcelas mostrados",
  splitHidden: "Campos das parcelas ocultos",
  priceLabel: "Preço",
  valueLabel: "Valor",
  dueLabel: "Vencimento",
  taxes: "Impostos retidos",
  taxesNoPermission:
    "Os impostos do produtor serão retidos como o cadastro dele manda. Você não tem permissão para ver quais são.",
  taxesShown: "Impostos retidos mostrados",
  taxesUpdated: "Impostos retidos atualizados para o novo produtor.",
  taxesRetry: "Não foi possível carregar. Tentar de novo.",
  grossLabel: "Valor da compra",
  netLabel: "A pagar ao produtor",
};

const prefillParsers = {
  contrato: parseAsString,
  produtor: parseAsString,
  produto: parseAsString,
  safra: parseAsString,
  ticket: parseAsString,
  nota: parseAsString,
  parceiro: parseAsString,
};

const HARVEST_CLOSED = "harvest_closing_in_force";

const API_ERRORS: ApiErrorOptions<PurchaseFormInput> = {
  codes: {
    [PURCHASE_ABOVE_BALANCE]: "quantity",
    board_price_missing: "boardPrice",
    board_price_not_in_effect: "boardPrice",
    contract_harvest_mismatch: "contract",
    contract_mismatch: "contract",
    contract_closed: "contract",
    harvest_crop_mismatch: "harvest",
    [HARVEST_CLOSED]: "harvest",
    product_not_grain: "product",
    withholding_tax_inactive: "withholdings",
    installments_total_mismatch: "none",
    ...Object.fromEntries(NOTE_IN_USE_CODES.map((code) => [code, "alert"] as const)),
    fiscal_note_is_entry: "alert",
    ...REGISTER_KEY_ERRORS,
    not_found: "alert",
    forbidden: "alert",
    conflict: "toast",
  },
  fields: {
    producer_id: "producer",
    product_id: "product",
    harvest_id: "harvest",
    quantity: "quantity",
    purchased_on: "date",
    purchased_at: "time",
    spot_price: "boardPrice",
    "spot_price.board_price_id": "boardPrice",
    "spot_price.premium": "price",
    price_per_sack: "price",
    contract: "contract",
    "contract.contract_id": "contract",
    "contract.board_price_id": "boardPrice",
    due_on: "due",
    producer_note: "producerNote",
    withholding_tax_ids: "withholdings",
    withholding_reason: "withholdingReason",
  },
};

const FIXED_CONTRACT_ERRORS: ApiErrorOptions<PurchaseFormInput> = {
  ...API_ERRORS,
  fields: { ...API_ERRORS.fields, price_per_sack: undefined },
};

export function priceDetail(input: PurchasePriceInput): string | null {
  if (input.pricing === "contract" && input.contractPricing === "fixed") return "(preço do contrato)";
  if (input.price !== undefined && input.boardPricePrice !== null) return `(lousa ${formatMoney(input.boardPricePrice)})`;
  if (input.pricing === "spot" && input.boardPricePrice !== null && typeof input.premium === "number") {
    return `(lousa ${formatMoney(input.boardPricePrice)} + adicional ${formatMoney(input.premium)})`;
  }
  if (input.pricing === "contract" && input.contractPricing === "to_be_fixed" && input.boardPricePrice !== null) {
    return `(lousa ${formatMoney(input.boardPricePrice)} + adicional do contrato ${formatMoney(input.contractPremium ?? 0)})`;
  }
  return null;
}

type Prefill = {
  producer: string | null;
  product: string | null;
  harvest: string | null;
  contract: string | null;
  ticket: PurchaseTicket | null;
  draft: PurchaseDraft | null;
};

function prefilledQuantity({ ticket, draft }: Prefill): number | null {
  return ticket?.quantity ?? draft?.quantity ?? null;
}

function firstFieldOf(prefill: Prefill, time: string) {
  const { producer, product, draft } = prefill;
  if (!draft || producer === null) return "producer";
  if (product === null) return "product";
  if (time === "") return "time";
  if (prefilledQuantity(prefill) === null) return "quantity";
  return draft.price_per_sack === null ? "price" : "producer";
}

function harvestValue(harvestId: string | null): string {
  return harvestId ?? WITHOUT_HARVEST;
}

function defaultsOf(today: string, prefill: Prefill, locked: Contract | null): PurchaseFormInput {
  const lockedPricing = locked && isPricing(locked.pricing) ? locked.pricing : null;
  const quantity = prefilledQuantity(prefill);
  return {
    ...EMPTY_PRICE,
    pricing: prefill.contract ? "contract" : "spot",
    contract: prefill.contract,
    contractPricing: lockedPricing,
    contractPrice: locked?.price_per_sack ?? null,
    contractPremium: locked?.premium ?? null,
    producer: locked?.partner_id ?? prefill.producer,
    product: locked?.product_id ?? prefill.product,
    harvest: locked ? harvestValue(locked.harvest_id) : prefill.product ? prefill.harvest : null,
    quantity,
    unit: purchaseUnitOf(quantity),
    ...(prefill.draft ? noteMoment(prefill.draft.note) : { date: null, time: null }),
    producerNote: prefill.draft ? "here" : null,
    noWithholdingConfirmed: false,
    payment: "single",
    installments: [{ due_on: today, amount: null }],
    withholdings: null,
    usualTaxes: [],
    withholdingReason: "",
  };
}

function choiceOf(tax: ProducerWithholdingTax): WithholdingChoice {
  return { tax_id: tax.tax_id, name: tax.name, rate: tax.rate };
}

function defaultChoices(data: ProducerWithholdings): WithholdingChoice[] {
  return data.taxes.filter((tax) => tax.active && tax.withheld).map(choiceOf);
}

function refreshedChoices(
  current: readonly WithholdingChoice[],
  options: readonly WithholdingOption[],
): WithholdingChoice[] | null {
  const byId = new Map(options.map((option) => [option.tax_id, option]));
  const next = current.flatMap((choice) => {
    const option = byId.get(choice.tax_id);
    return option ? [{ tax_id: option.tax_id, name: option.name, rate: option.rate }] : [];
  });
  const same =
    next.length === current.length &&
    next.every((choice, index) => choice.name === current[index]?.name && choice.rate === current[index]?.rate);
  return same ? null : next;
}

type TaxDefaults = { producer: string | null; defaults: WithholdingChoice[] | null; notice: string };

function TaxesBlock({
  form,
  canRead,
  query,
  options,
  onToggle,
}: {
  form: PurchaseFormApi;
  canRead: boolean;
  query: { isPending: boolean; isError: boolean; refetch: () => unknown };
  options: readonly WithholdingOption[];
  onToggle: () => void;
}) {
  if (!canRead) return <p className="max-w-prose text-sm text-muted-foreground">{PURCHASE_FORM_TEXTS.taxesNoPermission}</p>;
  if (query.isPending) {
    return (
      <div role="status" aria-busy="true" className="flex flex-col gap-2">
        <span className="sr-only">Carregando…</span>
        <Skeleton className="h-5 w-48" />
        <Skeleton className="h-4 w-64" />
      </div>
    );
  }
  if (query.isError) {
    return (
      <Button type="button" variant="outline" className="self-start" onClick={() => void query.refetch()}>
        {PURCHASE_FORM_TEXTS.taxesRetry}
      </Button>
    );
  }
  return (
    <WithholdingTaxesField control={form.control} name="withholdings" options={options} hideLegend onToggle={onToggle} />
  );
}

function balanceOf(balances: readonly StockBalance[] | undefined, harvest: string | null): StockBalance | null {
  if (!balances || harvest === null) return null;
  const id = harvest === WITHOUT_HARVEST ? null : harvest;
  return balances.find((balance) => balance.harvest_id === id) ?? null;
}

function largestBalance(balances: readonly StockBalance[] | undefined): string | null {
  const positive = (balances ?? []).filter((balance) => balance.harvest_id !== null && balance.quantity > 0);
  const [largest] = [...positive].sort((a, b) => b.quantity - a.quantity);
  return largest?.harvest_id ?? null;
}

type PurchaseFormApi = UseFormReturn<PurchaseFormInput, unknown, PurchaseFormValues>;

function producerBalancesOptions(producer: string | null, product: string | null) {
  return stockBalanceListQueryOptions({ product_id: product ?? "", owner_id: producer ?? "", per_page: 100 });
}

function useAvailableOf(): AvailableOf {
  const queryClient = useQueryClient();
  return useCallback<AvailableOf>(
    ({ producer, product, harvest }) => {
      const page = queryClient.getQueryData(producerBalancesOptions(producer, product).queryKey);
      return page ? (balanceOf(page.data, harvest)?.quantity ?? 0) : null;
    },
    [queryClient],
  );
}

function useProducerBalances(producer: string | null, product: string | null) {
  const canRead = useCan("stock_balance:read");
  const enabled = canRead && producer !== null && product !== null;
  const query = useQuery({ ...producerBalancesOptions(producer, product), enabled });
  return { canRead, balances: canRead ? query.data?.data : undefined, loading: enabled && query.isPending };
}

function QuantityNote({
  form,
  available,
  withoutHarvest,
  loading,
  quantity,
  unit,
}: {
  form: PurchaseFormApi;
  available: number | null;
  withoutHarvest: boolean;
  loading: boolean;
  quantity: number | null;
  unit: "sc" | "kg";
}) {
  const { errors } = useFormState({ control: form.control, name: "quantity" });
  const other = quantity !== null && quantity > 0 ? formatQuantity(quantity, unit === "sc" ? "kg" : "sc") : null;
  const over = available !== null && quantity !== null && quantity > available;
  const converted = other ? <span className="tabular-nums">{`(${other})`}</span> : null;
  if (errors.quantity?.type === PURCHASE_ABOVE_BALANCE) return null;
  if (!other && available === null && !loading) return null;
  return (
    <span className="flex flex-col gap-1">
      {converted}
      {loading ? (
        <span className="flex items-center gap-2">
          {PURCHASE_FORM_TEXTS.available}
          <span data-slot="skeleton" className="block h-4 w-20 animate-pulse rounded-md bg-muted" />
        </span>
      ) : null}
      {available !== null ? (
        <span className="flex flex-wrap items-center justify-between gap-2">
          <span className="tabular-nums">{`${PURCHASE_FORM_TEXTS.available} ${formatQuantity(available, "sc")}`}</span>
          {available > 0 ? (
            <Button
              type="button"
              variant="link"
              className="h-auto p-0 max-md:min-h-11"
              onClick={() =>
                form.setValue("quantity", available, { shouldDirty: true, shouldValidate: form.formState.isSubmitted })
              }
            >
              {PURCHASE_FORM_TEXTS.useAll}
            </Button>
          ) : null}
        </span>
      ) : null}
      {over && available !== null ? (
        <span className="tabular-nums">{producerBalanceText(available, withoutHarvest)}</span>
      ) : null}
    </span>
  );
}

function clockWith(offset: number): () => number {
  return () => Date.now() + offset;
}

const MINUTE_MS = 60_000;

function everySecond(listener: () => void): () => void {
  const timer = window.setInterval(listener, 1_000);
  return () => window.clearInterval(timer);
}

function useMinute(offset: number): number {
  return useSyncExternalStore(
    everySecond,
    () => Math.floor((Date.now() + offset) / MINUTE_MS) * MINUTE_MS,
    () => 0,
  );
}

function MomentFields({
  form,
  moment,
  onEdit,
  dateNote,
  className,
}: {
  form: PurchaseFormApi;
  moment: PurchaseMoment;
  onEdit: (field: "date" | "time") => void;
  dateNote?: string | null;
  className?: string;
}) {
  const automatic = moment.at === "latest";
  const [inFocus, setInFocus] = useState<PurchaseMoment | null>(null);
  const { isSubmitting } = useFormState({ control: form.control });
  if (isSubmitting && inFocus !== null) setInFocus(null);
  return (
    <div className={cn("grid grid-cols-2 items-start gap-4 *:min-w-0", className)}>
      <FormField
        control={form.control}
        name="date"
        label={PURCHASE_FORM_TEXTS.date}
        note={dateNote ? <span className="tabular-nums">{dateNote}</span> : undefined}
        render={({ field, controlProps }) => (
          <DateInput
            {...controlProps}
            ref={field.ref}
            name={field.name}
            value={moment.date}
            onChange={(next) => {
              onEdit("date");
              field.onChange(next);
              if (form.getFieldState("time").error) void form.trigger("time");
              if (form.getFieldState("due").error) void form.trigger("due");
            }}
            onBlur={field.onBlur}
          />
        )}
      />
      <FormField
        control={form.control}
        name="time"
        label={PURCHASE_FORM_TEXTS.time}
        description={PURCHASE_FORM_TEXTS.timeHelp}
        errorHint={(type) => (type === "invalid" && automatic ? PURCHASE_FORM_TEXTS.checkClock : null)}
        render={({ field, controlProps }) => (
          <TimeInput
            {...controlProps}
            ref={field.ref}
            name={field.name}
            value={automatic && inFocus?.date === moment.date ? inFocus.time : moment.time}
            onChange={(next) => {
              onEdit("time");
              field.onChange(next);
            }}
            onFocus={() => setInFocus(moment)}
            onBlur={() => {
              setInFocus(null);
              field.onBlur();
            }}
            className="max-md:h-11"
          />
        )}
      />
    </div>
  );
}

function PurchaseForm({
  prefill,
  locked,
  onUnlock,
  ticketAlert,
}: {
  prefill: Prefill;
  locked: Contract | null;
  onUnlock: () => void;
  ticketAlert: ReactNode;
}) {
  const router = useRouter();
  const queryClient = useQueryClient();
  const formId = useId();
  const { draft } = prefill;
  const notePrice = draft?.price_per_sack;
  const notePath = draft ? invoicePath(draft.note.id) : null;
  const [today] = useState(() => todayInBrasilia());
  const clockOffset = useClockOffset();
  const now = useMinute(clockOffset);
  const [held, setHeld] = useState<SentMoment | null>(null);
  const [sentContract, setSentContract] = useState<SentContract | null>(null);
  const remainingOf = useContractRemaining(sentContract);
  const availableOf = useAvailableOf();
  const schema = useMemo(
    () => purchaseFormSchema(clockWith(clockOffset), held, remainingOf, held ? undefined : availableOf),
    [clockOffset, held, remainingOf, availableOf],
  );
  const form = useForm<PurchaseFormInput, unknown, PurchaseFormValues>({
    resolver: zodResolver(schema),
    mode: "onTouched",
    defaultValues: defaultsOf(today, prefill, locked),
  });
  const register = useRegisterPurchase();
  const { companyId, renew: renewKey } = useRegisterKey(REGISTER_PURCHASE_PATH);
  const outcome = useRegisterOutcome();
  const canReadPartners = useCan("partner:read");
  const canReadProducts = useCan("product:read");
  const canReadHarvests = useCan("harvest:read");
  const canReadBoardPrices = useCan("board_price:read");
  const canReadContracts = useCan("contract:read");
  const canReadTaxes = useCan("withholding_tax:read");
  const canReadPurchases = useCan("purchase:read");
  const leavePath = canReadPurchases ? COMMERCIAL_PATHS.purchases : "/";
  const another = useRef(false);
  const lastAnother = useRef(false);
  const answerLost = useRef(false);
  const focusAfterSave = useRef(false);
  const spotPrice = useRef(notePrice);
  const ticketRead = prefill.ticket !== null;
  const tookTicket = useRef(ticketRead);
  const [harvestManual, setHarvestManual] = useState(locked !== null || prefill.harvest !== null);
  const [nothingSaved, setNothingSaved] = useState(true);
  const [purchaseOfNote, setPurchaseOfNote] = useState<string | null>(null);
  const [resetKey, setResetKey] = useState(0);
  const [status, setStatus] = useState("");
  const [announcement, setAnnouncement] = useState("");
  const [taxesTouched, setTaxesTouched] = useState(false);
  const [taxDefaults, setTaxDefaults] = useState<TaxDefaults>({ producer: null, defaults: null, notice: "" });
  const values = useWatch({ control: form.control });
  const chosenTaxes = useWatch({ control: form.control, name: "withholdings" });
  const producer = values.producer ?? null;
  const product = values.product ?? null;
  const harvest = values.harvest ?? null;
  const typedQuantity = typeof values.quantity === "number" ? values.quantity : null;
  const unit = values.unit ?? "sc";
  const moment: PurchaseMoment = held
    ? { ...brasiliaParts(held.purchased_at), at: Date.parse(held.purchased_at) }
    : purchaseMomentOf({ date: values.date ?? null, time: values.time ?? null }, now);
  const date = isCalendarDate(moment.date) ? moment.date : null;
  const pricing = values.pricing ?? null;
  const payment = values.payment ?? "single";
  const producerNote = values.producerNote ?? null;
  const withoutNote = producerNote === "without";
  const withoutHarvest = harvest === WITHOUT_HARVEST;
  const { isSubmitting, errors } = form.formState;
  const overConfirmed = useRef<string | null>(null);

  const productQuery = useQuery({
    ...productQueryOptions(product ?? ""),
    enabled: product !== null && canReadProducts,
  });
  const crop = productQuery.data?.subcategory ?? null;
  const productName = productQuery.data?.name ?? locked?.product_name ?? null;
  const stock = useProducerBalances(producer, product);
  const suggestion = largestBalance(stock.balances);
  const available = stock.canRead && stock.balances ? (balanceOf(stock.balances, harvest)?.quantity ?? 0) : null;
  const shownAvailable = harvest !== null ? available : null;
  const contractId = pricing === "contract" ? (values.contract ?? null) : null;
  const chosen = useChosenContract(contractId).data ?? null;
  const terms = pricing === "contract" && chosen ? termsOf(chosen) : null;
  const remaining = remainingOfContract(contractId, chosen, sentContract);
  const quantity = purchaseQuantityOf({ quantity: typedQuantity, unit }, held ? null : shownAvailable, remaining);

  const priceInput: PurchasePriceInput = {
    pricing,
    boardPrice: values.boardPrice ?? null,
    boardPricePrice: values.boardPricePrice ?? null,
    boardPriceSince: values.boardPriceSince ?? null,
    premium: typeof values.premium === "number" || values.premium === null ? values.premium : null,
    price:
      typeof values.price === "number" || values.price === null || isInvalidNumber(values.price) ? values.price : undefined,
    contract: values.contract ?? null,
    contractPricing: values.contractPricing ?? null,
    contractPrice: values.contractPrice ?? null,
    contractPremium: values.contractPremium ?? null,
    above: aboveContractOf({ pricing, contractPricing: values.contractPricing ?? null }, quantity, remaining),
  };
  const overContract = usePurchaseOverContract(priceInput.above ?? 0, isSubmitting, () => form.setFocus("price"));
  const price = pricePerSackOf(priceInput);
  const parts = purchasePartsOf(priceInput, quantity);
  const value = purchaseGrossOf(priceInput, quantity);
  const priced = pricing === "spot" || pricing === "contract";
  const producerTaxes = useProducerWithholdings(producer, { enabled: canReadTaxes });
  const taxData = producerTaxes.data && producerTaxes.data.producer_id === producer ? producerTaxes.data : null;
  const taxOptions: WithholdingOption[] = (taxData?.taxes ?? [])
    .filter((tax) => tax.active)
    .map((tax) => ({ ...choiceOf(tax), line: withholdingSourceLine(tax) }));
  const taxesLoading = canReadTaxes && producer !== null && !taxData && !producerTaxes.isError;
  const showTaxes =
    !withoutNote &&
    producer !== null &&
    (!canReadTaxes || taxesLoading || producerTaxes.isError || taxOptions.length > 0);
  const shownChoices = !withoutNote && canReadTaxes && producer !== null && chosenTaxes ? chosenTaxes : [];
  const withTaxes = shownChoices.length > 0;
  const breakdown = withholdingBreakdown(value, shownChoices);
  const net = withTaxes ? breakdown.net : value;

  if (canReadTaxes && producer === null && taxDefaults.producer !== null) {
    setTaxDefaults({ producer: null, defaults: null, notice: "" });
  } else if (canReadTaxes && taxData && taxData.producer_id !== taxDefaults.producer) {
    const first = taxDefaults.producer === null;
    const apply = first || !taxesTouched;
    const hasActive = taxData.taxes.some((tax) => tax.active);
    setTaxDefaults({
      producer: taxData.producer_id,
      defaults: apply ? defaultChoices(taxData) : null,
      notice: !hasActive ? "" : first ? PURCHASE_FORM_TEXTS.taxesShown : apply ? PURCHASE_FORM_TEXTS.taxesUpdated : "",
    });
  }
  const fixation =
    pricing === "contract" && priceInput.contractPricing === "to_be_fixed" && chosen?.agreed_value == null;
  const due = useDueDate({ word: "pagar", date: pricing === "spot" ? date : null, typed: values.due });
  const choosesDue = pricing === "spot" && payment === "single";
  const dueDate = date ? (pricing === "contract" && terms ? contractDueDate(terms, date) : (due.standard ?? date)) : today;
  const installmentDates = (values.installments ?? []).map((row) => row?.due_on ?? "").filter(isCalendarDate);
  let dueSentence: string | null = null;
  if (priced && date) {
    if (payment === "installments") dueSentence = installmentsDueSentence(installmentDates);
    else if (pricing === "spot") dueSentence = due.spoken;
    else if (terms) dueSentence = contractDueSentence(terms, date, "pagar");
  }
  const detail = priceDetail(priceInput);
  const taxRows = (withTaxes || withoutNote) && price !== null;
  const guide =
    value !== null && (withTaxes || withoutNote || (producerNote !== null && taxOptions.length > 0))
      ? guideText(breakdown.withheld ?? 0)
      : null;
  const noteTotal = draft ? noteTotalText(draft.note, value) : null;
  const taxSummary = taxRows
    ? [
        ...breakdown.lines.map((line) =>
          line.amount !== null ? `${line.choice.name} ${formatMoney(line.amount)}` : null,
        ),
        net !== null ? `${PURCHASE_FORM_TEXTS.netLabel} ${formatMoney(net)}` : null,
      ]
    : [];
  const summaryText = [
    parts ? `${PURCHASE_FORM_TEXTS.priceLabel} ${partsText(parts)}` : null,
    price !== null && !parts ? `${PURCHASE_FORM_TEXTS.priceLabel} ${formatMoney(price)} / sc ${detail ?? ""}` : null,
    value !== null
      ? `${taxRows ? PURCHASE_FORM_TEXTS.grossLabel : PURCHASE_FORM_TEXTS.valueLabel} ${formatMoney(value)}`
      : null,
    ...(value !== null ? taxSummary : []),
    withoutNote && value === null ? withoutNoteText(null) : guide,
    withTaxes && !priced ? WITHHOLDING_TEXTS.laterAmounts : null,
    priced ? dueSentence : LATER_DUE_SENTENCE,
    noteTotal,
  ]
    .filter(Boolean)
    .join(". ");
  const politeSummary = usePoliteText(summaryText);
  const producerText = draft ? noteProducerText(draft, producer, prefill.ticket) : null;
  const productText = draft ? noteProductText(draft, product, prefill.ticket) : null;
  const quantityText = draft ? noteQuantityText(draft, prefill.ticket) : null;

  const blockers = [
    ...(!locked && !canReadPartners ? [PARTNERS_NO_PERMISSION] : []),
    ...(!locked && !canReadProducts ? [PRODUCTS_NO_PERMISSION] : []),
    ...(!locked && !canReadHarvests ? [HARVESTS_NO_PERMISSION] : []),
    ...(needsBoardPrice(priceInput) && !canReadBoardPrices ? [BOARD_PRICE_SELECT_TEXTS.noPermission] : []),
    ...(pricing === "contract" && !canReadContracts ? [CONTRACT_SELECT_TEXTS.noPermission] : []),
  ];

  const producerMissing = useMissingPartner(locked ? null : producer);
  const productMissing = useMissingProduct(locked ? null : product);
  const harvestMissing = useMissingHarvest(locked || harvest === WITHOUT_HARVEST ? null : harvest);

  useInitialFocus(true, () => form.setFocus(locked ? "quantity" : firstFieldOf(prefill, moment.time)));

  useEffect(() => {
    if (notePrice !== undefined) form.setValue("price", notePrice);
  }, [notePrice, form]);

  useEffect(() => {
    if (producerMissing && form.getValues("producer") !== null) form.setValue("producer", null);
  }, [producerMissing, form]);

  useEffect(() => {
    if (!productMissing || form.getValues("product") === null) return;
    form.setValue("product", null);
    form.setValue("harvest", null);
  }, [productMissing, form]);

  useEffect(() => {
    if (harvestMissing && form.getValues("harvest") !== null) form.setValue("harvest", null);
  }, [harvestMissing, form]);

  useEffect(() => {
    if (isSubmitting || !focusAfterSave.current) return;
    focusAfterSave.current = false;
    form.setFocus(locked ? "quantity" : "producer");
  }, [isSubmitting, form, locked]);

  useEffect(() => {
    if (harvestManual || suggestion === null || product === null) return;
    if (form.getValues("harvest") !== suggestion) form.setValue("harvest", suggestion);
  }, [harvestManual, suggestion, product, form]);

  useEffect(() => {
    if (form.getFieldState("harvest").error) form.clearErrors("harvest");
  }, [harvest, form]);

  useEffect(() => {
    if (!canReadTaxes) return;
    if (taxDefaults.producer === null) {
      if (form.getValues("withholdings") !== null) form.setValue("withholdings", null);
      return;
    }
    if (taxDefaults.defaults) form.setValue("withholdings", taxDefaults.defaults);
  }, [canReadTaxes, taxDefaults, form]);

  useEffect(() => {
    if (!taxData) return;
    form.setValue("usualTaxes", defaultChoices(taxData));
    const current = form.getValues("withholdings");
    if (!current) return;
    const options = taxData.taxes.filter((tax) => tax.active).map((tax) => ({ ...choiceOf(tax), line: null }));
    const next = refreshedChoices(current, options);
    if (next) form.setValue("withholdings", next);
  }, [taxData, form]);

  const forgetRefusal = () => {
    if (form.getFieldState("quantity").error?.type === PURCHASE_ABOVE_BALANCE) form.clearErrors("quantity");
  };

  const undoNoWithholding = () => {
    form.setValue("noWithholdingConfirmed", false);
    form.clearErrors(["noWithholdingConfirmed", "withholdings"]);
  };

  const clearContract = () => {
    if (form.getValues("contract") === null) return;
    if (form.getValues("contractPricing") === "fixed") form.setValue("price", undefined);
    form.setValue("contract", null);
    form.setValue("contractPricing", null);
    form.setValue("contractPrice", null);
    form.setValue("contractPremium", null);
  };

  const changeProducer = () => {
    forgetRefusal();
    clearContract();
    undoNoWithholding();
    if (!taxesTouched) form.setValue("withholdings", null);
  };

  const changeProduct = () => {
    form.setValue("harvest", null);
    setHarvestManual(false);
    forgetRefusal();
    clearContract();
  };

  const changeHarvest = (next: string | null) => {
    setHarvestManual(true);
    if (next !== form.getValues("harvest")) {
      forgetRefusal();
      clearContract();
    }
    if (next === WITHOUT_HARVEST && form.getValues("pricing") === "contract") {
      form.setValue("pricing", null);
      setAnnouncement(announcementFor(null));
    }
  };

  const takeTicket = useEffectEvent(() => {
    const next = defaultsOf(today, prefill, locked);
    const fills = (name: "producer" | "product" | "quantity") =>
      next[name] !== form.getValues(name) && !form.getFieldState(name).isDirty;
    if (fills("producer")) {
      changeProducer();
      form.resetField("producer", { defaultValue: next.producer, keepDirty: true });
    }
    const fillsProduct = fills("product");
    if (fillsProduct) {
      changeProduct();
      form.resetField("product", { defaultValue: next.product, keepDirty: true });
    }
    const fillsHarvest = (fillsProduct || !harvestManual) && form.getValues("product") === prefill.ticket?.product;
    if (fillsHarvest && prefill.harvest !== null) {
      changeHarvest(prefill.harvest);
      form.resetField("harvest", { defaultValue: prefill.harvest, keepDirty: true });
    }
    if (fills("quantity")) {
      form.resetField("quantity", { defaultValue: next.quantity, keepDirty: true });
      if (next.unit === "kg") form.setValue("unit", "kg");
    }
    if (document.activeElement === document.body) form.setFocus(firstFieldOf(prefill, moment.time));
  });

  useEffect(() => {
    if (tookTicket.current || !ticketRead || !nothingSaved || isSubmitting) return;
    tookTicket.current = true;
    takeTicket();
  }, [ticketRead, nothingSaved, isSubmitting]);

  const editMoment = (field: "date" | "time") => {
    form.clearErrors("boardPrice");
    if (!held) return;
    setHeld(null);
    if (field === "time" && form.getValues("date") === null) form.setValue("date", moment.date);
  };

  const refreshPickers = () =>
    Promise.all([
      queryClient.invalidateQueries({ queryKey: partnerKeys.all }),
      queryClient.invalidateQueries({ queryKey: productKeys.all }),
      queryClient.invalidateQueries({ queryKey: harvestKeys.all }),
      queryClient.invalidateQueries({ queryKey: contractKeys.all }),
      queryClient.invalidateQueries({ queryKey: boardPriceKeys.all }),
    ]);

  const placeError = (error: unknown) => {
    if (!isApiError(error)) return;
    if (error.code === PURCHASE_ABOVE_BALANCE) {
      setHarvestManual(true);
      void queryClient.invalidateQueries({ queryKey: stockBalanceKeys.all });
    }
    if (error.status === 404 || error.code === "harvest_crop_mismatch" || error.code === "product_not_grain") {
      void refreshPickers();
    }
    if (
      error.code.startsWith("contract_") ||
      error.code === "conflict" ||
      error.field === "price_per_sack" ||
      isOverContract(error)
    ) {
      void queryClient.invalidateQueries({ queryKey: contractKeys.all });
    }
    if (error.code === "board_price_not_in_effect" || error.code === "board_price_missing") {
      void queryClient.invalidateQueries({ queryKey: boardPriceKeys.all });
    }
    if (error.code === "installments_total_mismatch") {
      form.setError("root.installments", { type: error.code, message: error.message });
    }
    if (error.code === "withholding_tax_inactive") {
      void queryClient.invalidateQueries({ queryKey: producerWithholdingKeys.all });
    }
    if (error.code === HARVEST_CLOSED) {
      setHarvestManual(true);
      void queryClient.invalidateQueries({ queryKey: harvestClosingKeys.all });
    }
    if (NOTE_IN_USE_CODES.includes(error.code)) {
      setPurchaseOfNote(purchaseOfRefusedNote(error));
      void queryClient.invalidateQueries({ queryKey: invoiceKeys.all });
    }
  };

  const onSubmit = async ({ due_on, ...checked }: PurchaseFormValues) => {
    const dueOn = due_on ?? (choosesDue && !held && checked.purchased_on === date ? due.standard : null);
    const valid: PurchaseFormValues = dueOn ? { ...checked, due_on: dueOn } : checked;
    setStatus("");
    const again = another.current;
    another.current = false;
    lastAnother.current = again;
    if (blockers.length > 0) return;
    let id = "";
    let registered = null as Purchase | null;
    let alreadySaved = false;
    const save = async (body: PurchaseFormValues & { confirm_over_contract?: boolean }) => {
      const saved = await register.mutateAsync({
        ...body,
        ...(draft ? { fiscal_invoice_id: draft.note.id } : {}),
        answerLost: answerLost.current,
      });
      id = saved.purchase.id;
      registered = saved.purchase;
      alreadySaved = saved.alreadySaved;
    };
    let purchase = valid;
    let left = remainingOf(contractId);
    const typed = () => JSON.stringify({ ...purchase, over_contract_quantity: undefined });
    const over = () => (overConfirmed.current === typed() ? { confirm_over_contract: true } : {});
    const sendAsking = async (): Promise<void> => {
      try {
        await save({ ...purchase, ...over() });
      } catch (refusal) {
        if (!isOverContract(refusal) || outcome.hasLeft()) throw refusal;
        const seen = await overContract.ask(refusal, form.getValues(), valid.quantity, {
          left,
          split: valid.installments !== undefined,
          hasLeft: outcome.hasLeft,
        });
        if (!seen) throw refusal;
        purchase = { ...purchase, ...seen.price };
        left = seen.remaining ?? left;
        overConfirmed.current = typed();
        await sendAsking();
      }
    };
    try {
      await sendAsking();
    } catch (error) {
      if (isFirstAnswerLost(error)) answerLost.current = true;
      if (isLostAnswer(error)) {
        form.setValue("quantity", valid.quantity);
        if (valid.due_on) form.setValue("due", valid.due_on);
      } else overConfirmed.current = null;
      setHeld(
        isLostAnswer(error) && valid.purchased_at
          ? { purchased_on: valid.purchased_on, purchased_at: valid.purchased_at }
          : null,
      );
      setSentContract(isLostAnswer(error) && contractId !== null ? { id: contractId, remaining: left } : null);
      if (mayHaveBeenSaved(error)) {
        setHarvestManual(true);
        setNothingSaved(false);
      }
      placeError(error);
      if (outcome.refusedAfterLeaving(error)) return;
      throw error;
    }
    answerLost.current = false;
    overConfirmed.current = null;
    setHeld(null);
    setSentContract(null);
    const done = fixation ? PURCHASE_FORM_TEXTS.doneFixation : PURCHASE_FORM_TEXTS.done;
    outcome.saved(alreadySaved, done);
    if (outcome.hasLeft()) return;
    const activeCompanyId = getActiveCompanyId();
    if (activeCompanyId && activeCompanyId !== companyId) {
      router.push(leavePath);
      return;
    }
    if (!again) {
      if (canReadPurchases && registered) offerOnArrival(registered);
      const next = canReadPurchases ? purchasePath(id) : (notePath ?? leavePath);
      if (prefill.ticket || draft) router.replace(next);
      else router.push(next);
      return;
    }
    const current = form.getValues();
    form.reset({
      ...current,
      producer: locked ? current.producer : null,
      quantity: null,
      time: null,
      producerNote: null,
      noWithholdingConfirmed: false,
      contract: locked ? current.contract : null,
      contractPricing: locked ? current.contractPricing : null,
      contractPrice: locked ? current.contractPrice : null,
      contractPremium: locked ? current.contractPremium : null,
      premium: 0,
      price: undefined,
      due: null,
      installments: [{ due_on: valid.purchased_on, amount: null }],
      withholdings: locked ? current.withholdings : null,
      withholdingReason: "",
    });
    if (!locked) setTaxesTouched(false);
    setNothingSaved(false);
    setResetKey((key) => key + 1);
    focusAfterSave.current = true;
    setStatus(`${alreadySaved ? ALREADY_SAVED_MESSAGE : done} ${PURCHASE_FORM_TEXTS.cleared}`);
  };

  const submitAnother = () => {
    another.current = true;
    const element = document.getElementById(formId);
    if (element instanceof HTMLFormElement) element.requestSubmit();
  };

  const resetIntent = (event: MouseEvent<HTMLDivElement>) => {
    if (event.target instanceof Element && event.target.closest('button[type="submit"]')) {
      another.current = false;
    }
  };

  const cancelHref = locked ? contractPath(locked.id) : (notePath ?? leavePath);
  const apiErrors = priceInput.contractPricing === "fixed" ? FIXED_CONTRACT_ERRORS : API_ERRORS;
  const submitLabel = fixation ? PURCHASE_FORM_TEXTS.submitFixation : PURCHASE_FORM_TEXTS.submit;

  return (
    <div className="mx-auto w-full max-w-2xl" onClickCapture={resetIntent}>
      <PageHeader
        title={PURCHASE_FORM_TEXTS.title}
        breadcrumb={
          <PageBreadcrumb
            trail={[{ label: PURCHASE_FORM_TEXTS.list, href: canReadPurchases ? COMMERCIAL_PATHS.purchases : undefined }]}
            current={PURCHASE_FORM_TEXTS.title}
          />
        }
        actions={
          draft ? undefined : (
            <Button
              type="button"
              variant="outline"
              className="w-full md:hidden"
              disabled={blockers.length > 0}
              onClick={submitAnother}
            >
              {PURCHASE_FORM_TEXTS.another}
            </Button>
          )
        }
      />
      <p role="status" className="sr-only">
        {status}
      </p>
      <p role="status" className="sr-only">
        {announcement}
      </p>
      <Form
        id={formId}
        form={form}
        onSubmit={onSubmit}
        apiErrors={locked ? { ...apiErrors, codes: { ...apiErrors.codes, [HARVEST_CLOSED]: "alert" } } : apiErrors}
        errorSummary
        className="gap-6"
      >
        <EarlierRecordActions
          href={canReadPurchases ? COMMERCIAL_PATHS.purchases : undefined}
          label="Ver compras de grão"
          onRegisterAsNew={() => {
            renewKey();
            answerLost.current = false;
            another.current = lastAnother.current;
          }}
        />
        <PurchaseOfNoteLink purchaseId={purchaseOfNote} />
        {nothingSaved ? ticketAlert : null}
        <InfoNotice messages={prefill.ticket && !draft && nothingSaved ? [filledByTicketText(prefill.ticket)] : []} />
        {draft ? <NoteNotice draft={draft} ticket={prefill.ticket} nothingSaved={nothingSaved} /> : null}
        <InfoNotice messages={blockers} />
        {errors.harvest?.type === HARVEST_CLOSED ? null : (
          <ClosedHarvestNotice
            harvestId={withoutHarvest ? null : harvest}
            refused={errors.root?.api?.type === HARVEST_CLOSED}
          />
        )}
        <section aria-labelledby={`${formId}-about`} className="flex min-w-0 flex-col gap-4">
          <h2 id={`${formId}-about`} className="text-lg font-semibold">
            {PURCHASE_FORM_TEXTS.about}
          </h2>
          {locked ? (
            <div className="flex flex-col gap-3">
              <LabeledValueList>
                <LabeledValue label={PURCHASE_FORM_TEXTS.producer} value={locked.partner_name} />
                <LabeledValue label={PURCHASE_FORM_TEXTS.product} value={locked.product_name} />
                <LabeledValue label={PURCHASE_FORM_TEXTS.harvest} value={locked.harvest_name} />
              </LabeledValueList>
              <Button type="button" variant="link" className="h-auto self-start p-0 text-left whitespace-normal max-md:min-h-11" onClick={onUnlock}>
                {PURCHASE_FORM_TEXTS.notThisContract}
              </Button>
            </div>
          ) : (
            <div className="grid grid-cols-1 gap-4 *:min-w-0 md:grid-cols-2">
              <FormField
                control={form.control}
                name="producer"
                label={PURCHASE_FORM_TEXTS.producer}
                note={
                  draft && producerText ? (
                    <NoteIssuerLine
                      noteId={draft.note.id}
                      text={producerText}
                      unknown={draft.producer === null && producer === null}
                    />
                  ) : undefined
                }
                render={({ field, controlProps }) => (
                  <PartnerCombobox
                    {...controlProps}
                    ref={field.ref}
                    value={field.value}
                    onChange={(next) => {
                      if (next !== field.value) changeProducer();
                      field.onChange(next);
                    }}
                    onBlur={field.onBlur}
                    createInNewTab={draft !== null}
                  />
                )}
              />
              <FormField
                control={form.control}
                name="product"
                label={PURCHASE_FORM_TEXTS.product}
                note={productText ? <span className="wrap-anywhere">{productText}</span> : undefined}
                render={({ field, controlProps }) => (
                  <ProductCombobox
                    {...controlProps}
                    ref={field.ref}
                    category={GRAIN_CATEGORY}
                    value={field.value}
                    onChange={(next, record) => {
                      if (record) queryClient.setQueryData(productKeys.detail(record.id), record);
                      if (next !== field.value) changeProduct();
                      field.onChange(next);
                    }}
                    onBlur={field.onBlur}
                  />
                )}
              />
              <FormField
                control={form.control}
                name="harvest"
                label={PURCHASE_FORM_TEXTS.harvest}
                description={
                  !harvestManual && suggestion !== null && harvest === suggestion
                    ? PURCHASE_FORM_TEXTS.suggested
                    : undefined
                }
                errorHint={(type) => (type === HARVEST_CLOSED ? <ClosedHarvestHint harvestId={harvest} /> : null)}
                render={({ field, controlProps }) => (
                  <HarvestSelect
                    {...controlProps}
                    ref={field.ref}
                    crop={crop}
                    value={field.value}
                    disabled={product === null || (canReadProducts && crop === null && productQuery.isPending)}
                    trailingOptions={[{ value: WITHOUT_HARVEST, label: WITHOUT_HARVEST_LABEL }]}
                    optionNote={
                      stock.canRead && stock.balances
                        ? (option) =>
                            `${PURCHASE_FORM_TEXTS.available} ${formatQuantity(balanceOf(stock.balances, option)?.quantity ?? 0, "sc")}`
                        : undefined
                    }
                    onChange={(next) => {
                      changeHarvest(next);
                      field.onChange(next);
                    }}
                    onChooseAgain={() => setHarvestManual(true)}
                    onBlur={field.onBlur}
                  />
                )}
              />
              <MomentFields
                form={form}
                moment={moment}
                onEdit={editMoment}
                dateNote={draft ? lateNoteText(draft.note, values.date == null) : null}
              />
            </div>
          )}
          {locked ? (
            <MomentFields form={form} moment={moment} onEdit={editMoment} className="sm:max-w-sm" />
          ) : null}
          {prefill.ticket &&
          canReadPurchases &&
          producer === prefill.ticket.producer &&
          product === prefill.ticket.product ? (
            <AlreadySoldNotice ticket={prefill.ticket} />
          ) : null}
          <FormField
            control={form.control}
            name="quantity"
            label={PURCHASE_FORM_TEXTS.quantity}
            errorHint={(type) =>
              type === PURCHASE_ABOVE_BALANCE && producer !== null && product !== null && quantity !== null ? (
                <AboveBalanceOffers
                  producerId={producer}
                  productId={product}
                  harvestId={withoutHarvest ? null : harvest}
                  quantity={quantity}
                  available={shownAvailable}
                  balances={stock.balances ?? []}
                  underContract={contractId !== null}
                  onBuy={(grams) => {
                    form.setValue("quantity", grams, { shouldDirty: true, shouldValidate: true });
                    form.setFocus("quantity");
                  }}
                />
              ) : null
            }
            note={
              <>
                {quantityText ? (
                  <>
                    <span className="block tabular-nums">{quantityText}</span>{" "}
                  </>
                ) : null}
                <QuantityNote
                  form={form}
                  available={shownAvailable}
                  withoutHarvest={withoutHarvest}
                  loading={stock.loading && harvest !== null}
                  quantity={quantity}
                  unit={unit}
                />
              </>
            }
            render={({ field, controlProps }) => (
              <QuantityInput
                {...controlProps}
                ref={field.ref}
                name={field.name}
                value={field.value}
                onChange={field.onChange}
                onBlur={field.onBlur}
                unit={unit}
                units={QUANTITY_UNITS}
                onUnitChange={(next) => {
                  if (quantity !== null) form.setValue("quantity", quantity);
                  form.setValue("unit", next === "kg" ? "kg" : "sc");
                }}
                inputMode="decimal"
                className="sm:max-w-72"
              />
            )}
          />
        </section>
        <Separator />
        <section aria-labelledby={`${formId}-price`} className="flex min-w-0 flex-col gap-4">
          <h2 id={`${formId}-price`} className="text-lg font-semibold">
            {PURCHASE_FORM_TEXTS.price}
          </h2>
          <PurchasePriceFields
            producerId={producer}
            productId={product}
            productName={productName}
            harvestId={harvest === WITHOUT_HARVEST ? null : harvest}
            withoutHarvest={withoutHarvest}
            date={date}
            at={moment.at}
            quantity={quantity}
            remaining={remaining}
            allowLater
            insideDialog={false}
            onPricingChange={(next) => {
              if (pricing === "spot" && typeof priceInput.price === "number") spotPrice.current = priceInput.price;
              if (next === "spot" && notePrice !== undefined) form.setValue("price", spotPrice.current);
              setAnnouncement(announcementFor(next));
            }}
          />
        </section>
        <Separator />
        <section aria-labelledby={`${formId}-note`} className="flex min-w-0 flex-col gap-4">
          <h2 id={`${formId}-note`} className="text-lg font-semibold">
            {PRODUCER_NOTE_TEXTS.section}
          </h2>
          {draft ? (
            <LabeledValueList>
              <LabeledValue
                label={PRODUCER_NOTE_TEXTS.question}
                value={`${PRODUCER_NOTE_TEXTS.here} · Nota ${draft.note.number}`}
              />
            </LabeledValueList>
          ) : (
            <RadioField
              control={form.control}
              name="producerNote"
              legend={PRODUCER_NOTE_TEXTS.question}
              options={[
                { value: "here", label: PRODUCER_NOTE_TEXTS.here },
                { value: "coming", label: PRODUCER_NOTE_TEXTS.coming },
                { value: "without", label: PRODUCER_NOTE_TEXTS.without },
              ]}
              onValueChange={undoNoWithholding}
            />
          )}
          {withoutNote ? <WithoutNoteConfirm control={form.control} name="noWithholdingConfirmed" gross={value} /> : null}
        </section>
        {showTaxes ? (
          <>
            <Separator />
            <section aria-labelledby={`${formId}-taxes`} className="flex min-w-0 flex-col gap-4">
              <h2 id={`${formId}-taxes`} className="text-lg font-semibold">
                {PURCHASE_FORM_TEXTS.taxes}
              </h2>
              <TaxesBlock
                form={form}
                canRead={canReadTaxes}
                query={{
                  isPending: taxesLoading,
                  isError: producerTaxes.isError,
                  refetch: () => producerTaxes.refetch(),
                }}
                options={taxOptions}
                onToggle={() => setTaxesTouched(true)}
              />
              {taxData && chosenTaxes && leavesTaxOut(defaultChoices(taxData), chosenTaxes) ? (
                <WithholdingReasonField
                  control={form.control}
                  name="withholdingReason"
                  label={WITHHOLDING_REASON_TEXTS.leftOut}
                />
              ) : null}
            </section>
          </>
        ) : null}
        {priced ? (
          <>
            <Separator />
            <section aria-labelledby={`${formId}-payment`} className="flex min-w-0 flex-col gap-4">
              <h2 id={`${formId}-payment`} className="text-lg font-semibold">
                {PURCHASE_FORM_TEXTS.payment}
              </h2>
              <RadioField
                control={form.control}
                name="payment"
                legend={PURCHASE_FORM_TEXTS.howToPay}
                options={[
                  { value: "single", label: PURCHASE_FORM_TEXTS.single },
                  { value: "installments", label: PURCHASE_FORM_TEXTS.split },
                ]}
                description={choosesDue ? undefined : (dueSentence ?? undefined)}
                note={
                  payment === "installments" && pricing === "contract" ? PURCHASE_FORM_TEXTS.splitReplaces : undefined
                }
                onValueChange={(next) =>
                  setAnnouncement(next === "installments" ? PURCHASE_FORM_TEXTS.splitShown : PURCHASE_FORM_TEXTS.splitHidden)
                }
                className="sm:grid-cols-2"
              />
              {choosesDue ? <DueDateField due={due} /> : null}
              {payment === "installments" ? (
                <InstallmentsField key={`installments-${resetKey}`} expectedTotal={net} defaultDueOn={dueDate} />
              ) : null}
            </section>
          </>
        ) : null}
        <Separator />
        <section aria-labelledby={`${formId}-summary`} className="flex min-w-0 flex-col gap-3">
          <h2 id={`${formId}-summary`} className="text-lg font-semibold">
            {PURCHASE_FORM_TEXTS.summary}
          </h2>
          <LabeledValueList>
            <LabeledValue
              label={PURCHASE_FORM_TEXTS.priceLabel}
              value={
                parts ? (
                  <span className="flex flex-col tabular-nums">
                    {parts.map((part) => (
                      <span key={partOrigin(part)}>{partsText([part])}</span>
                    ))}
                  </span>
                ) : price !== null ? (
                  <span className="flex flex-wrap gap-x-2 tabular-nums">
                    <Money value={price} per="sc" />
                    {detail ? <span className="text-muted-foreground">{detail}</span> : null}
                  </span>
                ) : null
              }
            />
            <LabeledValue
              label={taxRows ? PURCHASE_FORM_TEXTS.grossLabel : PURCHASE_FORM_TEXTS.valueLabel}
              value={value !== null ? <Money value={value} /> : null}
            />
            {taxRows
              ? breakdown.lines.map((line) => (
                  <LabeledValue
                    key={line.choice.tax_id}
                    label={`${line.choice.name} (${formatPercent(line.choice.rate)})`}
                    value={
                      line.amount !== null ? (
                        <span className="tabular-nums">
                          {"− "}
                          <Money value={line.amount} />
                        </span>
                      ) : null
                    }
                  />
                ))
              : null}
            {taxRows ? (
              <LabeledValue
                label={PURCHASE_FORM_TEXTS.netLabel}
                value={net !== null ? <Money value={net} className="font-semibold" /> : null}
              />
            ) : null}
            {choosesDue ? (
              <LabeledValue
                label={PURCHASE_FORM_TEXTS.dueLabel}
                value={due.date ? <span className="tabular-nums">{formatCalendarDate(due.date)}</span> : null}
              />
            ) : priced ? null : (
              <LabeledValue label={PURCHASE_FORM_TEXTS.dueLabel} value={LATER_DUE_SENTENCE} />
            )}
          </LabeledValueList>
          {withTaxes && !priced ? (
            <p className="text-sm text-muted-foreground">{WITHHOLDING_TEXTS.laterAmounts}</p>
          ) : null}
          {guide ? <p className="text-sm tabular-nums">{guide}</p> : null}
          {noteTotal ? (
            <p className="flex items-start gap-1.5 text-sm tabular-nums">
              <TriangleAlert aria-hidden="true" className="mt-0.5 size-4 shrink-0 text-warning" />
              {noteTotal}
            </p>
          ) : null}
          <p role="status" className="sr-only">
            {withoutNote ? "" : taxDefaults.notice}
          </p>
          <p role="status" className="sr-only">
            {politeSummary}
          </p>
        </section>
        <FormActions
          submitLabel={submitLabel}
          pendingLabel={PURCHASE_FORM_TEXTS.pending}
          onCancel={() => router.push(cancelHref)}
          submitDisabled={blockers.length > 0}
          secondaryAction={
            draft ? undefined : (
              <Button type="button" variant="secondary" disabled={blockers.length > 0} onClick={submitAnother}>
                {PURCHASE_FORM_TEXTS.another}
              </Button>
            )
          }
        />
      </Form>
      {overContract.dialog}
    </div>
  );
}

function PurchaseCreate() {
  const companyId = useActiveCompany()?.company.id;
  const [url, setUrl] = useQueryStates(prefillParsers);
  const canReadPurchases = useCan("purchase:read");
  const canReadContracts = useCan("contract:read");
  const canReadTickets = useCan("ticket:read");
  const canReadNotes = useCan("invoice:read");
  const [newPartner] = useState(url.parceiro);
  const noteId = url.nota;
  const contractId = noteId === null ? url.contrato : null;
  const contract = useQuery({
    ...contractQueryOptions(contractId ?? ""),
    enabled: contractId !== null && canReadContracts,
    retry: false,
  });
  const readsNote = noteId !== null && canReadNotes;
  const note = useQuery({
    ...purchaseDraftQueryOptions(noteId ?? ""),
    enabled: readsNote,
    retry: false,
    staleTime: 0,
    refetchOnWindowFocus: false,
    refetchOnReconnect: false,
  });
  const draft = readsNote && note.isSuccess ? note.data : null;
  const ticketId = noteId === null ? (contractId === null ? url.ticket : null) : (draft?.ticket_id ?? null);
  const readsTicket = ticketId !== null && canReadTickets;
  const ticket = useQuery({
    ...ticketQueryOptions(ticketId ?? ""),
    enabled: readsTicket,
    retry: false,
    staleTime: 0,
    refetchOnWindowFocus: false,
    refetchOnReconnect: false,
  });
  const source = readsTicket && ticket.isSuccess ? purchaseTicketOf(ticket.data) : null;
  const urlHarvest = url.safra === WITHOUT_HARVEST_PARAM ? WITHOUT_HARVEST : url.safra;
  const filled = draft ? draftWithTicket(draft, source) : null;
  const prefill: Prefill = filled
    ? {
        producer: newPartner ?? filled.producer,
        product: filled.product,
        harvest: source?.harvest ?? null,
        contract: null,
        ticket: source,
        draft,
      }
    : {
        producer: source?.producer ?? url.produtor,
        product: source?.product ?? url.produto,
        harvest: source ? source.harvest : urlHarvest,
        contract: contractId,
        ticket: source,
        draft: null,
      };
  const loading =
    (contractId !== null && canReadContracts && contract.isPending) ||
    (readsTicket && !ticket.isFetchedAfterMount) ||
    (readsNote && !note.isFetchedAfterMount);
  const locked = contractId !== null && contract.data && contract.data.kind === "purchase" ? contract.data : null;

  useEffect(() => {
    if (url.parceiro !== null) void setUrl({ parceiro: null });
  }, [url.parceiro, setUrl]);

  if (noteId !== null && (!canReadNotes || isForbidden(note.error))) return <ForbiddenState />;

  if (loading || (noteId !== null && !draft)) {
    return (
      <div className="mx-auto w-full max-w-2xl">
        <PageHeader
          title={PURCHASE_FORM_TEXTS.title}
          breadcrumb={
            <PageBreadcrumb
              trail={[{ label: PURCHASE_FORM_TEXTS.list, href: canReadPurchases ? COMMERCIAL_PATHS.purchases : undefined }]}
              current={PURCHASE_FORM_TEXTS.title}
            />
          }
        />
        {loading || noteId === null ? (
          <div role="status" aria-busy="true" className="flex flex-col gap-4">
            <span className="sr-only">Carregando…</span>
            {Array.from({ length: 4 }, (_, index) => (
              <div key={index} className="flex flex-col gap-2">
                <Skeleton className="h-4 w-32" />
                <Skeleton className="h-9" />
              </div>
            ))}
          </div>
        ) : (
          <NoteNotOpened
            noteId={noteId}
            error={note.error}
            reading={note.isFetching}
            onRetry={() => void note.refetch()}
          />
        )}
      </div>
    );
  }

  let ticketAlert: ReactNode = null;
  if (readsTicket && !source && !isForbidden(ticket.error)) {
    if (!ticket.isSuccess && !isNotFound(ticket.error)) {
      ticketAlert = <TicketUnreadable reading={ticket.isFetching} onRetry={() => void ticket.refetch()} />;
    } else if (!draft) ticketAlert = <TicketNotFound />;
  }
  const origin = noteId !== null ? `note-${noteId}` : ticketId !== null ? `ticket-${ticketId}` : "free";

  return (
    <PurchaseForm
      key={`${companyId}-${locked ? `contract-${locked.id}` : origin}`}
      prefill={{ ...prefill, contract: contract.isError ? null : contractId }}
      locked={locked}
      onUnlock={() => void setUrl({ contrato: null })}
      ticketAlert={ticketAlert}
    />
  );
}

export function PurchaseFormPage() {
  const canCreate = useCan("purchase:create");
  return canCreate ? <PurchaseCreate /> : <ForbiddenState />;
}
