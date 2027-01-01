"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { Info, TriangleAlert } from "lucide-react";
import { useRouter } from "next/navigation";
import { parseAsInteger, parseAsString, parseAsStringLiteral, useQueryStates } from "nuqs";
import { useCallback, useEffect, useEffectEvent, useMemo, useRef, useState, type ReactNode } from "react";
import { useForm, useFormState, useWatch, type UseFormReturn } from "react-hook-form";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { DateInput } from "@/components/shared/date-input";
import { DocumentTitle } from "@/components/shared/document-title";
import { EarlierRecordActions } from "@/components/shared/earlier-record-actions";
import { ErrorAlert } from "@/components/shared/error-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { FieldErrorMessage, FormField } from "@/components/shared/form-field";
import { Money, Quantity } from "@/components/shared/formatted-values";
import { HARVEST_PAGE_SIZE, HARVESTS_NO_PERMISSION, HarvestSelect } from "@/components/shared/harvest-select";
import { LabeledValue, LabeledValueList } from "@/components/shared/labeled-value";
import { LoadingState } from "@/components/shared/loading-state";
import { MoneyInput } from "@/components/shared/money-input";
import { NotFoundState } from "@/components/shared/not-found-state";
import { NumberTextInput } from "@/components/shared/number-text-input";
import { PageBreadcrumb, type BreadcrumbStep } from "@/components/shared/page-breadcrumb";
import { NotAvailableState } from "@/components/shared/not-available-state";
import { PageHeader } from "@/components/shared/page-header";
import { PARTNERS_NO_PERMISSION, PartnerCombobox } from "@/components/shared/partner-combobox";
import { PRODUCTS_NO_PERMISSION, ProductCombobox } from "@/components/shared/product-combobox";
import { QuantityInput } from "@/components/shared/quantity-input";
import { StepForm, type StepDefinition, type StepRenderContext } from "@/components/shared/step-form";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { InputGroup, InputGroupAddon, InputGroupText } from "@/components/ui/input-group";
import { Textarea } from "@/components/ui/textarea";
import { useActiveCompany, useCan } from "@/lib/account/active-company-context";
import { getActiveCompanyId } from "@/lib/active-company";
import { ApiError, errorMessage, isApiError } from "@/lib/api/api-error";
import { REGISTER_KEY_ERRORS, RENEWED_CODE, isFirstAnswerLost, useRegisterKey } from "@/lib/api/register-key";
import { sayReadError } from "@/lib/api/say-read-error";
import { formatCalendarDate, formatMoney } from "@/lib/formatters";
import type { ApiErrorOptions } from "@/lib/form-errors";
import { valueOf } from "@/lib/grain-value";
import { formatYearMonth } from "@/lib/month";
import { notify } from "@/lib/notify";
import { rateFromHundredths, rateHundredths } from "@/lib/percent";
import { todayInBrasilia } from "@/lib/period";
import { GRAIN_CATEGORY, cropLabel } from "@/lib/product-categories";
import { harvestKeys, harvestListQueryOptions } from "@/lib/records/harvests";
import { partnerKeys } from "@/lib/records/partners";
import { productKeys, productQueryOptions } from "@/lib/records/products";
import { useFormRouter } from "@/lib/use-form-router";
import { useRegisterOutcome } from "@/lib/use-register-outcome";
import { isCalendarDate } from "@/lib/validators";

import {
  REGISTER_CONTRACT_PATH,
  RemovedContractError,
  contractQueryOptions,
  useContract,
  useNextContractNumber,
  useRegisterContract,
  useUpdateContract,
  type BrokerageBody,
  type Contract,
  type ContractBrokerage,
  type RegisterContractBody,
  type UpdateContractBody,
} from "../api/contracts";
import { inputPurchaseKeys } from "../api/keys";
import { purchaseDraftQueryOptions, type PurchaseDraft } from "../api/purchases";
import { invoicePath } from "../documents/lib/paths";
import { isRateKind, rateInWords, rateText, rateTerms, type RateKind, type RateTerms } from "../lib/brokerage";
import {
  CONTRACT_KINDS,
  CONTRACT_KIND_TEXTS,
  FIXED_DATE_NOTE,
  MODALITY_TEXTS,
  NO_NUMBER_TEXT,
  PAYMENT_MODALITIES,
  PRICINGS,
  PRICING_TEXTS,
  contractBarterSentence,
  contractTitle,
  deliveryEndOf,
  isContractKind,
  isPaymentModality,
  isPricing,
  kindOfContract,
  barterSentence,
  paymentSentence,
  type ContractKind,
  additionalBuyerIdsOf,
} from "../lib/contracts";
import {
  BASIS_TEXTS,
  BY_VALUE_TEXTS,
  CONTRACTS_BY_VALUE_OFFERED,
  CONTRACT_BASES,
  LOAD_PRICES,
  LOAD_PRICE_TEXTS,
} from "../lib/contracts-by-value";
import { useMissingHarvest, useMissingPartner, useMissingProduct } from "../lib/missing-records";
import { REMOVED_PARTNER_LABEL, REMOVED_PRODUCT_LABEL } from "../lib/labels";
import { brasiliaParts } from "../lib/moment";
import { isForbidden, isNotFound } from "../lib/page-errors";
import { COMMERCIAL_PATHS, contractFromNotePath, contractPath } from "../lib/paths";
import {
  NOTE_HAS_PURCHASE,
  NOTE_HAS_TITLE,
  noteProducerText,
  noteProductText,
  noteQuantityText,
  noteTotalText,
} from "../lib/purchase-from-note";
import { purchaseUnitOf } from "../lib/purchase-from-ticket";
import { usePoliteText } from "../lib/use-polite-text";
import { PERIOD_CLOSED, periodLockOf } from "../period-close/lib/errors";
import {
  NUMBER_MAX_LENGTH,
  QUANTITY_UNITS,
  brokerageBody,
  contractFormSchema,
  needsDays,
  needsPremium,
  parseDays,
  pricingOf,
  type BrokerageValues,
  type ContractFormInput,
  type ContractFormValues,
} from "../schemas/contract-schema";
import { qualityItemErrorPath, rowsOf, sameQualityItems } from "../schemas/quality-items-schema";
import { BrokerChoiceDialog, brokerChoice, type AppliesTo, type BrokerChoice } from "./broker-choice-dialog";
import { BrokerLeftoverDialog, type Leftover } from "./broker-leftover-dialog";
import { BROKER_TEXTS, ContractBrokerFields, fixedDateLocked } from "./contract-broker-fields";
import { BUYERS_TEXTS } from "./contract-buyers-editor";
import { ContractBuyersSection } from "./contract-buyers-section";
import { BARTER_TEXTS, ContractBarterFields, useBarterChoice } from "./contract-barter-fields";
import { CONTRACT_QUALITY_TEXTS, ContractQualityFields } from "./contract-quality-fields";
import { BlocksSkeleton, InfoNotice, READ_ONLY_TEXT, RefreshAlert, TitleSkeleton } from "./detail-parts";
import { ContractPrice, sacks } from "./contract-parts";
import { NoteIssuerLine, NoteNotOpened, NoteNotice } from "./purchase-note-notices";
import { QualityItemsList } from "./quality-items-list";
import { SimilarContractsWarning } from "./similar-contracts-warning";
import { SuggestedNumberInput } from "./suggested-number-input";
import { RadioField } from "@/components/shared/radio-field";

type BrokerAnswer = { appliesTo: AppliesTo; previousDueOn?: string } | null;

export const CONTRACT_FORM_TEXTS = {
  noNewBroker: "O contrato já começou: para incluir um corretor, use outro contrato.",
  newTitle: "Novo contrato",
  submit: "Cadastrar contrato",
  submitting: "Cadastrando…",
  save: "Salvar",
  saving: "Salvando…",
  done: "Contrato cadastrado.",
  saved: "Alterações salvas.",
  edit: "Editar",
  back: "Voltar",
  about: "O contrato",
  quantityAndPrice: "Quantidade e preço",
  price: "Preço",
  payment: "Pagamento",
  delivery: "Entrega",
  extrasSale: "Corretor e classificação",
  extrasPurchase: "Corretor",
  kind: "Tipo de contrato",
  number: "Número do contrato",
  numberSearching: "Buscando o próximo número…",
  numberSuggested: "Sugerido pelo sistema. Você pode trocar, por exemplo pelo número do comprador.",
  numberYouCan: "Você pode trocar, por exemplo pelo número do comprador.",
  numberFailed: "Não foi possível buscar o próximo número. Deixe em branco: o sistema escolhe ao salvar.",
  numberEdit: "Pode ser o número do comprador. Não pode ficar em branco depois de definido.",
  numberPaper: "Digite o número que ele tem no papel.",
  partner: "Parceiro",
  product: "Produto",
  harvest: "Safra",
  quantity: "Quantidade",
  pricePerSack: "Preço por saca",
  premium: "Adicional sobre a lousa",
  premiumHelp: "Somado à última lousa lançada em cada fixação. Pode ser R$ 0,00.",
  per: "por saca",
  modality: "Modalidade de pagamento",
  onlyToBeFixed: "Só vale para preço a fixar.",
  term: "Prazo",
  dateOption: "Numa data fixa",
  days: "Dias",
  daysUnit: "dias",
  dueOn: "Data de vencimento",
  from: "De",
  until: "Até",
  notes: "Observações",
  suggested: "Sugerida",
  productFirst: "Escolha o produto primeiro.",
  modalityCleared: "A modalidade “Por fixação” só vale para preço a fixar. Escolha outra.",
  premiumShown: "Campo do adicional mostrado",
  neverChanges: "Não podem mudar depois do cadastro.",
  termsLocked: "Já há entregas ou fixações neste contrato.",
  harvestLocked: "Já há entregas, fixações ou ligações neste contrato.",
  termHelp: "Vale para as compras e vendas daqui em diante. As que já existem mantêm o vencimento.",
  lostOnRefresh: "Ao atualizar, o que você digitou se perde.",
  leftoverChanged: "Salve de novo para escolher sobre o que falta agora.",
  removeBrokerConfirm: "Tirar o corretor",
  removeBrokerStarted:
    "Depois não dá para incluir outro neste contrato; para trocar, escolha o novo em vez de tirar.",
  removeBrokerText: "As comissões já ganhas neste contrato e a conta a pagar do corretor saem junto. Esta ação não pode ser desfeita.",
  removeBrokerPaid: "O que já foi pago e ganho fica. As cargas com data a partir de hoje não ganham comissão.",
  removeBrokerUnknown:
    "As comissões já ganhas neste contrato e a conta a pagar do corretor, se houver, saem junto. Se a conta já tem pagamento, o que foi pago e ganho fica. Esta ação não pode ser desfeita.",
  noStandard: "Este contrato não tem padrão de classificação.",
  byValueLocked: "Contrato por valor ainda não pode ser registrado nem alterado.",
  loadsLocked: "Já há cargas neste contrato.",
  premiumByValue: "Adicional por saca",
  farmLoadPrice: "Preço de cada carga: preço fixo.",
  barterNeedsQuantity: "A troca precisa de contrato por quantidade.",
  valueShown: "Campos do contrato por valor mostrados",
  quantityShown: "Campos do contrato por quantidade mostrados",
  priceShown: "Campo do preço por saca mostrado",
  notFutureDelivery:
    "Esta nota não abre contrato: só a nota de venda para entrega futura abre. Se o grão já chegou, registre a compra.",
  usedNote:
    "Esta nota já tem uma compra, por isso não preenche um contrato. Se ainda precisar do contrato, abra um em branco: a compra não muda.",
  billedNote:
    "Esta nota já gerou uma conta, por isso não preenche um contrato. Se ainda precisar do contrato, abra um em branco: a conta fica como está.",
  blank: "Abrir um contrato em branco",
};

