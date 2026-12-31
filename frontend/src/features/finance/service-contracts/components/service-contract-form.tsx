"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { Info } from "lucide-react";
import Link from "next/link";
import { parseAsString, useQueryStates } from "nuqs";
import { useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { useForm, useWatch, type UseFormReturn } from "react-hook-form";

import { DateInput } from "@/components/shared/date-input";
import { DocumentTitle } from "@/components/shared/document-title";
import { EarlierRecordActions } from "@/components/shared/earlier-record-actions";
import { ErrorAlert } from "@/components/shared/error-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { FormField } from "@/components/shared/form-field";
import { GrainMerchantOnly } from "@/components/shared/grain-merchant-only";
import { HARVEST_PAGE_SIZE, HARVESTS_NO_PERMISSION, HarvestSelect } from "@/components/shared/harvest-select";
import { LabeledValue, LabeledValueList } from "@/components/shared/labeled-value";
import { NotFoundState } from "@/components/shared/not-found-state";
import { NumberTextInput } from "@/components/shared/number-text-input";
import { PageBreadcrumb } from "@/components/shared/page-breadcrumb";
import { PageHeader } from "@/components/shared/page-header";
import { PARTNERS_NO_PERMISSION, PartnerCombobox } from "@/components/shared/partner-combobox";
import { PRODUCTS_NO_PERMISSION, ProductCombobox } from "@/components/shared/product-combobox";
import { QuantityInput } from "@/components/shared/quantity-input";
import { RadioField } from "@/components/shared/radio-field";
import { StepForm, type StepDefinition } from "@/components/shared/step-form";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { InputGroup, InputGroupAddon, InputGroupText } from "@/components/ui/input-group";
import { Textarea } from "@/components/ui/textarea";
import { useActiveCompany, useCan, useIsOwner } from "@/lib/account/active-company-context";
import { getActiveCompanyId } from "@/lib/active-company";
import { ApiError, errorMessage, isApiError } from "@/lib/api/api-error";
import { REGISTER_KEY_ERRORS, RENEWED_CODE, isFirstAnswerLost, useRegisterKey } from "@/lib/api/register-key";
import { sayReadError } from "@/lib/api/say-read-error";
import type { ApiErrorOptions } from "@/lib/form-errors";
import { formatCalendarDate, formatDate } from "@/lib/formatters";
import { notify } from "@/lib/notify";
import { todayInBrasilia } from "@/lib/period";
import { GRAIN_CATEGORY } from "@/lib/product-categories";
import { harvestKeys, harvestListQueryOptions } from "@/lib/records/harvests";
import { partnerKeys } from "@/lib/records/partners";
import { productKeys, productQueryOptions } from "@/lib/records/products";
import { useFormRouter } from "@/lib/use-form-router";
import { useRegisterOutcome } from "@/lib/use-register-outcome";
import { isCalendarDate } from "@/lib/validators";

import { BlocksSkeleton, InfoNotice, READ_ONLY_TEXT, RefreshAlert, TitleSkeleton } from "../../components/detail-parts";
import { SuggestedNumberInput } from "../../components/suggested-number-input";
import { deliveryEndOf } from "../../lib/contracts";
import { isForbidden, isNotFound } from "../../lib/page-errors";
import { askToReverse } from "../../lib/settlement-advice";
import { usePoliteText } from "../../lib/use-polite-text";
import {
  REGISTER_SERVICE_CONTRACT_PATH,
  serviceContractQueryOptions,
  useNextServiceContractNumber,
  useRegisterServiceContract,
  useServiceContract,
  useTicketLinks,
  useUpdateServiceContract,
} from "../api/service-contracts";
import type { RegisterServiceContractBody, ServiceContract, UpdateServiceContractBody } from "../api/types";
import {
  BILLING_BASIS_LABELS,
  BILLING_BASIS_LINES,
  FIXED_DATE_NOTE,
  SERVICE_CONTRACTS_PATH,
  basisLabel,
  clientOf,
  fullName,
  isBillingBasis,
  kilos,
  lineText,
  paymentSentence,
  periodText,
  productLine,
  sacks,
  serviceContractPath,
  WAIVER_LABEL,
  waiverLine,
  waiverSentence,
  type PaymentTerms,
} from "../lib/names";
import {
  EMPTY_LINE,
  QUANTITY_UNITS,
  SERVICE_NUMBER_MAX_LENGTH,
  serviceContractSchema,
  type ServiceContractFormInput,
  type ServiceContractFormValues,
  type ServiceLineInput,
} from "../schemas/service-contract-schema";
import { ServiceLinesField } from "./service-lines-field";

export const SERVICE_FORM_TEXTS = {
  newTitle: "Novo contrato de serviço",
  listCrumb: "Contratos de serviço",
  about: "O contrato",
  services: "Serviços e preços",
  servicesHelp: "Escolha os serviços e digite o preço de cada um. O preço é só seu: o sistema não sugere nenhum.",
  periodPayment: "Período e pagamento",
  extras: "Estimativa e observações",
  number: "Número do contrato",
  numberSearching: "Buscando o próximo número…",
  numberSuggested:
    "Sugerido pelo sistema. Os contratos de serviço têm numeração própria, separada dos contratos de compra e venda. Você pode trocar pelo número do papel.",
  numberOwn: "Os contratos de serviço têm numeração própria, separada dos contratos de compra e venda.",
  numberFailed: "Não foi possível buscar o próximo número. Deixe em branco: o sistema escolhe ao salvar.",
  numberEdit: "Não pode ficar em branco depois de definido.",
  numberLabelHint: "Contrato de prestação de serviço",
  partner: "Cliente",
  product: "Produto",
  harvest: "Safra",
  firstProduct: "Escolha o produto primeiro.",
  suggested: "Sugerida",
  basis: "Peso usado na cobrança",
  from: "Período, de",
  until: "Período, até",
  modality: "Pagamento",
  term: "Prazo",
  daysOption: "Dias depois de cada medição",
  dateOption: "Numa data fixa",
  days: "Dias",
  daysUnit: "dias",
  dueOn: "Data de vencimento",
  estimate: "Quantidade estimada",
  estimateHelp: "Só para acompanhar o andamento. Não limita a cobrança.",
  notes: "Observações",
  submit: "Cadastrar contrato de serviço",
  submitting: "Cadastrando…",
  save: "Salvar alterações",
  saving: "Salvando…",
  saved: "Alterações salvas.",
  consequence:
    "Ao cadastrar, o contrato fica aberto. Você vincula os tickets do cliente e cobra por medição; cada medição vira uma conta a receber. Cobrar não muda o estoque do cliente.",
  linkedLock: "Há tickets vinculados. Desvincule os tickets para trocar.",
  billedLock: "Já há medição confirmada. Estorne as medições para mudar.",
  conflict: "Este contrato de serviço foi alterado por outra pessoa. Atualize para ver o que mudou e tente de novo.",
  lostOnRefresh: "Ao atualizar, o que você digitou se perde.",
  backToList: "contratos de serviço",
  reopen: "Reabrir contrato",
  edit: "Editar",
};

const MODALITY_OPTIONS = [
  { value: "term", label: "A prazo", description: "Cada medição é cobrada depois da emissão, em dias ou numa data." },
  { value: "on_delivery", label: "No dia da medição", description: "A cobrança vence no dia em que a medição é emitida." },
] as const;

const BASIS_OPTIONS = (["net_before_discounts", "final_after_discounts"] as const).map((value) => ({
  value,
  label: BILLING_BASIS_LABELS[value],
  description: BILLING_BASIS_LINES[value],
}));

export function registeredText(number: string): string {
  return `Contrato de serviço ${number} cadastrado.`;
}

export function closedText(date: string | null): string {
  return `Este contrato foi encerrado em ${formatDate(date)}. Ele não pode mais ser alterado.`;
}

function lineIndexOf(values: Pick<ServiceContractFormInput, "cleaning">, type: "cleaning" | "drying"): number {
  return type === "cleaning" || !values.cleaning.on ? 0 : 1;
}

function apiErrorsOf(values: Pick<ServiceContractFormInput, "cleaning" | "drying">): ApiErrorOptions<ServiceContractFormInput> {
  const fields: NonNullable<ApiErrorOptions<ServiceContractFormInput>["fields"]> = {
    number: "number",
    partner_id: "partner",
    product_id: "product",
    harvest_id: "harvest",
    lines: "services",
    billing_basis: "basis",
    delivery_from: "deliveryFrom",
    delivery_until: "deliveryUntil",
    payment_modality: "modality",
    payment_term_days: "days",
    payment_due_on: "dueOn",
    estimated_quantity: "estimate",
    notes: "notes",
  };
  for (const type of ["cleaning", "drying"] as const) {
    if (!values[type].on) continue;
    const index = lineIndexOf(values, type);
    fields[`lines[${index}].pricing`] = `${type}.pricing`;
    fields[`lines[${index}].price`] = `${type}.price`;
    fields[`lines[${index}].base_moisture`] = `${type}.base`;
  }
  return {
    fields,
    codes: {
      service_contract_number_in_use: "number",
      product_not_grain: "product",
      harvest_crop_mismatch: "harvest",
      category_kind_mismatch: "alert",
      conflict: "none",
      service_contract_billed: "none",
      service_contract_in_use: "none",
      not_found: "alert",
      ...REGISTER_KEY_ERRORS,
    },
  };
}

function lineInputOf(contract: ServiceContract, type: "cleaning" | "drying"): ServiceLineInput {
  const line = contract.lines.find((each) => each.service_type === type);
  if (!line) return { ...EMPTY_LINE };
  const pricing = line.pricing === "per_ton" || line.pricing === "per_sack_per_moisture_point" ? line.pricing : "per_sack";
  return { on: true, pricing, price: line.price, base: line.base_moisture ?? "" };
}

type Prefill = { partner: string | null; product: string | null; harvest: string | null };

function defaultsOf(contract: ServiceContract | null, today: string, prefill: Prefill): ServiceContractFormInput {
  if (contract) {
    return {
      number: contract.number,
      numberTouched: false,
      numberSuggestion: "",
      partner: contract.partner_id,
      product: contract.product_id,
      harvest: contract.harvest_id,
      services: true,
      cleaning: lineInputOf(contract, "cleaning"),
      drying: lineInputOf(contract, "drying"),
      basis: isBillingBasis(contract.billing_basis) ? contract.billing_basis : null,
      deliveryFrom: contract.delivery_from,
      deliveryUntil: contract.delivery_until,
      modality: contract.payment_modality === "on_delivery" ? "on_delivery" : contract.payment_modality === "term" ? "term" : null,
      term: contract.payment_due_on ? "date" : "days",
      days: contract.payment_term_days === null ? "" : String(contract.payment_term_days),
      dueOn: contract.payment_due_on ?? "",
      estimate: contract.estimated_quantity,
      unit: "sc",
      notes: contract.notes ?? "",
    };
  }
  return {
    number: "",
    numberTouched: false,
    numberSuggestion: "",
    partner: prefill.partner,
    product: prefill.product,
    harvest: prefill.product ? prefill.harvest : null,
    services: true,
    cleaning: { ...EMPTY_LINE },
    drying: { ...EMPTY_LINE },
    basis: "net_before_discounts",
    deliveryFrom: today,
    deliveryUntil: "",
    modality: null,
    term: "days",
    days: "",
    dueOn: "",
    estimate: null,
    unit: "sc",
    notes: "",
  };
}

export function registerBody(values: ServiceContractFormValues): RegisterServiceContractBody {
  return {
    ...(values.numberTouched && values.number && values.number !== values.numberSuggestion ? { number: values.number } : {}),
    partner_id: values.partner_id,
    product_id: values.product_id,
    harvest_id: values.harvest_id,
    lines: values.lines,
    billing_basis: values.billing_basis,
    delivery_from: values.delivery_from,
    delivery_until: values.delivery_until,
    payment_modality: values.payment_modality,
    ...(values.payment_term_days !== null ? { payment_term_days: values.payment_term_days } : {}),
    ...(values.payment_due_on !== null ? { payment_due_on: values.payment_due_on } : {}),
    ...(values.estimated_quantity !== null ? { estimated_quantity: values.estimated_quantity } : {}),
    ...(values.notes !== null ? { notes: values.notes } : {}),
  };
}

function sameLines(contract: ServiceContract, values: ServiceContractFormValues): boolean {
  if (contract.lines.length !== values.lines.length) return false;
  return values.lines.every((line) => {
    const current = contract.lines.find((each) => each.service_type === line.service_type);
    return (
      current !== undefined &&
      current.pricing === line.pricing &&
      current.price === line.price &&
      (current.base_moisture ?? null) === (line.base_moisture ?? null)
    );
  });
}

type Locks = { linked: boolean; billed: boolean };

export function serviceContractChanges(
  contract: ServiceContract,
  values: ServiceContractFormValues,
  locks: Locks,
): UpdateServiceContractBody {
  const body: UpdateServiceContractBody = { version: contract.version };
  if (values.number !== null && values.number !== contract.number) body.number = values.number;
  if (!locks.linked) {
    if (values.partner_id !== contract.partner_id) body.partner_id = values.partner_id;
    if (values.product_id !== contract.product_id) body.product_id = values.product_id;
  }
  if (!locks.billed) {
    if (values.harvest_id !== contract.harvest_id) body.harvest_id = values.harvest_id;
    if (!sameLines(contract, values)) body.lines = values.lines;
    if (values.billing_basis !== contract.billing_basis) body.billing_basis = values.billing_basis;
    if (values.delivery_from !== contract.delivery_from) body.delivery_from = values.delivery_from;
    if (values.payment_modality !== contract.payment_modality) body.payment_modality = values.payment_modality;
    if (values.payment_term_days !== contract.payment_term_days) body.payment_term_days = values.payment_term_days;
    if (values.payment_due_on !== contract.payment_due_on) body.payment_due_on = values.payment_due_on;
  }
  if (values.delivery_until !== contract.delivery_until) body.delivery_until = values.delivery_until;
  if (values.estimated_quantity !== contract.estimated_quantity) body.estimated_quantity = values.estimated_quantity;
  if (values.notes !== contract.notes) body.notes = values.notes;
  return body;
}

function termsOfInput(values: Partial<Pick<ServiceContractFormInput, "modality" | "term" | "days" | "dueOn">>): PaymentTerms | null {
  if (values.modality === "on_delivery") return { modality: "on_delivery", days: null, dueOn: null };
  if (values.modality !== "term") return null;
  if (values.term === "date") {
    const dueOn = values.dueOn ?? "";
    return isCalendarDate(dueOn) ? { modality: "term", days: null, dueOn } : null;
  }
  const days = (values.days ?? "").trim();
  return /^\d+$/.test(days) ? { modality: "term", days: Number(days), dueOn: null } : null;
}

function PaymentSentence({ terms }: { terms: PaymentTerms | null }) {
  const sentence = terms ? paymentSentence(terms) : null;
  const polite = usePoliteText(sentence ?? "");
  return (
    <>
      {sentence ? (
        <Alert variant="info" className="scroll-mb-28">
          <Info aria-hidden="true" />
          <AlertDescription className="flex flex-col gap-1">
            <p>{sentence}</p>
            {terms?.dueOn ? <p className="text-muted-foreground">{FIXED_DATE_NOTE}</p> : null}
          </AlertDescription>
        </Alert>
      ) : null}
      <p role="status" className="sr-only">
        {polite}
      </p>
    </>
  );
}

function Locked({ children, reason }: { children: ReactNode; reason: string }) {
  return (
    <div className="flex flex-col gap-2">
      <LabeledValueList>{children}</LabeledValueList>
      <p className="text-sm text-muted-foreground">{reason}</p>
    </div>
  );
}

type Form = UseFormReturn<ServiceContractFormInput, unknown, ServiceContractFormValues>;

function useServiceSteps({
  form,
  current,
  locks,
  today,
  announce,
}: {
  form: Form;
  current: ServiceContract | null;
  locks: Locks;
  today: string;
  announce: (text: string) => void;
}): StepDefinition<ServiceContractFormInput>[] {
  const queryClient = useQueryClient();
  const editing = current !== null;
  const canReadPartners = useCan("partner:read");
  const canReadProducts = useCan("product:read");
  const canReadHarvests = useCan("harvest:read");
  const billedLock = useCan("service_statement:delete")
    ? SERVICE_FORM_TEXTS.billedLock
    : askToReverse(SERVICE_FORM_TEXTS.billedLock);
  const values = useWatch({ control: form.control });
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
  const inProgress = (harvests.data?.data ?? []).filter((each) => each.starts_on <= today && today <= each.ends_on);
  const suggestion = inProgress.length === 1 ? (inProgress[0] ?? null) : null;
  const suggestedFor = useRef<string | null>(!editing && values.harvest ? (values.product ?? "") : null);
  const nextNumber = useNextServiceContractNumber({ enabled: !editing });
  const [productName, setProductName] = useState<string | null>(current?.product_name ?? null);
  const [partnerName, setPartnerName] = useState<string | null>(current?.partner_name ?? null);
  const [harvestName, setHarvestName] = useState<string | null>(current?.harvest_name ?? null);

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

  const chosenHarvest = (harvests.data?.data ?? []).find((each) => each.id === values.harvest) ?? null;
  useEffect(() => {
    if (editing || !chosenHarvest || form.getValues("deliveryUntil") !== "") return;
    form.setValue("deliveryUntil", deliveryEndOf(chosenHarvest, form.getValues("deliveryFrom")));
  }, [editing, chosenHarvest, form]);

  useEffect(() => {
    const next = nextNumber.data;
    if (editing || next === undefined || form.getValues("numberTouched")) return;
    if (form.getValues("number") === next) return;
    form.setValue("number", next);
    form.setValue("numberSuggestion", next);
  }, [editing, nextNumber.data, form]);

  const deliveryUntil = values.deliveryUntil ?? "";
  const numberTouched = values.numberTouched ?? false;
  const numberHelp = editing
    ? SERVICE_FORM_TEXTS.numberEdit
    : nextNumber.isError
      ? SERVICE_FORM_TEXTS.numberFailed
      : !numberTouched && nextNumber.data && values.number === nextNumber.data
        ? SERVICE_FORM_TEXTS.numberSuggested
        : SERVICE_FORM_TEXTS.numberOwn;

  const numberField = (
    <FormField
      control={form.control}
      name="number"
      label={SERVICE_FORM_TEXTS.number}
      optional={!editing}
      description={<span title={SERVICE_FORM_TEXTS.numberLabelHint}>{numberHelp}</span>}
      render={({ field, controlProps }) => (
        <SuggestedNumberInput
          {...controlProps}
          ref={field.ref}
          name={field.name}
          value={field.value}
          suggested={!editing && !numberTouched}
          maxLength={SERVICE_NUMBER_MAX_LENGTH + 10}
          autoComplete="off"
          placeholder={!editing && nextNumber.isPending ? SERVICE_FORM_TEXTS.numberSearching : undefined}
          className="tabular-nums md:max-w-60"
          onChange={(event) => {
            form.setValue("numberTouched", true);
            field.onChange(event.target.value);
          }}
          onBlur={field.onBlur}
        />
      )}
    />
  );

  const partnerField =
    current && locks.linked ? (
      <Locked reason={SERVICE_FORM_TEXTS.linkedLock}>
        <LabeledValue label={SERVICE_FORM_TEXTS.partner} value={clientOf(current)} />
        <LabeledValue label={SERVICE_FORM_TEXTS.product} value={current.product_name} />
      </Locked>
    ) : (
      <>
        <FormField
          control={form.control}
          name="partner"
          label={SERVICE_FORM_TEXTS.partner}
          description={!canReadPartners ? PARTNERS_NO_PERMISSION : undefined}
          render={({ field, controlProps }) => (
            <PartnerCombobox
              {...controlProps}
              ref={field.ref}
              value={field.value}
              onChange={(id, record) => {
                setPartnerName(record?.name ?? null);
                field.onChange(id);
              }}
              onBlur={field.onBlur}
            />
          )}
        />
        <FormField
          control={form.control}
          name="product"
          label={SERVICE_FORM_TEXTS.product}
          description={!canReadProducts ? PRODUCTS_NO_PERMISSION : undefined}
          render={({ field, controlProps }) => (
            <ProductCombobox
              {...controlProps}
              ref={field.ref}
              category={GRAIN_CATEGORY}
              value={field.value}
              onChange={(id, record) => {
                if (record) {
                  queryClient.setQueryData(productKeys.detail(record.id), record);
                  setProductName(record.name);
                }
                if (id !== field.value && !(current && locks.billed)) form.setValue("harvest", null);
                field.onChange(id);
              }}
              onBlur={field.onBlur}
            />
          )}
        />
      </>
    );

  const harvestField =
    current && locks.billed ? (
      <Locked reason={billedLock}>
        <LabeledValue label={SERVICE_FORM_TEXTS.harvest} value={current.harvest_name} />
      </Locked>
    ) : (
      <FormField
        control={form.control}
        name="harvest"
        label={SERVICE_FORM_TEXTS.harvest}
        description={
          !canReadHarvests
            ? HARVESTS_NO_PERMISSION
            : !values.product
              ? SERVICE_FORM_TEXTS.firstProduct
              : suggestion && values.harvest === suggestion.id
                ? SERVICE_FORM_TEXTS.suggested
                : undefined
        }
        render={({ field, controlProps }) => (
          <HarvestSelect
            {...controlProps}
            ref={field.ref}
            crop={crop}
            value={field.value}
            disabled={!values.product && !values.harvest}
            onChange={(id, harvest) => {
              setHarvestName(harvest?.name ?? null);
              field.onChange(id);
              if (harvest && !editing && form.getValues("deliveryUntil") === "") {
                form.setValue("deliveryUntil", deliveryEndOf(harvest, form.getValues("deliveryFrom")));
              }
            }}
            onBlur={field.onBlur}
          />
        )}
      />
    );

  const servicesStep =
    current && locks.billed ? (
      <Locked reason={billedLock}>
        <LabeledValue
          label={SERVICE_FORM_TEXTS.services}
          value={
            <span className="flex flex-col">
              {current.lines.map((line) => (
                <span key={line.service_type}>{lineText(line)}</span>
              ))}
            </span>
          }
        />
        <LabeledValue label={SERVICE_FORM_TEXTS.basis} value={basisLabel(current.billing_basis)} />
      </Locked>
    ) : (
      <>
        <p className="text-sm text-muted-foreground">{SERVICE_FORM_TEXTS.servicesHelp}</p>
        <ServiceLinesField form={form} announce={announce} />
        <RadioField control={form.control} name="basis" legend={SERVICE_FORM_TEXTS.basis} options={BASIS_OPTIONS} />
      </>
    );

  const modality = values.modality ?? null;
  const term = values.term ?? "days";
  const terms = termsOfInput(values);

  const fromField =
    current && locks.billed ? (
      <LabeledValue label={SERVICE_FORM_TEXTS.from} value={formatCalendarDate(current.delivery_from)} />
    ) : (
      <FormField
        control={form.control}
        name="deliveryFrom"
        label={SERVICE_FORM_TEXTS.from}
        render={({ field, controlProps }) => (
          <DateInput {...controlProps} ref={field.ref} name={field.name} value={field.value} onChange={field.onChange} onBlur={field.onBlur} />
        )}
      />
    );

  const paymentFields =
    current && locks.billed ? (
      <Locked reason={billedLock}>
        <LabeledValue label={SERVICE_FORM_TEXTS.modality} value={paymentSentence({ modality: current.payment_modality, days: current.payment_term_days, dueOn: current.payment_due_on })} />
      </Locked>
    ) : (
      <>
        <RadioField
          control={form.control}
          name="modality"
          legend={SERVICE_FORM_TEXTS.modality}
          options={MODALITY_OPTIONS}
          onValueChange={(next) => {
            if (next === "on_delivery") {
              form.setValue("days", "");
              form.setValue("dueOn", "");
            }
          }}
          className="md:grid-cols-2"
        />
        {modality === "term" ? (
          <RadioField
            control={form.control}
            name="term"
            legend={SERVICE_FORM_TEXTS.term}
            options={[
              { value: "days", label: SERVICE_FORM_TEXTS.daysOption },
              { value: "date", label: SERVICE_FORM_TEXTS.dateOption },
            ]}
            onValueChange={(next) => {
              if (next === "days") form.setValue("dueOn", "");
              if (next === "date") form.setValue("days", "");
            }}
            className="sm:grid-cols-2"
          />
        ) : null}
        {modality === "term" && term === "days" ? (
          <FormField
            control={form.control}
            name="days"
            label={SERVICE_FORM_TEXTS.days}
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
                  <InputGroupText>{SERVICE_FORM_TEXTS.daysUnit}</InputGroupText>
                </InputGroupAddon>
              </InputGroup>
            )}
          />
        ) : null}
        {modality === "term" && term === "date" ? (
          <FormField
            control={form.control}
            name="dueOn"
            label={SERVICE_FORM_TEXTS.dueOn}
            render={({ field, controlProps }) => (
              <DateInput {...controlProps} ref={field.ref} name={field.name} value={field.value} onChange={field.onChange} onBlur={field.onBlur} className="md:max-w-60" />
            )}
          />
        ) : null}
        <PaymentSentence terms={terms} />
      </>
    );

  const productText = productName ?? productQuery.data?.name ?? (current ? current.product_name : null);
  const waiverText = waiverLine(productText, deliveryUntil);
  const waiverBody = waiverSentence(productText, deliveryUntil);

  const extrasStep = (
    <>
      <FormField
        control={form.control}
        name="estimate"
        label={SERVICE_FORM_TEXTS.estimate}
        optional
        description={SERVICE_FORM_TEXTS.estimateHelp}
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
      <Alert variant="info">
        <Info aria-hidden="true" />
        <AlertDescription>{waiverText}</AlertDescription>
      </Alert>
      <FormField
        control={form.control}
        name="notes"
        label={SERVICE_FORM_TEXTS.notes}
        optional
        render={({ field, controlProps }) => (
          <Textarea {...controlProps} ref={field.ref} name={field.name} value={field.value} rows={3} onChange={field.onChange} onBlur={field.onBlur} />
        )}
      />
    </>
  );

  const lineReview = (each: ServiceContractFormInput) =>
    (["cleaning", "drying"] as const)
      .filter((type) => each[type].on && each[type].pricing && typeof each[type].price === "number")
      .map((type) => {
        const line = each[type];
        return (
          <LabeledValue
            key={type}
            label={type === "cleaning" ? "Limpeza" : "Secagem"}
            value={lineText({
              service_type: type,
              pricing: line.pricing ?? "per_sack",
              price: typeof line.price === "number" ? line.price : 0,
              base_moisture: line.base.replace(",", ".") || null,
            }).replace(/^[^·]+· /, "")}
          />
        );
      });

  return [
    {
      id: "contrato",
      title: SERVICE_FORM_TEXTS.about,
      fields: ["number", "partner", "product", "harvest"],
      render: () => (
        <>
          {numberField}
          <div className="grid grid-cols-1 gap-4 *:min-w-0 md:grid-cols-2">
            {partnerField}
            {harvestField}
          </div>
        </>
      ),
      review: (each) => (
        <>
          <LabeledValue label="Número" value={each.number || "—"} />
          <LabeledValue label={SERVICE_FORM_TEXTS.partner} value={each.partner ? partnerName : null} />
          <LabeledValue
            label={SERVICE_FORM_TEXTS.product}
            value={[productText, harvestName ?? chosenHarvest?.name ?? null].filter(Boolean).join(" · ") || null}
          />
        </>
      ),
    },
    {
      id: "servicos",
      title: SERVICE_FORM_TEXTS.services,
      fields: [
        "services",
        "cleaning.pricing",
        "cleaning.price",
        "cleaning.base",
        "drying.pricing",
        "drying.price",
        "drying.base",
        "basis",
      ],
      render: () => servicesStep,
      review: (each) => (
        <>
          {lineReview(each)}
          <LabeledValue label="Peso" value={each.basis ? BILLING_BASIS_LABELS[each.basis] : "—"} />
        </>
      ),
    },
    {
      id: "periodo-e-pagamento",
      title: SERVICE_FORM_TEXTS.periodPayment,
      fields: ["deliveryFrom", "deliveryUntil", "modality", "term", "days", "dueOn"],
      render: () => (
        <>
          <div className="grid grid-cols-1 gap-4 *:min-w-0 md:grid-cols-2">
            {fromField}
            <FormField
              control={form.control}
              name="deliveryUntil"
              label={SERVICE_FORM_TEXTS.until}
              render={({ field, controlProps }) => (
                <DateInput {...controlProps} ref={field.ref} name={field.name} value={field.value} onChange={field.onChange} onBlur={field.onBlur} />
              )}
            />
          </div>
          {paymentFields}
        </>
      ),
      review: (each) => (
        <>
          <LabeledValue
            label="Período"
            value={isCalendarDate(each.deliveryFrom) && isCalendarDate(each.deliveryUntil) ? periodText(each.deliveryFrom, each.deliveryUntil) : "—"}
          />
          <LabeledValue label={SERVICE_FORM_TEXTS.modality} value={paymentSentence(termsOfInput(each) ?? { modality: null, days: null, dueOn: null })} />
        </>
      ),
    },
    {
      id: "estimativa-e-observacoes",
      title: SERVICE_FORM_TEXTS.extras,
      optional: true,
      fields: ["estimate", "notes"],
      render: () => extrasStep,
      review: (each) => (
        <>
          <LabeledValue label="Estimativa" value={typeof each.estimate === "number" ? `${sacks(each.estimate)} (${kilos(each.estimate)})` : "—"} />
          <LabeledValue label={WAIVER_LABEL} value={waiverBody} />
          <LabeledValue label={SERVICE_FORM_TEXTS.notes} value={each.notes.trim() || "—"} />
        </>
      ),
    },
  ];
}