export const CONTRACT_FORM_ID = "contrato";
export const CONTRACT_DRAFT_VERSION = 3;

export function registeredText(number: string | null): string {
  return number ? `Contrato ${number} cadastrado.` : CONTRACT_FORM_TEXTS.done;
}

export function suggestedNumberText(number: string): string {
  return `Número sugerido: ${number}.`;
}

function ratePathOf(kind: RateKind): "ratePerSack" | "ratePercent" | "rateFixed" {
  if (kind === "percentage") return "ratePercent";
  return kind === "fixed" ? "rateFixed" : "ratePerSack";
}

const REMOVAL_KEPT = "broker_removal_kept";

export function contractApiErrors(rateKind: RateKind, byValue = false): ApiErrorOptions<ContractFormInput> {
  const ratePath = ratePathOf(rateKind);
  return {
    codes: {
      [REMOVAL_KEPT]: "none",
      harvest_crop_mismatch: "harvest",
      product_not_grain: "product",
      contract_quantity_below_used: byValue ? "agreedValue" : "quantity",
      contract_by_value_unavailable: "alert",
      barter_supplier_not_buyer: "barter",
      barter_purchase_linked: "barter",
      contract_number_in_use: "number",
      commission_below_paid: "rateFixed",
      title_has_settlements: "brokerDueOn",
      contract_buyer_in_use: "buyers",
      barter_several_buyers: "alert",
      contract_in_use: "none",
      contract_linked: "none",
      contract_closed: "none",
      conflict: "none",
      not_found: "alert",
      [PERIOD_CLOSED]: "alert",
      ...REGISTER_KEY_ERRORS,
    },
    fields: {
      kind: "kind",
      number: "number",
      partner_id: "partner",
      product_id: "product",
      harvest_id: "harvest",
      quantity: "quantity",
      agreed_value: "agreedValue",
      pricing: byValue ? "loadPrice" : "pricing",
      price_per_sack: "price",
      premium: "premium",
      payment_modality: "modality",
      payment_term_days: "days",
      payment_due_on: "dueOn",
      delivery_from: "deliveryFrom",
      delivery_until: "deliveryUntil",
      notes: "notes",
      brokerage: "broker",
      broker_id: "broker",
      "brokerage.broker_id": "broker",
      keeps: "broker",
      passes: "broker",
      rate: ratePath,
      "rate.value": ratePath,
      "brokerage.rate": ratePath,
      "brokerage.rate.value": ratePath,
      due_on: "brokerDueOn",
      "brokerage.due_on": "brokerDueOn",
      quality_items: "qualityItems",
      barter: "barter",
      "barter.input_purchase_ids": "barter",
      additional_buyer_ids: "buyers",
    },
  };
}

function withQualityPath(error: unknown): unknown {
  if (!isApiError(error)) return error;
  const path = qualityItemErrorPath(error.field, "quality_items", "qualityItems");
  if (!path) return error;
  return new ApiError({ status: error.status, code: error.code, message: error.message, field: path });
}

type Prefill = {
  kind: ContractKind | null;
  partner: string | null;
  product: string | null;
  harvest: string | null;
  note?: PurchaseDraft;
};

type Mode = { kind: "create"; prefill: Prefill } | { kind: "edit"; contract: Contract };

type Locks = { terms: boolean; harvest: boolean; minQuantity: number };

export function locksOf(
  contract: Pick<Contract, "delivered" | "fixed" | "covered"> & { barter?: Contract["barter"] },
): Locks {
  const used = contract.delivered > 0 || contract.fixed > 0;
  const barter = used ? (contract.barter?.quantity ?? 0) : 0;
  return {
    terms: used,
    harvest: used || contract.covered > 0,
    minQuantity: Math.max(contract.delivered, contract.fixed, contract.covered, barter),
  };
}

function barterIdsOf(contract: Contract): string[] {
  return contract.barter?.input_purchases.map((purchase) => purchase.id) ?? [];
}

function sameIds(left: string[], right: string[]): boolean {
  return left.length === right.length && left.every((id) => right.includes(id));
}

function rateDefaults(brokerage: ContractBrokerage | null): Pick<ContractFormInput, "rateKind" | "ratePerSack" | "ratePercent" | "rateFixed" | "brokerBase"> {
  const terms = brokerage ? rateTerms(brokerage.rate) : null;
  return {
    rateKind: terms?.kind ?? "per_sack",
    ratePerSack: terms?.kind === "per_sack" ? terms.cents : null,
    ratePercent: terms?.kind === "percentage" ? percentValue(terms.percent) : null,
    rateFixed: terms?.kind === "fixed" ? terms.cents : null,
    brokerBase: brokerage?.on_net ? "net" : "gross",
  };
}

function percentValue(percent: string): string | null {
  const hundredths = rateHundredths(percent);
  return hundredths === null ? null : rateFromHundredths(hundredths);
}

function defaultsOf(mode: Mode, today: string): ContractFormInput {
  if (mode.kind === "create") {
    const { note } = mode.prefill;
    return {
      kind: mode.prefill.kind,
      number: "",
      numberTouched: false,
      numberSuggestion: "",
      partner: mode.prefill.partner,
      product: mode.prefill.product,
      harvest: mode.prefill.harvest,
      basis: "quantity",
      quantity: note?.quantity ?? null,
      unit: purchaseUnitOf(note?.quantity ?? null),
      agreedValue: null,
      loadPrice: null,
      pricing: "fixed",
      price: note?.price_per_sack ?? null,
      premium: 0,
      modality: null,
      term: "days",
      days: "",
      dueOn: "",
      deliveryFrom: today,
      deliveryUntil: "",
      notes: "",
      broker: null,
      ...rateDefaults(null),
      brokerDueOn: "",
      qualityItems: [],
      qualityTouched: false,
      barter: [],
      buyers: [],
    };
  }
  const { contract } = mode;
  const byValue = contract.agreed_value != null;
  return {
    kind: isContractKind(contract.kind) ? contract.kind : null,
    number: contract.number ?? "",
    numberTouched: false,
    numberSuggestion: "",
    partner: contract.partner_id,
    product: contract.product_id,
    harvest: contract.harvest_id,
    basis: byValue ? "value" : "quantity",
    quantity: contract.quantity,
    unit: "sc",
    agreedValue: contract.agreed_value,
    loadPrice: byValue ? (contract.pricing === "fixed" ? "fixed" : "board_price") : null,
    pricing: byValue ? "fixed" : isPricing(contract.pricing) ? contract.pricing : null,
    price: contract.price_per_sack,
    premium: contract.premium ?? 0,
    modality: isPaymentModality(contract.payment_modality) ? contract.payment_modality : null,
    term: contract.payment_due_on ? "date" : "days",
    days: contract.payment_term_days === null ? "" : String(contract.payment_term_days),
    dueOn: contract.payment_due_on ?? "",
    deliveryFrom: contract.delivery_from,
    deliveryUntil: contract.delivery_until,
    notes: contract.notes ?? "",
    broker: contract.brokerage?.broker_id ?? null,
    ...rateDefaults(contract.brokerage),
    brokerDueOn: contract.brokerage?.due_on ?? "",
    qualityItems: rowsOf(contract.quality_items),
    qualityTouched: false,
    barter: barterIdsOf(contract),
    buyers: additionalBuyerIdsOf(contract),
  };
}

export function registerBody(values: ContractFormValues): RegisterContractBody {
  const sendNumber = values.number !== null && values.number !== values.numberSuggestion;
  return {
    kind: values.kind,
    ...(sendNumber && values.number !== null ? { number: values.number } : {}),
    partner_id: values.partner_id,
    product_id: values.product_id,
    harvest_id: values.harvest_id,
    ...(values.quantity !== null ? { quantity: values.quantity } : {}),
    ...(values.agreed_value !== null ? { agreed_value: values.agreed_value } : {}),
    pricing: values.pricing,
    ...(values.price_per_sack !== null ? { price_per_sack: values.price_per_sack } : {}),
    ...(values.premium !== null ? { premium: values.premium } : {}),
    payment_modality: values.payment_modality,
    ...(values.payment_term_days !== null ? { payment_term_days: values.payment_term_days } : {}),
    ...(values.payment_due_on !== null ? { payment_due_on: values.payment_due_on } : {}),
    delivery_from: values.delivery_from,
    delivery_until: values.delivery_until,
    ...(values.notes !== null ? { notes: values.notes } : {}),
    ...(values.brokerage ? { brokerage: brokerageBody(values.brokerage) } : {}),
    ...(values.kind === "sale" && values.qualityTouched && values.quality_items
      ? { quality_items: values.quality_items }
      : {}),
    ...(values.barter_ids && values.barter_ids.length > 0 ? { barter: { input_purchase_ids: values.barter_ids } } : {}),
    ...(values.additional_buyer_ids && values.additional_buyer_ids.length > 0
      ? { additional_buyer_ids: values.additional_buyer_ids }
      : {}),
  };
}

function sameRate(current: ContractBrokerage["rate"], next: RateTerms): boolean {
  const terms = rateTerms(current);
  if (!terms || terms.kind !== next.kind) return false;
  if (terms.kind === "percentage" && next.kind === "percentage") {
    return rateHundredths(terms.percent) === rateHundredths(next.percent);
  }
  if (terms.kind !== "percentage" && next.kind !== "percentage") return terms.cents === next.cents;
  return false;
}

export function brokerageChanges(
  current: ContractBrokerage | null,
  next: BrokerageValues | null,
  { dateLocked = false }: { dateLocked?: boolean } = {},
): BrokerageBody | null | undefined {
  if (!current) return next ? brokerageBody(next) : undefined;
  if (!next) return null;
  const { broker_id, rate } = brokerageBody(next);
  const body: BrokerageBody = {};
  if (next.rate.kind === "percentage" && Boolean(next.on_net) !== Boolean(current.on_net)) {
    body.on_net = Boolean(next.on_net);
  }
  if (next.broker_id !== current.broker_id) {
    return { ...body, broker_id, rate, due_on: dateLocked ? current.due_on : next.due_on };
  }
  if (!sameRate(current.rate, next.rate)) body.rate = rate;
  if (!dateLocked && next.due_on !== current.due_on) body.due_on = next.due_on;
  return Object.keys(body).length > 0 ? body : undefined;
}

export function contractChanges(
  contract: Contract,
  values: ContractFormValues,
  locks: Locks,
  { dateLocked = false }: { dateLocked?: boolean } = {},
): UpdateContractBody {
  const body: UpdateContractBody = {};
  if (values.number !== null && values.number !== contract.number) body.number = values.number;
  if (values.quantity !== null && values.quantity !== contract.quantity) body.quantity = values.quantity;
  if (values.agreed_value !== null && values.agreed_value !== contract.agreed_value) body.agreed_value = values.agreed_value;
  if (!locks.harvest && values.harvest_id !== contract.harvest_id) body.harvest_id = values.harvest_id;
  if (!locks.terms) {
    if (values.pricing !== contract.pricing) body.pricing = values.pricing;
    if (values.price_per_sack !== contract.price_per_sack) body.price_per_sack = values.price_per_sack;
    if (values.premium !== contract.premium) body.premium = values.premium;
    if (values.payment_modality !== contract.payment_modality) body.payment_modality = values.payment_modality;
  }
  if (values.payment_term_days !== contract.payment_term_days) body.payment_term_days = values.payment_term_days;
  if (values.payment_due_on !== contract.payment_due_on) body.payment_due_on = values.payment_due_on;
  if (values.delivery_from !== contract.delivery_from) body.delivery_from = values.delivery_from;
  if (values.delivery_until !== contract.delivery_until) body.delivery_until = values.delivery_until;
  if (values.notes !== contract.notes) body.notes = values.notes;
  const brokerage = brokerageChanges(contract.brokerage, values.brokerage, { dateLocked });
  if (brokerage !== undefined) body.brokerage = brokerage;
  if (
    values.kind === "sale" &&
    values.quality_items !== null &&
    !sameQualityItems(values.quality_items, contract.quality_items)
  ) {
    body.quality_items = values.quality_items;
  }
  if (!locks.terms && values.barter_ids !== null && !sameIds(values.barter_ids, barterIdsOf(contract))) {
    body.barter = values.barter_ids.length > 0 ? { input_purchase_ids: values.barter_ids } : null;
  }
  if (values.additional_buyer_ids !== null && !sameIds(values.additional_buyer_ids, additionalBuyerIdsOf(contract))) {
    body.additional_buyer_ids = values.additional_buyer_ids;
  }
  return body;
}

type SentenceInput = Partial<
  Pick<ContractFormInput, "kind" | "basis" | "loadPrice" | "pricing" | "modality" | "term" | "days" | "dueOn">
> & {
  premium?: unknown;
};

export function formSentence(values: SentenceInput): string | null {
  const { kind, modality, term } = values;
  const pricing = pricingOf(values);
  if (!kind || !pricing || !modality) return null;
  const days = parseDays(values.days ?? "");
  const dueOn = values.dueOn && isCalendarDate(values.dueOn) ? values.dueOn : null;
  const byDate = modality === "term" && term === "date";
  const premium = typeof values.premium === "number" ? values.premium : 0;
  if (needsDays(modality, term ?? null) && typeof days !== "number") return null;
  if (byDate && !dueOn) return null;
  return paymentSentence({
    kind,
    pricing,
    modality,
    days: typeof days === "number" ? days : null,
    dueOn: byDate ? dueOn : null,
    premium,
    byValue: values.basis === "value",
  });
}

function Locked({ children, reason }: { children: ReactNode; reason: string }) {
  return (
    <div className="flex flex-col gap-2">
      <LabeledValueList>{children}</LabeledValueList>
      <p className="text-sm text-muted-foreground">{reason}</p>
    </div>
  );
}

function PaymentSentence({ sentence, fixedDate }: { sentence: string | null; fixedDate: boolean }) {
  const polite = usePoliteText(sentence ?? "");
  return (
    <>
      {sentence ? (
        <Alert variant="info" className="scroll-mb-28">
          <Info aria-hidden="true" />
          <AlertDescription className="flex flex-col gap-1">
            <p>{sentence}</p>
            {fixedDate ? <p className="text-muted-foreground">{FIXED_DATE_NOTE}</p> : null}
          </AlertDescription>
        </Alert>
      ) : null}
      <p role="status" className="sr-only">
        {polite}
      </p>
    </>
  );
}

function inProgress(harvest: { starts_on: string; ends_on: string }, today: string): boolean {
  return harvest.starts_on <= today && today <= harvest.ends_on;
}

type ContractForm = UseFormReturn<ContractFormInput, unknown, ContractFormValues>;

function useContractFormModel(mode: Mode) {
  const [today] = useState(() => todayInBrasilia());
  const current = mode.kind === "edit" ? mode.contract : null;
  const locks = useMemo(() => (current ? locksOf(current) : { terms: false, harvest: false, minQuantity: 0 }), [current]);
  const schema = useMemo(
    () =>
      contractFormSchema({
        minQuantity: locks.minQuantity,
        minValue: current?.delivered_value ?? 0,
        numberRequired: current?.number != null,
      }),
    [locks.minQuantity, current?.delivered_value, current?.number],
  );
  const form = useForm<ContractFormInput, unknown, ContractFormValues>({
    resolver: zodResolver(schema),
    mode: "onTouched",
    defaultValues: defaultsOf(mode, today),
    shouldUnregister: false,
  });
  return { form, today, locks, current };
}

function NumberField({
  form,
  current,
  searching,
  failed,
}: {
  form: ContractForm;
  current: Contract | null;
  searching: boolean;
  failed: boolean;
}) {
  const touched = useWatch({ control: form.control, name: "numberTouched" });
  const number = useWatch({ control: form.control, name: "number" });
  const suggestion = useWatch({ control: form.control, name: "numberSuggestion" });
  const help = current
    ? current.number !== null
      ? CONTRACT_FORM_TEXTS.numberEdit
      : CONTRACT_FORM_TEXTS.numberPaper
    : touched
      ? CONTRACT_FORM_TEXTS.numberYouCan
      : failed
        ? CONTRACT_FORM_TEXTS.numberFailed
        : suggestion !== "" && number === suggestion
          ? CONTRACT_FORM_TEXTS.numberSuggested
          : undefined;
  return (
    <FormField
      control={form.control}
      name="number"
      label={CONTRACT_FORM_TEXTS.number}
      optional={!current || current.number === null}
      description={help}
      render={({ field, controlProps }) => (
        <SuggestedNumberInput
          {...controlProps}
          ref={field.ref}
          name={field.name}
          value={field.value}
          suggested={current === null && !touched}
          onChange={(event) => {
            if (!form.getValues("numberTouched")) form.setValue("numberTouched", true, { shouldDirty: true });
            field.onChange(event.target.value);
          }}
          onBlur={field.onBlur}
          maxLength={NUMBER_MAX_LENGTH}
          autoComplete="off"
          placeholder={searching ? CONTRACT_FORM_TEXTS.numberSearching : undefined}
          className="tabular-nums md:max-w-60 max-md:h-11"
        />
      )}
    />
  );
}

function BrokerDateError({ form }: { form: ContractForm }) {
  const { errors } = useFormState({ control: form.control, name: "brokerDueOn" });
  const message = errors.brokerDueOn?.message;
  return message ? <FieldErrorMessage id="erro-data-corretor" message={message} /> : null;
}