function useAnnouncer() {
  const [announcement, setAnnouncement] = useState("");
  const announce = useCallback((text: string) => setAnnouncement((previous) => (previous === text ? `${text} ` : text)), []);
  return { announcement, announce };
}

function useRefreshPickers() {
  const queryClient = useQueryClient();
  return () => {
    void queryClient.invalidateQueries({ queryKey: partnerKeys.all });
    void queryClient.invalidateQueries({ queryKey: productKeys.all });
    void queryClient.invalidateQueries({ queryKey: harvestKeys.all });
  };
}

function needsPickerRefresh(error: unknown): boolean {
  return isApiError(error) && (error.status === 404 || error.code === "harvest_crop_mismatch" || error.code === "product_not_grain");
}

function useServiceForm(contract: ServiceContract | null, prefill: Prefill) {
  const [today] = useState(() => todayInBrasilia());
  const schema = useMemo(() => serviceContractSchema({ editing: contract !== null }), [contract]);
  const form = useForm<ServiceContractFormInput, unknown, ServiceContractFormValues>({
    resolver: zodResolver(schema),
    mode: "onTouched",
    defaultValues: defaultsOf(contract, today, prefill),
    shouldUnregister: false,
  });
  return { form, today };
}

const NO_PREFILL: Prefill = { partner: null, product: null, harvest: null };
const NO_LOCKS: Locks = { linked: false, billed: false };

function ServiceContractCreateForm({ prefill }: { prefill: Prefill }) {
  const router = useFormRouter();
  const { form, today } = useServiceForm(null, prefill);
  const register = useRegisterServiceContract();
  const { companyId, renew: renewKey } = useRegisterKey(REGISTER_SERVICE_CONTRACT_PATH);
  const outcome = useRegisterOutcome();
  const answerLost = useRef(false);
  const canReadContracts = useCan("service_contract:read");
  const leavePath = canReadContracts ? SERVICE_CONTRACTS_PATH : "/";
  const refreshPickers = useRefreshPickers();
  const canReadPartners = useCan("partner:read");
  const canReadProducts = useCan("product:read");
  const canReadHarvests = useCan("harvest:read");
  const { announcement, announce } = useAnnouncer();
  const cleaning = useWatch({ control: form.control, name: "cleaning" });
  const drying = useWatch({ control: form.control, name: "drying" });
  const steps = useServiceSteps({ form, current: null, locks: NO_LOCKS, today, announce });
  const blockers = [
    ...(!canReadPartners ? [PARTNERS_NO_PERMISSION] : []),
    ...(!canReadProducts ? [PRODUCTS_NO_PERMISSION] : []),
    ...(!canReadHarvests ? [HARVESTS_NO_PERMISSION] : []),
  ];
  const hasPreset = Boolean(prefill.partner || prefill.product || prefill.harvest);

  return (
    <div className="flex flex-col gap-6">
      <p aria-live="polite" className="sr-only">
        {announcement}
      </p>
      <InfoNotice messages={blockers} />
      <StepForm
        form={form}
        steps={steps}
        mode="steps"
        formId="contrato-de-servico"
        draftVersion={1}
        hasPreset={hasPreset}
        filledByForm={["number", "numberSuggestion", "harvest", "deliveryUntil"]}
        submitLabel={SERVICE_FORM_TEXTS.submit}
        pendingLabel={SERVICE_FORM_TEXTS.submitting}
        apiErrors={apiErrorsOf({ cleaning, drying })}
        submitDisabled={blockers.length > 0}
        review={{
          before: () => (
            <EarlierRecordActions
              href={canReadContracts ? SERVICE_CONTRACTS_PATH : undefined}
              label="Ver contratos de serviço"
              onRegisterAsNew={() => {
                renewKey();
                answerLost.current = false;
              }}
            />
          ),
          consequence: () => SERVICE_FORM_TEXTS.consequence,
        }}
        onCancel={() => router.push(leavePath)}
        onSubmit={async (values) => {
          let saved: { contract: ServiceContract; alreadySaved: boolean };
          try {
            saved = await register.mutateAsync({ ...registerBody(values), answerLost: answerLost.current });
          } catch (error) {
            if (needsPickerRefresh(error)) refreshPickers();
            if (isFirstAnswerLost(error)) answerLost.current = true;
            if (outcome.refusedAfterLeaving(error)) throw new ApiError({ status: 422, code: RENEWED_CODE, message: "" });
            throw error;
          }
          outcome.saved(saved.alreadySaved, registeredText(saved.contract.number));
          const activeCompanyId = getActiveCompanyId();
          const companyChanged = Boolean(activeCompanyId) && activeCompanyId !== companyId;
          router.push(canReadContracts && !companyChanged ? serviceContractPath(saved.contract.id) : leavePath);
        }}
      />
    </div>
  );
}