function useContractSteps({
  form,
  current,
  locks,
  today,
  note = null,
  onAnnounce,
}: {
  form: ContractForm;
  current: Contract | null;
  locks: Locks;
  today: string;
  note?: PurchaseDraft | null;
  onAnnounce: (text: string) => void;
}): StepDefinition<ContractFormInput>[] {
  const queryClient = useQueryClient();
  const editing = current !== null;
  const canReadProducts = useCan("product:read");
  const canReadHarvests = useCan("harvest:read");
  const isFarm = useActiveCompany()?.company.kind === "farm";
  const values = useWatch({ control: form.control });
  const kind = values.kind ?? null;
  const byValue = values.basis === "value";
  const pricing = pricingOf(values);
  const modality = values.modality ?? null;
  const term = values.term ?? null;
  const product = values.product ?? null;
  const productQuery = useQuery({
    ...productQueryOptions(product ?? ""),
    enabled: product !== null && canReadProducts,
    retry: false,
  });
  const crop = productQuery.data?.subcategory ?? null;
  const harvests = useQuery({
    ...harvestListQueryOptions({ per_page: HARVEST_PAGE_SIZE, crop: crop ?? "" }),
    enabled: crop !== null && canReadHarvests,
  });
  const inProgressHarvests = (harvests.data?.data ?? []).filter((harvest) => inProgress(harvest, today));
  const suggestion = inProgressHarvests.length === 1 ? (inProgressHarvests[0] ?? null) : null;
  const suggestedFor = useRef<string | null>(
    !editing && values.harvest ? (values.product ?? "") : null,
  );
  const nextNumber = useNextContractNumber(editing ? null : kind);
  const barterLocked = editing && locks.terms;
  const barterChoice = useBarterChoice(form, current, barterLocked);
  const numberTouched = values.numberTouched ?? false;

  const partnerMissing = useMissingPartner(editing ? null : (values.partner ?? null));
  const productMissing = useMissingProduct(editing ? null : product);
  const harvestMissing = useMissingHarvest(editing ? null : (values.harvest ?? null));

  useEffect(() => {
    if (partnerMissing && form.getValues("partner") !== null) form.setValue("partner", null);
  }, [partnerMissing, form]);

  useEffect(() => {
    if (!productMissing || form.getValues("product") === null) return;
    form.setValue("product", null);
    form.setValue("harvest", null);
  }, [productMissing, form]);

  useEffect(() => {
    if (harvestMissing && form.getValues("harvest") !== null) form.setValue("harvest", null);
  }, [harvestMissing, form]);

  const chosenHarvest = (harvests.data?.data ?? []).find((harvest) => harvest.id === values.harvest) ?? null;
  useEffect(() => {
    if (editing || !chosenHarvest || form.getValues("deliveryUntil") !== "") return;
    form.setValue("deliveryUntil", deliveryEndOf(chosenHarvest, form.getValues("deliveryFrom")));
  }, [editing, chosenHarvest, form]);

  useEffect(() => {
    if (editing || !suggestion || product === null || suggestedFor.current === product) return;
    if (harvests.isPending) return;
    suggestedFor.current = product;
    if (form.getValues("harvest") !== null) return;
    form.setValue("harvest", suggestion.id);
    if (form.getValues("deliveryUntil") === "") {
      form.setValue("deliveryUntil", deliveryEndOf(suggestion, form.getValues("deliveryFrom")));
    }
  }, [editing, suggestion, product, harvests.isPending, form]);

  useEffect(() => {
    const next = nextNumber.data;
    if (editing || kind === null || next === undefined || form.getValues("numberTouched")) return;
    if (form.getValues("number") === next && form.getValues("numberSuggestion") === next) return;
    form.setValue("number", next);
    form.setValue("numberSuggestion", next);
    onAnnounce(suggestedNumberText(next));
  }, [editing, kind, nextNumber.data, form, onAnnounce]);

  const changeKind = (next: string) => {
    if (!isContractKind(next)) return;
    const before = form.getValues("kind");
    form.setValue("partner", null);
    form.setValue("premium", 0);
    if (!form.getValues("numberTouched")) {
      form.setValue("number", "");
      form.setValue("numberSuggestion", "");
    }
    if (needsPremium(next, pricingOf({ ...form.getValues(), kind: next }))) onAnnounce(CONTRACT_FORM_TEXTS.premiumShown);
    if (before === "sale" && next === "purchase") onAnnounce(CONTRACT_QUALITY_TEXTS.hidden);
    if (before === "purchase" && next === "sale") onAnnounce(CONTRACT_QUALITY_TEXTS.shown);
  };

  const changeBasis = (next: string) => {
    if (next !== "value") {
      onAnnounce(CONTRACT_FORM_TEXTS.quantityShown);
      return;
    }
    const notices: string[] = [];
    if (isFarm) form.setValue("loadPrice", "fixed");
    if (form.getValues("barter").length > 0) {
      form.setValue("barter", [], { shouldDirty: true });
      notices.push(CONTRACT_FORM_TEXTS.barterNeedsQuantity);
    }
    if (form.getValues("modality") === "on_fixation") {
      form.setValue("modality", null);
      notices.push(CONTRACT_FORM_TEXTS.modalityCleared);
    }
    onAnnounce(notices.length > 0 ? notices.join(" ") : CONTRACT_FORM_TEXTS.valueShown);
  };

  const changeLoadPrice = (next: string) =>
    onAnnounce(next === "fixed" ? CONTRACT_FORM_TEXTS.priceShown : CONTRACT_FORM_TEXTS.premiumShown);

  const changePricing = (next: string) => {
    if (!isPricing(next)) return;
    if (next === "to_be_fixed" && form.getValues("barter").length > 0) {
      form.setValue("barter", [], { shouldDirty: true });
      onAnnounce(BARTER_TEXTS.pricingCleared);
    }
    if (next === "fixed" && form.getValues("modality") === "on_fixation") {
      form.setValue("modality", null);
      onAnnounce(CONTRACT_FORM_TEXTS.modalityCleared);
    } else if (needsPremium(form.getValues("kind"), next)) {
      onAnnounce(CONTRACT_FORM_TEXTS.premiumShown);
    }
  };

  const changeModality = (next: string) => {
    if (!isPaymentModality(next)) return;
    if (next === "on_fixation" && form.getValues("days").trim() === "") form.setValue("days", "0");
    if (next === "on_fixation") form.setValue("dueOn", "");
    if (next === "on_delivery") {
      form.setValue("days", "");
      form.setValue("dueOn", "");
    }
  };

  const changeTerm = (next: string) => {
    if (next === "days") form.setValue("dueOn", "");
    if (next === "date") form.setValue("days", "");
  };

  const partnerLabel = kind ? CONTRACT_KIND_TEXTS[kind].partner : CONTRACT_FORM_TEXTS.partner;
  const operationWord =
    kind === "sale" && pricing === "to_be_fixed" ? "fixação" : kind ? CONTRACT_KIND_TEXTS[kind].operation : "operação";
  const showDays = needsDays(modality, term);
  const showDueOn = modality === "term" && term === "date";
  const baseSentence = formSentence(values);
  const sentence =
    kind === "sale" && barterChoice.sacks !== null && barterChoice.cash !== null
      ? barterSentence(barterChoice.sacks, barterChoice.cash, baseSentence)
      : baseSentence;
  const fixedDate = modality === "term" && term === "date" && sentence !== null;
  const harvestEditable = !editing || !locks.harvest;
  const harvestHint = (type: string) =>
    type === "harvest_crop_mismatch" && crop ? `Escolha uma safra de ${cropLabel(crop)}.` : null;
  const issuerText = note ? noteProducerText(note, values.partner ?? null) : null;
  const noteProduct = note ? noteProductText(note, product) : null;
  const noteQuantity = note ? noteQuantityText(note) : null;
  const noteTotal =
    note && !byValue && pricing === "fixed" && typeof values.quantity === "number" && typeof values.price === "number"
      ? noteTotalText(note.note, valueOf(values.quantity, values.price), "este contrato")
      : null;
  const dateLocked = fixedDateLocked(current, { broker: values.broker ?? null, rateKind: values.rateKind ?? "per_sack" });

  const numberField = (
    <NumberField
      form={form}
      current={current}
      searching={!editing && kind !== null && !numberTouched && nextNumber.isFetching && (values.number ?? "") === ""}
      failed={!editing && nextNumber.isError}
    />
  );

  const kindPartnerProduct = current ? (
    <Locked reason={CONTRACT_FORM_TEXTS.neverChanges}>
      <LabeledValue label={CONTRACT_FORM_TEXTS.kind} value={CONTRACT_KIND_TEXTS[kindOfContract(current.kind)].badge} />
      <LabeledValue
        label={CONTRACT_KIND_TEXTS[kindOfContract(current.kind)].partner}
        value={current.partner_name ?? REMOVED_PARTNER_LABEL}
      />
      <LabeledValue label={CONTRACT_FORM_TEXTS.product} value={current.product_name ?? REMOVED_PRODUCT_LABEL} />
    </Locked>
  ) : null;

  const harvestField = harvestEditable ? (
    <FormField
      control={form.control}
      name="harvest"
      label={CONTRACT_FORM_TEXTS.harvest}
      errorHint={harvestHint}
      description={
        product === null
          ? CONTRACT_FORM_TEXTS.productFirst
          : suggestion && values.harvest === suggestion.id && !editing
            ? CONTRACT_FORM_TEXTS.suggested
            : undefined
      }
      render={({ field, controlProps }) => (
        <HarvestSelect
          {...controlProps}
          ref={field.ref}
          crop={crop}
          value={field.value}
          disabled={product === null || (canReadProducts && crop === null && productQuery.isPending)}
          onChange={(next, harvest) => {
            field.onChange(next);
            if (harvest && (form.getValues("deliveryUntil") === "" || !form.getFieldState("deliveryUntil").isDirty)) {
              form.setValue("deliveryUntil", deliveryEndOf(harvest, form.getValues("deliveryFrom")));
            }
          }}
          onBlur={field.onBlur}
        />
      )}
    />
  ) : current ? (
    <Locked reason={byValue ? CONTRACT_FORM_TEXTS.loadsLocked : CONTRACT_FORM_TEXTS.harvestLocked}>
      <LabeledValue label={CONTRACT_FORM_TEXTS.harvest} value={current.harvest_name} />
    </Locked>
  ) : null;

  const aboutStep = (
    <>
      {current ? (
        <>
          {kindPartnerProduct}
          {numberField}
          <div className="grid grid-cols-1 gap-4 *:min-w-0 md:grid-cols-2">{harvestField}</div>
          <ContractBuyersSection form={form} current={current} onAnnounce={onAnnounce} />
        </>
      ) : (
        <>
          {isFarm ? null : note ? (
            <LabeledValueList>
              <LabeledValue label={CONTRACT_FORM_TEXTS.kind} value={CONTRACT_KIND_TEXTS.purchase.badge} />
            </LabeledValueList>
          ) : (
            <RadioField
              control={form.control}
              name="kind"
              legend={CONTRACT_FORM_TEXTS.kind}
              options={CONTRACT_KINDS.map((each) => ({
                value: each,
                label: CONTRACT_KIND_TEXTS[each].badge,
                description: CONTRACT_KIND_TEXTS[each].explanation,
              }))}
              onValueChange={changeKind}
            />
          )}
          {numberField}
          <div className="grid grid-cols-1 gap-4 *:min-w-0 md:grid-cols-2">
            <FormField
              control={form.control}
              name="partner"
              label={partnerLabel}
              note={
                note && issuerText ? (
                  <NoteIssuerLine
                    noteId={note.note.id}
                    text={issuerText}
                    unknown={note.producer === null && values.partner == null}
                    returnTo={contractFromNotePath(note.note.id)}
                  />
                ) : undefined
              }
              render={({ field, controlProps }) => (
                <PartnerCombobox
                  {...controlProps}
                  ref={field.ref}
                  value={field.value}
                  onChange={(next, record) => {
                    if (next !== field.value && form.getValues("barter").length > 0) {
                      form.setValue("barter", [], { shouldDirty: true });
                      onAnnounce(BARTER_TEXTS.otherSupplier);
                    }
                    const buyers = form.getValues("buyers");
                    if (next !== null && buyers.includes(next)) {
                      form.setValue("buyers", buyers.filter((id) => id !== next), { shouldDirty: true });
                      onAnnounce(BUYERS_TEXTS.principalOut(record?.name ?? REMOVED_PARTNER_LABEL));
                    }
                    field.onChange(next);
                  }}
                  onBlur={field.onBlur}
                  createInNewTab={note !== null}
                />
              )}
            />
            <div className="flex flex-col gap-2">
              <FormField
                control={form.control}
                name="product"
                label={CONTRACT_FORM_TEXTS.product}
                note={noteProduct ? <span className="wrap-anywhere">{noteProduct}</span> : undefined}
                render={({ field, controlProps }) => (
                  <ProductCombobox
                    {...controlProps}
                    ref={field.ref}
                    category={GRAIN_CATEGORY}
                    value={field.value}
                    onChange={(next, record) => {
                      if (record) queryClient.setQueryData(productKeys.detail(record.id), record);
                      if (next !== field.value) form.setValue("harvest", null);
                      field.onChange(next);
                    }}
                    onBlur={field.onBlur}
                  />
                )}
              />
              {note ? <SimilarContractsWarning partnerId={values.partner ?? null} productId={product} /> : null}
            </div>
            {harvestField}
          </div>
          <ContractBuyersSection form={form} current={current} onAnnounce={onAnnounce} />
        </>
      )}
    </>
  );

  const quantityField = (
    <FormField
      control={form.control}
      name="quantity"
      label={CONTRACT_FORM_TEXTS.quantity}
      description={editing && locks.minQuantity > 0 ? `Pelo menos ${sacks(locks.minQuantity)}.` : undefined}
      note={noteQuantity ? <span className="wrap-anywhere">{noteQuantity}</span> : undefined}
      render={({ field, controlProps }) => (
        <QuantityInput
          {...controlProps}
          ref={field.ref}
          name={field.name}
          value={field.value}
          onChange={field.onChange}
          onBlur={field.onBlur}
          unit={values.unit ?? "sc"}
          units={QUANTITY_UNITS}
          onUnitChange={(unit) => form.setValue("unit", unit === "kg" ? "kg" : "sc")}
        />
      )}
    />
  );

  const delivered = current?.delivered_value ?? 0;
  const valueField = (
    <FormField
      control={form.control}
      name="agreedValue"
      label={BY_VALUE_TEXTS.value}
      description={delivered > 0 ? `Pelo menos ${formatMoney(delivered)}: é o que já foi entregue.` : undefined}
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
  );

  const priceChoice = !byValue ? (
    <RadioField
      control={form.control}
      name="pricing"
      legend={CONTRACT_FORM_TEXTS.price}
      options={PRICINGS.map((each) => ({
        value: each,
        label: PRICING_TEXTS[each].label,
        description: PRICING_TEXTS[each].line,
      }))}
      onValueChange={changePricing}
      className="sm:grid-cols-2"
    />
  ) : isFarm ? (
    <p className="text-sm">{CONTRACT_FORM_TEXTS.farmLoadPrice}</p>
  ) : (
    <RadioField
      control={form.control}
      name="loadPrice"
      legend={BY_VALUE_TEXTS.loadPrice}
      options={LOAD_PRICES.map((each) => ({
        value: each,
        label: LOAD_PRICE_TEXTS[each].label,
        description: LOAD_PRICE_TEXTS[each].line,
      }))}
      onValueChange={changeLoadPrice}
      className="sm:grid-cols-2"
    />
  );

  const priceSection =
    current && locks.terms ? (
      byValue ? (
        <Locked reason={CONTRACT_FORM_TEXTS.loadsLocked}>
          <LabeledValue label={BY_VALUE_TEXTS.basis} value={BASIS_TEXTS.value} />
          <LabeledValue label={BY_VALUE_TEXTS.loadPrice} value={<ContractPrice contract={current} />} />
        </Locked>
      ) : (
        <Locked reason={CONTRACT_FORM_TEXTS.termsLocked}>
          <LabeledValue label={CONTRACT_FORM_TEXTS.price} value={<ContractPrice contract={current} />} />
        </Locked>
      )
    ) : (
      <>
        {priceChoice}
        {pricing === "fixed" ? (
          <FormField
            control={form.control}
            name="price"
            label={CONTRACT_FORM_TEXTS.pricePerSack}
            render={({ field, controlProps }) => (
              <MoneyInput
                {...controlProps}
                ref={field.ref}
                name={field.name}
                value={field.value}
                onChange={field.onChange}
                onBlur={field.onBlur}
                suffix={CONTRACT_FORM_TEXTS.per}
                className="md:max-w-60"
              />
            )}
          />
        ) : null}
        {needsPremium(kind, pricing) ? (
          <FormField
            control={form.control}
            name="premium"
            label={
              byValue ? (
                CONTRACT_FORM_TEXTS.premiumByValue
              ) : (
                <>
                  {CONTRACT_FORM_TEXTS.premium}
                  <span className="sr-only">{` (${CONTRACT_FORM_TEXTS.per})`}</span>
                </>
              )
            }
            description={byValue ? undefined : CONTRACT_FORM_TEXTS.premiumHelp}
            render={({ field, controlProps }) => (
              <MoneyInput
                {...controlProps}
                ref={field.ref}
                name={field.name}
                value={field.value}
                onChange={field.onChange}
                onBlur={field.onBlur}
                suffix={CONTRACT_FORM_TEXTS.per}
                className="md:max-w-60"
              />
            )}
          />
        ) : null}
      </>
    );

  const modalityField =
    current && locks.terms ? (
      <Locked reason={byValue ? CONTRACT_FORM_TEXTS.loadsLocked : CONTRACT_FORM_TEXTS.termsLocked}>
        <LabeledValue
          label={CONTRACT_FORM_TEXTS.modality}
          value={
            isPaymentModality(current.payment_modality)
              ? MODALITY_TEXTS[current.payment_modality].label
              : current.payment_modality
          }
        />
      </Locked>
    ) : (
      <RadioField
        control={form.control}
        name="modality"
        legend={CONTRACT_FORM_TEXTS.modality}
        options={PAYMENT_MODALITIES.filter((each) => !byValue || each !== "on_fixation").map((each) => {
          const unavailable = each === "on_fixation" && pricing === "fixed";
          return {
            value: each,
            label: MODALITY_TEXTS[each].label,
            description: unavailable ? CONTRACT_FORM_TEXTS.onlyToBeFixed : MODALITY_TEXTS[each].line,
            disabled: unavailable,
          };
        })}
        onValueChange={changeModality}
        className="md:grid-cols-3"
      />
    );

  const paymentStep = (
    <>
      {modalityField}
      {modality === "term" ? (
        <RadioField
          control={form.control}
          name="term"
          legend={CONTRACT_FORM_TEXTS.term}
          options={[
            { value: "days", label: `Dias depois de cada ${operationWord}` },
            { value: "date", label: CONTRACT_FORM_TEXTS.dateOption },
          ]}
          onValueChange={changeTerm}
          className="sm:grid-cols-2"
        />
      ) : null}
      {showDays ? (
        <FormField
          control={form.control}
          name="days"
          label={CONTRACT_FORM_TEXTS.days}
          description={editing ? CONTRACT_FORM_TEXTS.termHelp : undefined}
          render={({ field, controlProps }) => (
            <InputGroup className="md:max-w-40">
              <NumberTextInput
                {...controlProps}
                ref={field.ref}
                name={field.name}
                value={field.value}
                sanitize={(text) => text.replace(/[^\d,.-]/g, "")}
                onChange={field.onChange}
                onBlur={field.onBlur}
                inputMode="numeric"
                className="text-right tabular-nums max-md:h-11"
                grouped
              />
              <InputGroupAddon align="inline-end">
                <InputGroupText>{CONTRACT_FORM_TEXTS.daysUnit}</InputGroupText>
              </InputGroupAddon>
            </InputGroup>
          )}
        />
      ) : null}
      {showDueOn ? (
        <FormField
          control={form.control}
          name="dueOn"
          label={CONTRACT_FORM_TEXTS.dueOn}
          description={editing ? CONTRACT_FORM_TEXTS.termHelp : undefined}
          render={({ field, controlProps }) => (
            <DateInput
              {...controlProps}
              ref={field.ref}
              name={field.name}
              value={field.value}
              onChange={field.onChange}
              onBlur={field.onBlur}
              className="md:max-w-60"
            />
          )}
        />
      ) : null}
      <PaymentSentence sentence={sentence} fixedDate={fixedDate} />
    </>
  );

  const deliveryStep = (
    <>
      <div className="grid grid-cols-1 gap-4 *:min-w-0 md:grid-cols-2">
        <FormField
          control={form.control}
          name="deliveryFrom"
          label={CONTRACT_FORM_TEXTS.from}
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
          name="deliveryUntil"
          label={CONTRACT_FORM_TEXTS.until}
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
      </div>
      <FormField
        control={form.control}
        name="notes"
        label={CONTRACT_FORM_TEXTS.notes}
        optional
        render={({ field, controlProps }) => (
          <Textarea
            {...controlProps}
            ref={field.ref}
            name={field.name}
            value={field.value}
            onChange={field.onChange}
            onBlur={field.onBlur}
            rows={3}
          />
        )}
      />
    </>
  );

  const brokerClosed = current !== null && !current.brokerage && hasStarted(current);

  const extrasStep = (
    <>
      {brokerClosed ? (
        <p className="text-sm text-muted-foreground">{CONTRACT_FORM_TEXTS.noNewBroker}</p>
      ) : (
        <ContractBrokerFields form={form} current={current} onAnnounce={onAnnounce} />
      )}
      {dateLocked ? <BrokerDateError form={form} /> : null}
      {kind === "sale" ? <ContractQualityFields form={form} /> : null}
    </>
  );

  return [
    {
      id: "contrato",
      title: CONTRACT_FORM_TEXTS.about,
      fields: editing
        ? ["number", "harvest", "buyers"]
        : [...(isFarm ? [] : (["kind"] as const)), "number", "partner", "product", "harvest", "buyers"],
      render: () => aboutStep,
    },
    {
      id: "quantidade-e-preco",
      title: CONTRACT_FORM_TEXTS.quantityAndPrice,
      fields: ["basis", "quantity", "agreedValue", "pricing", "loadPrice", "price", "premium"],
      render: () => (
        <>
          {CONTRACTS_BY_VALUE_OFFERED && !locks.terms ? (
            <RadioField
              control={form.control}
              name="basis"
              legend={BY_VALUE_TEXTS.basis}
              options={CONTRACT_BASES.map((each) => ({ value: each, label: BASIS_TEXTS[each] }))}
              onValueChange={changeBasis}
              className="sm:grid-cols-2"
            />
          ) : null}
          <div className="grid grid-cols-1 gap-4 *:min-w-0 md:grid-cols-2">{byValue ? valueField : quantityField}</div>
          {priceSection}
          {noteTotal ? (
            <p className="flex items-start gap-1.5 text-sm tabular-nums">
              <TriangleAlert aria-hidden="true" className="mt-0.5 size-4 shrink-0 text-warning" />
              {noteTotal}
            </p>
          ) : null}
        </>
      ),
    },
    {
      id: "pagamento",
      title: CONTRACT_FORM_TEXTS.payment,
      fields: ["modality", "term", "days", "dueOn"],
      render: () => paymentStep,
    },
    {
      id: "troca",
      title: BARTER_TEXTS.title,
      optional: true,
      appliesWhen: (each) => each.kind === "sale" && each.basis !== "value",
      fields: ["barter"],
      render: () => (
        <ContractBarterFields form={form} current={current} locked={barterLocked} choice={barterChoice} />
      ),
    },
    {
      id: "entrega",
      title: CONTRACT_FORM_TEXTS.delivery,
      fields: ["deliveryFrom", "deliveryUntil", "notes"],
      render: () => deliveryStep,
    },
    {
      id: "corretor",
      title: kind === "purchase" ? CONTRACT_FORM_TEXTS.extrasPurchase : CONTRACT_FORM_TEXTS.extrasSale,
      optional: true,
      fields: ["broker", "rateKind", "ratePerSack", "ratePercent", "rateFixed", "brokerDueOn", "qualityItems"],
      render: () => extrasStep,
    },
  ];
}

function useRefreshPickers() {
  const queryClient = useQueryClient();
  return () => {
    void queryClient.invalidateQueries({ queryKey: partnerKeys.all });
    void queryClient.invalidateQueries({ queryKey: productKeys.all });
    void queryClient.invalidateQueries({ queryKey: harvestKeys.all });
  };
}

function useRefreshBarter() {
  const queryClient = useQueryClient();
  return () => void queryClient.invalidateQueries({ queryKey: inputPurchaseKeys.lists() });
}

function needsPickerRefresh(error: unknown): boolean {
  return (
    isApiError(error) &&
    (error.status === 404 || error.code === "harvest_crop_mismatch" || error.code === "product_not_grain")
  );
}

function Announcer({ text }: { text: string }) {
  return (
    <p aria-live="polite" className="sr-only">
      {text}
    </p>
  );
}

function useAnnouncer() {
  const [announcement, setAnnouncement] = useState("");
  const announce = useCallback(
    (text: string) => setAnnouncement((previous) => (previous === text ? `${text} ` : text)),
    [],
  );
  return { announcement, announce };
}

function OpeningFocus({ form, onDone }: { form: ContractForm; onDone: () => void }) {
  const mark = useRef<HTMLSpanElement>(null);
  const focus = useEffectEvent(() => {
    const empty = (["partner", "product"] as const).find((name) => form.getValues(name) === null);
    if (empty) form.setFocus(empty);
    else mark.current?.closest("section")?.querySelector<HTMLElement>("h2")?.focus();
    onDone();
  });
  useEffect(() => {
    const timer = window.setTimeout(() => focus(), 0);
    return () => window.clearTimeout(timer);
  }, []);
  return <span ref={mark} hidden />;
}