const BLOCKING_CODES = ["conflict", "service_contract_billed", "service_contract_in_use"];

function ServiceContractEditForm({
  contract,
  locks,
  onRefresh,
}: {
  contract: ServiceContract;
  locks: Locks;
  onRefresh: () => Promise<unknown>;
}) {
  const router = useFormRouter();
  const { form, today } = useServiceForm(contract, NO_PREFILL);
  const update = useUpdateServiceContract(contract.id);
  const refreshPickers = useRefreshPickers();
  const { announcement, announce } = useAnnouncer();
  const cleaning = useWatch({ control: form.control, name: "cleaning" });
  const drying = useWatch({ control: form.control, name: "drying" });
  const steps = useServiceSteps({ form, current: contract, locks, today, announce });
  const [blocking, setBlocking] = useState<string | null>(null);

  const refresh = async () => {
    if (await onRefresh().catch(sayReadError)) setBlocking(null);
  };

  return (
    <div className="flex flex-col gap-6">
      <p aria-live="polite" className="sr-only">
        {announcement}
      </p>
      {blocking ? (
        <RefreshAlert message={`${blocking} ${SERVICE_FORM_TEXTS.lostOnRefresh}`} onRefresh={() => void refresh()} />
      ) : null}
      <StepForm
        form={form}
        steps={steps}
        mode="page"
        formId={`contrato-de-servico:${contract.id}`}
        draftVersion={1}
        submitLabel={SERVICE_FORM_TEXTS.save}
        pendingLabel={SERVICE_FORM_TEXTS.saving}
        apiErrors={apiErrorsOf({ cleaning, drying })}
        errorSummary
        className="flex flex-col gap-6"
        onCancel={() => router.push(serviceContractPath(contract.id))}
        onSubmit={async (values) => {
          setBlocking(null);
          const body = serviceContractChanges(contract, values, locks);
          if (Object.keys(body).length > 1) {
            try {
              await update.mutateAsync(body);
            } catch (error) {
              if (needsPickerRefresh(error)) refreshPickers();
              if (isApiError(error) && BLOCKING_CODES.includes(error.code)) {
                setBlocking(error.code === "conflict" ? SERVICE_FORM_TEXTS.conflict : error.message);
              }
              throw error;
            }
          }
          notify.success(SERVICE_FORM_TEXTS.saved);
          router.push(serviceContractPath(contract.id));
        }}
      />
    </div>
  );
}