function ContractCreateForm({ prefill, hasPreset }: { prefill: Prefill; hasPreset: boolean }) {
  const note = prefill.note ?? null;
  const appRouter = useRouter();
  const router = useFormRouter();
  const [nothingSaved, setNothingSaved] = useState(true);
  const [focused, setFocused] = useState(false);
  const { form, today, locks } = useContractFormModel({ kind: "create", prefill });
  const register = useRegisterContract();
  const { companyId, renew: renewKey } = useRegisterKey(REGISTER_CONTRACT_PATH);
  const outcome = useRegisterOutcome();
  const answerLost = useRef(false);
  const canReadContracts = useCan("contract:read");
  const leavePath = canReadContracts ? COMMERCIAL_PATHS.contracts : "/";
  const cancelPath = note ? invoicePath(note.note.id) : leavePath;
  const refreshPickers = useRefreshPickers();
  const refreshBarter = useRefreshBarter();
  const canReadPartners = useCan("partner:read");
  const canReadProducts = useCan("product:read");
  const canReadHarvests = useCan("harvest:read");
  const { announcement, announce } = useAnnouncer();
  const rateKind = useWatch({ control: form.control, name: "rateKind" });
  const basis = useWatch({ control: form.control, name: "basis" });
  const steps = useContractSteps({ form, current: null, locks, today, note, onAnnounce: announce }).map((step, index, all) =>
    index < all.length - 1
      ? index > 0 || !note
        ? step
        : {
            ...step,
            render: (context: StepRenderContext) => (
              <>
                {step.render(context)}
                {focused ? null : <OpeningFocus form={form} onDone={() => setFocused(true)} />}
              </>
            ),
          }
      : {
          ...step,
          render: (context: StepRenderContext) => (
            <>
              <EarlierRecordActions
                href={canReadContracts ? COMMERCIAL_PATHS.contracts : undefined}
                label="Ver contratos"
                onRegisterAsNew={() => {
                  renewKey();
                  answerLost.current = false;
                }}
              />
              {step.render(context)}
            </>
          ),
        },
  );
  const blockers = [
    ...(!canReadPartners ? [PARTNERS_NO_PERMISSION] : []),
    ...(!canReadProducts ? [PRODUCTS_NO_PERMISSION] : []),
    ...(!canReadHarvests ? [HARVESTS_NO_PERMISSION] : []),
  ];

  return (
    <div className="flex flex-col gap-6">
      <Announcer text={announcement} />
      {note ? <NoteNotice draft={note} ticket={null} nothingSaved={nothingSaved} forContract /> : null}
      <InfoNotice messages={blockers} />
      <StepForm
        form={form}
        steps={steps}
        mode="steps"
        formId={note ? `${CONTRACT_FORM_ID}:nota:${note.note.id}` : CONTRACT_FORM_ID}
        draftVersion={CONTRACT_DRAFT_VERSION}
        hasPreset={hasPreset}
        filledByForm={["number", "numberSuggestion", "harvest", "deliveryUntil"]}
        submitLabel={CONTRACT_FORM_TEXTS.submit}
        pendingLabel={CONTRACT_FORM_TEXTS.submitting}
        apiErrors={contractApiErrors(isRateKind(rateKind) ? rateKind : "per_sack", basis === "value")}
        submitDisabled={blockers.length > 0}
        onCancel={() => router.push(cancelPath)}
        onSubmit={async (values) => {
          let saved: { contract: Contract; alreadySaved: boolean };
          const body = registerBody(values);
          try {
            saved = await register.mutateAsync({ ...body, answerLost: answerLost.current });
          } catch (error) {
            if (needsPickerRefresh(error)) refreshPickers();
            if (body.barter) refreshBarter();
            if (isFirstAnswerLost(error)) {
              answerLost.current = true;
              setNothingSaved(false);
            }
            if (outcome.refusedAfterLeaving(error)) throw new ApiError({ status: 422, code: RENEWED_CODE, message: "" });
            throw withQualityPath(error);
          }
          setNothingSaved(false);
          outcome.saved(saved.alreadySaved, registeredText(saved.contract.number));
          const activeCompanyId = getActiveCompanyId();
          const companyChanged = Boolean(activeCompanyId) && activeCompanyId !== companyId;
          if (companyChanged) {
            router.push(leavePath);
            return;
          }
          const next = canReadContracts ? contractPath(saved.contract.id) : cancelPath;
          if (!note) router.push(next);
          else if (!outcome.hasLeft()) appRouter.replace(next);
        }}
      />
    </div>
  );
}

const BLOCKING_CODES = ["contract_in_use", "contract_linked", "conflict", "contract_closed"];

function brokerDateText(month: string): string {
  return `O mês ${formatYearMonth(month)} está fechado no financeiro. Informe outra data para pagar o novo corretor.`;
}

function brokerRefusal(
  error: unknown,
  { mayChoose, newDueOn }: { mayChoose: boolean; newDueOn: string | null | undefined },
): unknown {
  if (!isApiError(error)) return error;
  const { status, code, field, message } = error;
  const month = periodLockOf(error)?.month;
  if (month && newDueOn?.startsWith(month)) {
    return new ApiError({ status, code: "invalid", field: "brokerage.due_on", message: brokerDateText(month) });
  }
  if (mayChoose && field === "brokerage_leftover") return new ApiError({ status: 409, code: "conflict", message });
  if (field !== "keeps" && field !== "passes") return error;
  return new ApiError({ status, code, field, message: `${message} ${CONTRACT_FORM_TEXTS.leftoverChanged}` });
}

function hasStarted(contract: Contract): boolean {
  return contract.delivered > 0 || contract.fixed > 0 || Boolean(contract.barter) || Boolean(contract.shortfall);
}

function removalText(brokerage: ContractBrokerage, canReadCommissions: boolean): string {
  if (!canReadCommissions) return CONTRACT_FORM_TEXTS.removeBrokerUnknown;
  if (brokerage.title_has_settlements) return CONTRACT_FORM_TEXTS.removeBrokerPaid;
  return CONTRACT_FORM_TEXTS.removeBrokerText;
}

function asksRemoval(brokerage: ContractBrokerage, canReadCommissions: boolean): boolean {
  return !canReadCommissions || (brokerage.commissions_total ?? 0) > 0;
}

function ContractEditForm({ contract, onRefresh }: { contract: Contract; onRefresh: () => Promise<Contract> }) {
  const router = useFormRouter();
  const [current, setCurrent] = useState(contract);
  const { form, today, locks } = useContractFormModel({ kind: "edit", contract: current });
  const update = useUpdateContract(current.id);
  const refreshPickers = useRefreshPickers();
  const refreshBarter = useRefreshBarter();
  const canReadHarvests = useCan("harvest:read");
  const canReadCommissions = useCan("commission:read");
  const { announcement, announce } = useAnnouncer();
  const rateKind = useWatch({ control: form.control, name: "rateKind" });
  const basis = useWatch({ control: form.control, name: "basis" });
  const steps = useContractSteps({ form, current, locks, today, onAnnounce: announce });
  const [blocking, setBlocking] = useState<string | null>(null);
  const [removal, setRemoval] = useState<{ resolve: (confirmed: boolean) => void } | null>(null);
  const [leftover, setLeftover] = useState<{
    newCommission: string | null;
    resolve: (answer: Leftover) => void;
  } | null>(null);
  const canReadTitles = useCan("title:read");
  const blockers = !locks.harvest && !canReadHarvests ? [HARVESTS_NO_PERMISSION] : [];

  const refresh = async () => {
    const fresh = await onRefresh().catch(sayReadError);
    if (!fresh) return;
    setBlocking(null);
    setCurrent(fresh);
    form.reset(defaultsOf({ kind: "edit", contract: fresh }, today));
  };

  const [asking, setAsking] = useState<{ choice: BrokerChoice; resolve: (answer: BrokerAnswer) => void } | null>(null);
  const confirmRemoval = () => new Promise<boolean>((resolve) => setRemoval({ resolve }));

  const onSubmit = async (valid: ContractFormValues) => {
    setBlocking(null);
    const dateLocked = fixedDateLocked(current, {
      broker: valid.brokerage?.broker_id ?? null,
      rateKind: valid.brokerage?.rate.kind ?? "per_sack",
    });
    const body = contractChanges(current, valid, locks, { dateLocked });
    const mayChoose = canReadTitles && canReadCommissions;
    const paid = current.brokerage?.title_has_settlements && current.brokerage.title_id && mayChoose;
    const replacing = Boolean(body.brokerage?.broker_id && body.brokerage.broker_id !== current.brokerage?.broker_id);
    const choice = body.brokerage && current.brokerage ? brokerChoice(current.brokerage, body.brokerage) : null;
    if (body.brokerage && choice) {
      const answer = await new Promise<BrokerAnswer>((resolve) => setAsking({ choice, resolve }));
      setAsking(null);
      if (answer === null) throw new ApiError({ status: 0, code: REMOVAL_KEPT, message: "" });
      body.brokerage.applies_to = answer.appliesTo;
      if (answer.previousDueOn) body.brokerage.previous_due_on = answer.previousDueOn;
    }
    if (paid && (body.brokerage === null || replacing)) {
      const next = replacing ? valid.brokerage : null;
      const newCommission = next && rateInWords(next.rate, current.kind, Boolean(next.on_net));
      const answer = await new Promise<Leftover>((resolve) => setLeftover({ newCommission, resolve }));
      setLeftover(null);
      if (answer === null) throw new ApiError({ status: 0, code: REMOVAL_KEPT, message: "" });
      if (answer !== "keep") body.brokerage_leftover = answer;
    } else if (body.brokerage === null && current.brokerage && asksRemoval(current.brokerage, canReadCommissions)) {
      if (!(await confirmRemoval())) {
        throw new ApiError({ status: 0, code: REMOVAL_KEPT, message: "" });
      }
    }
    if (Object.keys(body).length > 0) {
      try {
        await update.mutateAsync(body);
      } catch (failure) {
        const newDueOn = replacing && body.brokerage?.applies_to !== "unpaid" ? body.brokerage?.due_on : null;
        const error = brokerRefusal(failure, { mayChoose, newDueOn });
        if (needsPickerRefresh(error)) refreshPickers();
        if (body.barter) refreshBarter();
        if (isApiError(error) && BLOCKING_CODES.includes(error.code)) setBlocking(error.message);
        throw withQualityPath(error);
      }
    }
    notify.success(CONTRACT_FORM_TEXTS.saved);
    router.push(contractPath(current.id));
  };

  const brokerName = current.brokerage?.broker_name ?? REMOVED_PARTNER_LABEL;

  return (
    <div className="flex flex-col gap-6">
      <Announcer text={announcement} />
      {blocking ? (
        <RefreshAlert message={`${blocking} ${CONTRACT_FORM_TEXTS.lostOnRefresh}`} onRefresh={() => void refresh()} />
      ) : null}
      <InfoNotice messages={blockers} />
      <StepForm
        form={form}
        steps={steps}
        mode="page"
        formId={`${CONTRACT_FORM_ID}:${current.id}`}
        draftVersion={CONTRACT_DRAFT_VERSION}
        submitLabel={CONTRACT_FORM_TEXTS.save}
        pendingLabel={CONTRACT_FORM_TEXTS.saving}
        apiErrors={contractApiErrors(isRateKind(rateKind) ? rateKind : "per_sack", basis === "value")}
        submitDisabled={blockers.length > 0}
        errorSummary
        className="flex flex-col gap-6"
        onCancel={() => router.push(contractPath(current.id))}
        onSubmit={onSubmit}
      />
      {asking && current.brokerage ? (
        <BrokerChoiceDialog
          brokerage={current.brokerage}
          name={brokerName}
          choice={asking.choice}
          onAnswer={(appliesTo, previousDueOn) => asking.resolve(appliesTo && { appliesTo, previousDueOn })}
        />
      ) : null}
      {leftover && current.brokerage ? (
        <BrokerLeftoverDialog
          brokerage={current.brokerage}
          name={brokerName}
          newCommission={leftover.newCommission}
          onAnswer={leftover.resolve}
        />
      ) : null}
      {current.brokerage ? (
        <ConfirmDialog
          open={removal !== null}
          onOpenChange={(open) => {
            if (!open) {
              removal?.resolve(false);
              setRemoval(null);
            }
          }}
          title={`Tirar o corretor ${brokerName}?`}
          description={[
            removalText(current.brokerage, canReadCommissions),
            hasStarted(current) ? CONTRACT_FORM_TEXTS.removeBrokerStarted : "",
          ]
            .join(" ")
            .trim()}
          confirmLabel={CONTRACT_FORM_TEXTS.removeBrokerConfirm}
          onConfirm={() => {
            removal?.resolve(true);
          }}
        />
      ) : null}
    </div>
  );
}