export function ServiceContractReadOnly({ contract }: { contract: ServiceContract }) {
  return (
    <LabeledValueList>
      <LabeledValue label="Número" value={contract.number} />
      <LabeledValue label={SERVICE_FORM_TEXTS.partner} value={clientOf(contract)} />
      <LabeledValue label="Produto · Safra" value={productLine(contract)} />
      <LabeledValue label="Período" value={periodText(contract.delivery_from, contract.delivery_until)} />
      <LabeledValue
        label="Serviços"
        value={
          <span className="flex flex-col">
            {contract.lines.map((line) => (
              <span key={line.service_type}>{lineText(line)}</span>
            ))}
          </span>
        }
      />
      <LabeledValue label="Peso cobrado" value={basisLabel(contract.billing_basis)} />
      <LabeledValue
        label={SERVICE_FORM_TEXTS.modality}
        value={paymentSentence({ modality: contract.payment_modality, days: contract.payment_term_days, dueOn: contract.payment_due_on })}
      />
      <LabeledValue
        label="Estimativa"
        value={contract.estimated_quantity === null ? null : `${sacks(contract.estimated_quantity)} (${kilos(contract.estimated_quantity)})`}
      />
      <LabeledValue label={SERVICE_FORM_TEXTS.notes} value={contract.notes} />
    </LabeledValueList>
  );
}

const LIST_CRUMB = { label: SERVICE_FORM_TEXTS.listCrumb, href: SERVICE_CONTRACTS_PATH };

function ServiceContractEdit({ id }: { id: string }) {
  const queryClient = useQueryClient();
  const contract = useServiceContract(id);
  const links = useTicketLinks(id, { page: 1, per_page: 1 });
  const canUpdate = useCan("service_contract:update");
  const isOwner = useIsOwner();

  if (contract.isLoadingError && isForbidden(contract.error)) return <ForbiddenState />;
  if (contract.isLoadingError && isNotFound(contract.error)) {
    return <NotFoundState listName={SERVICE_FORM_TEXTS.backToList} listHref={SERVICE_CONTRACTS_PATH} />;
  }
  if (contract.isPending || (contract.data && links.isPending)) {
    return (
      <div className="mx-auto w-full max-w-2xl">
        <div className="pb-3">
          <PageBreadcrumb trail={[LIST_CRUMB]} current={SERVICE_FORM_TEXTS.edit} />
        </div>
        <TitleSkeleton />
        <BlocksSkeleton blocks={6} />
      </div>
    );
  }
  if (!contract.data) {
    return (
      <div className="mx-auto w-full max-w-2xl">
        <PageHeader title={SERVICE_FORM_TEXTS.edit} breadcrumb={<PageBreadcrumb trail={[LIST_CRUMB]} current={SERVICE_FORM_TEXTS.edit} />} />
        <ErrorAlert message={errorMessage(contract.error)} onRetry={() => void contract.refetch()} />
      </div>
    );
  }
  const data = contract.data;
  const title = fullName(data);
  const closed = data.status === "closed";
  const locks: Locks = { linked: (links.data?.meta.total ?? 0) > 0, billed: data.figures.billed_grams > 0 };
  const refresh = () =>
    Promise.all([
      queryClient.fetchQuery({ ...serviceContractQueryOptions(data.id), staleTime: 0 }),
      links.refetch(),
    ]);
  return (
    <div className="mx-auto flex w-full max-w-2xl flex-col gap-6">
      <DocumentTitle title={`Editar ${title}`} />
      <PageHeader
        title={title}
        breadcrumb={
          <PageBreadcrumb trail={[LIST_CRUMB, { label: data.number, href: serviceContractPath(data.id) }]} current={SERVICE_FORM_TEXTS.edit} />
        }
      />
      {closed ? (
        <>
          <Alert variant="info" role="status">
            <AlertDescription className="flex flex-col items-start gap-3">
              <p>{closedText(data.closed_at)}</p>
              {isOwner ? (
                <Button asChild variant="outline">
                  <Link href={serviceContractPath(data.id)}>{SERVICE_FORM_TEXTS.reopen}</Link>
                </Button>
              ) : null}
            </AlertDescription>
          </Alert>
          <ServiceContractReadOnly contract={data} />
        </>
      ) : !canUpdate ? (
        <>
          <Alert variant="info" role="status">
            <AlertDescription>{READ_ONLY_TEXT}</AlertDescription>
          </Alert>
          <ServiceContractReadOnly contract={data} />
        </>
      ) : (
        <ServiceContractEditForm key={data.version} contract={data} locks={locks} onRefresh={refresh} />
      )}
    </div>
  );
}