function ContractReadOnly({ contract }: { contract: Contract }) {
  const router = useRouter();
  const kind = kindOfContract(contract.kind);
  const message =
    contract.status === "closed" && contract.closed_at
      ? `Este contrato foi encerrado em ${formatCalendarDate(brasiliaParts(contract.closed_at).date)}. Ele não pode mais ser alterado.`
      : contract.quantity === null && !CONTRACTS_BY_VALUE_OFFERED
        ? CONTRACT_FORM_TEXTS.byValueLocked
        : READ_ONLY_TEXT;
  return (
    <div className="flex flex-col gap-4">
      <Alert variant="info" role="status">
        <Info aria-hidden="true" />
        <AlertDescription>{message}</AlertDescription>
      </Alert>
      <LabeledValueList>
        <LabeledValue label={CONTRACT_FORM_TEXTS.kind} value={CONTRACT_KIND_TEXTS[kind].badge} />
        <LabeledValue
          label={CONTRACT_FORM_TEXTS.number}
          value={contract.number ?? <span className="text-muted-foreground">{NO_NUMBER_TEXT}</span>}
        />
        <LabeledValue label={CONTRACT_KIND_TEXTS[kind].partner} value={contract.partner_name ?? REMOVED_PARTNER_LABEL} />
        <LabeledValue label={CONTRACT_FORM_TEXTS.product} value={contract.product_name ?? REMOVED_PRODUCT_LABEL} />
        <LabeledValue label={CONTRACT_FORM_TEXTS.harvest} value={contract.harvest_name} />
        {contract.agreed_value != null ? (
          <LabeledValue label={BY_VALUE_TEXTS.value} value={<Money value={contract.agreed_value} />} />
        ) : (
          <LabeledValue
            label={CONTRACT_FORM_TEXTS.quantity}
            value={<Quantity value={contract.quantity} unit="sc" also="kg" layout="inline" />}
          />
        )}
        <LabeledValue
          label={contract.agreed_value != null ? BY_VALUE_TEXTS.loadPrice : CONTRACT_FORM_TEXTS.price}
          value={<ContractPrice contract={contract} />}
        />
        {contract.premium !== null && contract.agreed_value == null && kind === "purchase" ? (
          <LabeledValue label={CONTRACT_FORM_TEXTS.premium} value={<Money value={contract.premium} per="sc" />} />
        ) : null}
        <LabeledValue label={CONTRACT_FORM_TEXTS.payment} value={contractBarterSentence(contract)} />
        <LabeledValue
          label={CONTRACT_FORM_TEXTS.delivery}
          value={`${formatCalendarDate(contract.delivery_from)} a ${formatCalendarDate(contract.delivery_until)}`}
        />
        <LabeledValue
          label={CONTRACT_FORM_TEXTS.notes}
          value={contract.notes ? <span className="whitespace-pre-line wrap-anywhere">{contract.notes}</span> : null}
        />
        {contract.brokerage ? (
          <>
            <LabeledValue label={BROKER_TEXTS.broker} value={contract.brokerage.broker_name ?? REMOVED_PARTNER_LABEL} />
            <LabeledValue label="Comissão" value={rateText(contract.brokerage.rate, contract.kind, contract.brokerage.on_net)} />
            <LabeledValue
              label={BROKER_TEXTS.dueOn}
              value={contract.brokerage.due_on ? formatCalendarDate(contract.brokerage.due_on) : null}
            />
          </>
        ) : null}
        {kind === "sale" ? (
          <LabeledValue
            label={CONTRACT_QUALITY_TEXTS.legend}
            value={<QualityItemsList items={contract.quality_items} emptyText={CONTRACT_FORM_TEXTS.noStandard} />}
          />
        ) : null}
      </LabeledValueList>
      <div className="flex md:justify-end">
        <Button
          type="button"
          variant="outline"
          className="max-md:w-full"
          onClick={() => router.push(contractPath(contract.id))}
        >
          {CONTRACT_FORM_TEXTS.back}
        </Button>
      </div>
    </div>
  );
}

const LIST_STEP: BreadcrumbStep = { label: "Contratos", href: COMMERCIAL_PATHS.contracts };

function RemovedContractRedirect({ id }: { id: string }) {
  const router = useRouter();
  useEffect(() => {
    router.replace(contractPath(id));
  }, [router, id]);
  return <LoadingState />;
}

function ContractEdit({ id }: { id: string }) {
  const queryClient = useQueryClient();
  const contract = useContract(id);
  const isFarm = useActiveCompany()?.company.kind === "farm";
  const canUpdate = useCan("contract:update");

  if (contract.isPending) {
    return (
      <div className="mx-auto w-full max-w-2xl">
        <div className="pb-3">
          <PageBreadcrumb trail={[LIST_STEP]} current={CONTRACT_FORM_TEXTS.edit} />
        </div>
        <TitleSkeleton />
        <BlocksSkeleton blocks={6} />
      </div>
    );
  }
  if (contract.isLoadingError && isForbidden(contract.error)) return <ForbiddenState />;
  if (contract.error instanceof RemovedContractError) return <RemovedContractRedirect id={id} />;
  if (contract.isLoadingError && isNotFound(contract.error)) return <NotFoundState listName="contratos" listHref={COMMERCIAL_PATHS.contracts} />;
  if (isFarm && contract.data && kindOfContract(contract.data.kind) === "purchase") return <NotAvailableState />;
  if (!contract.data) {
    return (
      <div className="mx-auto w-full max-w-2xl">
        <PageHeader
          title={CONTRACT_FORM_TEXTS.edit}
          breadcrumb={<PageBreadcrumb trail={[LIST_STEP]} current={CONTRACT_FORM_TEXTS.edit} />}
        />
        <ErrorAlert message={errorMessage(contract.error)} onRetry={() => void contract.refetch()} />
      </div>
    );
  }
  const data = contract.data;
  const title = contractTitle(data);
  const partner = data.partner_name ?? REMOVED_PARTNER_LABEL;
  const editable = canUpdate && data.status === "open" && (data.quantity !== null || CONTRACTS_BY_VALUE_OFFERED);
  return (
    <div className="mx-auto w-full max-w-2xl">
      <DocumentTitle title={title} />
      <PageHeader
        title={title}
        breadcrumb={
          <PageBreadcrumb trail={[LIST_STEP, { label: partner, href: contractPath(data.id) }]} current={CONTRACT_FORM_TEXTS.edit} />
        }
      />
      {editable ? (
        <ContractEditForm
          key={data.id}
          contract={data}
          onRefresh={() => queryClient.fetchQuery({ ...contractQueryOptions(data.id), staleTime: 0 })}
        />
      ) : (
        <ContractReadOnly contract={data} />
      )}
    </div>
  );
}

const prefillParsers = {
  tipo: parseAsStringLiteral(CONTRACT_KINDS),
  parceiro: parseAsString,
  produto: parseAsString,
  safra: parseAsString,
  nota: parseAsString,
  etapa: parseAsInteger,
};

const USED_NOTE_TEXTS: Readonly<Record<string, string>> = {
  [NOTE_HAS_PURCHASE]: CONTRACT_FORM_TEXTS.usedNote,
  [NOTE_HAS_TITLE]: CONTRACT_FORM_TEXTS.billedNote,
};

function ContractFromNote({ noteId, newPartner }: { noteId: string; newPartner: string | null }) {
  const note = useQuery({
    ...purchaseDraftQueryOptions(noteId),
    retry: false,
    staleTime: 0,
    refetchOnWindowFocus: false,
    refetchOnReconnect: false,
  });
  if (!note.isFetchedAfterMount) return <LoadingState />;
  const draft = note.isSuccess ? note.data : null;
  if (draft?.future_delivery === "invoice") {
    const prefill: Prefill = {
      kind: "purchase",
      partner: draft.producer?.id ?? newPartner,
      product: draft.product?.id ?? null,
      harvest: null,
      note: draft,
    };
    return <ContractCreateForm prefill={prefill} hasPreset />;
  }
  if (isForbidden(note.error)) return <ForbiddenState headingLevel={2} />;
  const usedText = isApiError(note.error) ? USED_NOTE_TEXTS[note.error.code] : undefined;
  const error = draft
    ? new ApiError({ status: 422, code: "invalid", message: CONTRACT_FORM_TEXTS.notFutureDelivery })
    : note.error;
  return (
    <NoteNotOpened
      noteId={noteId}
      error={error}
      message={usedText}
      reading={note.isFetching}
      otherWay={
        usedText || (isApiError(error) && error.code === PERIOD_CLOSED)
          ? { href: COMMERCIAL_PATHS.newContract, label: CONTRACT_FORM_TEXTS.blank }
          : null
      }
      focused
      onRetry={() => void note.refetch()}
    />
  );
}

function ContractCreate() {
  const canReadContracts = useCan("contract:read");
  const canCreatePurchases = useCan("purchase:create");
  const canReadNotes = useCan("invoice:read");
  const [url, setUrl] = useQueryStates(prefillParsers);
  const isFarm = useActiveCompany()?.company.kind === "farm";
  const noteId = isFarm ? null : url.nota;
  const [prefill] = useState<Prefill>(() => ({
    kind: isFarm ? "sale" : url.tipo,
    partner: url.parceiro,
    product: url.produto,
    harvest: url.produto ? url.safra : null,
  }));
  const hasPreset = Boolean(prefill.kind || prefill.partner || prefill.product || prefill.harvest);
  const opensOnFirstStep = noteId !== null && url.etapa === null;
  useEffect(() => {
    if (opensOnFirstStep) void setUrl({ etapa: 1 });
  }, [opensOnFirstStep, setUrl]);
  if (noteId !== null && !(canCreatePurchases && canReadNotes)) return <ForbiddenState />;
  return (
    <div className="mx-auto w-full max-w-2xl">
      <PageHeader
        title={CONTRACT_FORM_TEXTS.newTitle}
        breadcrumb={<PageBreadcrumb trail={[canReadContracts ? LIST_STEP : { label: LIST_STEP.label }]} current={CONTRACT_FORM_TEXTS.newTitle} />}
      />
      {noteId !== null ? (
        <ContractFromNote key={noteId} noteId={noteId} newPartner={url.parceiro} />
      ) : (
        <ContractCreateForm prefill={prefill} hasPreset={hasPreset} />
      )}
    </div>
  );
}

export function ContractCreatePage() {
  const canCreate = useCan("contract:create");
  const companyId = useActiveCompany()?.company.id;
  return canCreate ? <ContractCreate key={companyId} /> : <ForbiddenState />;
}

export function ContractEditPage({ id }: { id: string }) {
  const canRead = useCan("contract:read");
  return canRead ? <ContractEdit id={id} /> : <ForbiddenState />;
}