const prefillParsers = { cliente: parseAsString, produto: parseAsString, safra: parseAsString };

function ServiceContractCreate() {
  const canReadContracts = useCan("service_contract:read");
  const [url] = useQueryStates(prefillParsers);
  const [prefill] = useState<Prefill>(() => ({ partner: url.cliente, product: url.produto, harvest: url.safra }));
  return (
    <div className="mx-auto w-full max-w-2xl">
      <PageHeader
        title={SERVICE_FORM_TEXTS.newTitle}
        breadcrumb={<PageBreadcrumb trail={[canReadContracts ? LIST_CRUMB : { label: LIST_CRUMB.label }]} current={SERVICE_FORM_TEXTS.newTitle} />}
      />
      <ServiceContractCreateForm prefill={prefill} />
    </div>
  );
}

function CreateGate() {
  const canCreate = useCan("service_contract:create");
  const companyId = useActiveCompany()?.company.id;
  return canCreate ? <ServiceContractCreate key={companyId} /> : <ForbiddenState />;
}

function EditGate({ id }: { id: string }) {
  const canRead = useCan("service_contract:read");
  return canRead ? <ServiceContractEdit id={id} /> : <ForbiddenState />;
}

export function ServiceContractNewPage() {
  return (
    <GrainMerchantOnly>
      <CreateGate />
    </GrainMerchantOnly>
  );
}

export function ServiceContractEditPage({ id }: { id: string }) {
  return (
    <GrainMerchantOnly>
      <EditGate id={id} />
    </GrainMerchantOnly>
  );
}
