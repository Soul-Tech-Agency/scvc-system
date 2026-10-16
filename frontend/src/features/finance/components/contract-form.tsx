"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { Info } from "lucide-react";
import { useRouter } from "next/navigation";
import { parseAsString, parseAsStringLiteral, useQueryStates } from "nuqs";
import { useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { useForm, useWatch } from "react-hook-form";

import { DateInput } from "@/components/shared/date-input";
import { DocumentTitle } from "@/components/shared/document-title";
import { ErrorAlert } from "@/components/shared/error-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { Form } from "@/components/shared/form";
import { FormActions } from "@/components/shared/form-actions";
import { FormField } from "@/components/shared/form-field";
import { Money, Quantity } from "@/components/shared/formatted-values";
import { HARVEST_PAGE_SIZE, HARVESTS_NO_PERMISSION, HarvestSelect } from "@/components/shared/harvest-select";
import { LabeledValue, LabeledValueList } from "@/components/shared/labeled-value";
import { MoneyInput } from "@/components/shared/money-input";
import { NotFoundState } from "@/components/shared/not-found-state";
import { PageBreadcrumb, type BreadcrumbStep } from "@/components/shared/page-breadcrumb";
import { PageHeader } from "@/components/shared/page-header";
import { PARTNERS_NO_PERMISSION, PartnerCombobox } from "@/components/shared/partner-combobox";
import { PRODUCTS_NO_PERMISSION, ProductCombobox } from "@/components/shared/product-combobox";
import { QuantityInput } from "@/components/shared/quantity-input";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { InputGroup, InputGroupAddon, InputGroupInput, InputGroupText } from "@/components/ui/input-group";
import { Separator } from "@/components/ui/separator";
import { Textarea } from "@/components/ui/textarea";
import { useCan } from "@/lib/account/active-company-context";
import { errorMessage, isApiError } from "@/lib/api/api-error";
import { formatCalendarDate } from "@/lib/formatters";
import type { ApiErrorOptions } from "@/lib/form-errors";
import { notify } from "@/lib/notify";
import { todayInBrasilia } from "@/lib/period";
import { GRAIN_CATEGORY, cropLabel } from "@/lib/product-categories";
import { harvestKeys, harvestListQueryOptions } from "@/lib/records/harvests";
import { partnerKeys } from "@/lib/records/partners";
import { productKeys, productQueryOptions } from "@/lib/records/products";
import { isCalendarDate } from "@/lib/validators";

import {
  contractQueryOptions,
  useContract,
  useRegisterContract,
  useUpdateContract,
  type Contract,
  type RegisterContractBody,
  type UpdateContractBody,
} from "../api/contracts";
import {
  CONTRACT_KINDS,
  CONTRACT_KIND_TEXTS,
  FIXED_DATE_NOTE,
  MODALITY_TEXTS,
  PAYMENT_MODALITIES,
  PRICINGS,
  PRICING_TEXTS,
  contractPaymentSentence,
  contractTitle,
  isContractKind,
  isPaymentModality,
  isPricing,
  kindOfContract,
  paymentSentence,
  type ContractKind,
} from "../lib/contracts";
import { useMissingHarvest, useMissingPartner, useMissingProduct } from "../lib/missing-records";
import { REMOVED_PARTNER_LABEL, REMOVED_PRODUCT_LABEL } from "../lib/labels";
import { brasiliaParts } from "../lib/moment";
import { isForbidden, isNotFound } from "../lib/page-errors";
import { COMMERCIAL_PATHS, contractPath } from "../lib/paths";
import { usePoliteText } from "../lib/use-polite-text";
import {
  QUANTITY_UNITS,
  contractFormSchema,
  needsDays,
  needsPremium,
  parseDays,
  type ContractFormInput,
  type ContractFormValues,
} from "../schemas/contract-schema";
import { BlocksSkeleton, InfoNotice, READ_ONLY_TEXT, RefreshAlert, TitleSkeleton } from "./detail-parts";
import { ContractPrice, sacks } from "./contract-parts";
import { RadioField } from "./radio-field";

export const CONTRACT_FORM_TEXTS = {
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
  price: "Preço",
  payment: "Pagamento",
  delivery: "Entrega",
  kind: "Tipo de contrato",
  partner: "Parceiro",
  product: "Produto",
  harvest: "Safra",
  quantity: "Quantidade",
  pricePerSack: "Preço por saca",
  premium: "Adicional sobre a lousa",
  premiumHelp: "Somado à lousa do momento de cada fixação. Pode ser R$ 0,00.",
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
  modalityCleared: "A modalidade «Por fixação» só vale para preço a fixar. Escolha outra.",
  premiumShown: "Campo do adicional mostrado",
  neverChanges: "Não podem mudar depois do cadastro.",
  termsLocked: "Já há entregas ou fixações neste contrato.",
  harvestLocked: "Já há entregas, fixações ou ligações neste contrato.",
  termHelp: "Vale para as compras e vendas daqui em diante. As que já existem mantêm o vencimento.",
  lostOnRefresh: "Ao atualizar, o que você digitou se perde.",
};

const API_ERRORS: ApiErrorOptions<ContractFormInput> = {
  codes: {
    harvest_crop_mismatch: "harvest",
    product_not_grain: "product",
    contract_quantity_below_used: "quantity",
    contract_in_use: "none",
    contract_linked: "none",
    conflict: "none",
    not_found: "alert",
  },
  fields: {
    kind: "kind",
    partner_id: "partner",
    product_id: "product",
    harvest_id: "harvest",
    quantity: "quantity",
    pricing: "pricing",
    price_per_sack: "price",
    premium: "premium",
    payment_modality: "modality",
    payment_term_days: "days",
    payment_due_on: "dueOn",
    delivery_from: "deliveryFrom",
    delivery_until: "deliveryUntil",
    notes: "notes",
  },
};

type Prefill = { kind: ContractKind | null; partner: string | null; product: string | null; harvest: string | null };

type Mode = { kind: "create"; prefill: Prefill } | { kind: "edit"; contract: Contract };

type Locks = { terms: boolean; harvest: boolean; minQuantity: number };

export function locksOf(contract: Pick<Contract, "delivered" | "fixed" | "covered">): Locks {
  const used = contract.delivered > 0 || contract.fixed > 0;
  return {
    terms: used,
    harvest: used || contract.covered > 0,
    minQuantity: Math.max(contract.delivered, contract.fixed, contract.covered),
  };
}

function defaultsOf(mode: Mode, today: string): ContractFormInput {
  if (mode.kind === "create") {
    return {
      kind: mode.prefill.kind,
      partner: mode.prefill.partner,
      product: mode.prefill.product,
      harvest: mode.prefill.harvest,
      quantity: null,
      unit: "sc",
      pricing: "fixed",
      price: null,
      premium: 0,
      modality: null,
      term: "days",
      days: "",
      dueOn: "",
      deliveryFrom: today,
      deliveryUntil: "",
      notes: "",
    };
  }
  const { contract } = mode;
  return {
    kind: isContractKind(contract.kind) ? contract.kind : null,
    partner: contract.partner_id,
    product: contract.product_id,
    harvest: contract.harvest_id,
    quantity: contract.quantity,
    unit: "sc",
    pricing: isPricing(contract.pricing) ? contract.pricing : null,
    price: contract.price_per_sack,
    premium: contract.premium ?? 0,
    modality: isPaymentModality(contract.payment_modality) ? contract.payment_modality : null,
    term: contract.payment_due_on ? "date" : "days",
    days: contract.payment_term_days === null ? "" : String(contract.payment_term_days),
    dueOn: contract.payment_due_on ?? "",
    deliveryFrom: contract.delivery_from,
    deliveryUntil: contract.delivery_until,
    notes: contract.notes ?? "",
  };
}

export function registerBody(values: ContractFormValues): RegisterContractBody {
  return {
    kind: values.kind,
    partner_id: values.partner_id,
    product_id: values.product_id,
    harvest_id: values.harvest_id,
    quantity: values.quantity,
    pricing: values.pricing,
    ...(values.price_per_sack !== null ? { price_per_sack: values.price_per_sack } : {}),
    ...(values.premium !== null ? { premium: values.premium } : {}),
    payment_modality: values.payment_modality,
    ...(values.payment_term_days !== null ? { payment_term_days: values.payment_term_days } : {}),
    ...(values.payment_due_on !== null ? { payment_due_on: values.payment_due_on } : {}),
    delivery_from: values.delivery_from,
    delivery_until: values.delivery_until,
    ...(values.notes !== null ? { notes: values.notes } : {}),
  };
}

export function contractChanges(contract: Contract, values: ContractFormValues, locks: Locks): UpdateContractBody {
  const body: UpdateContractBody = {};
  if (values.quantity !== contract.quantity) body.quantity = values.quantity;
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
  return body;
}

type SentenceInput = Partial<Pick<ContractFormInput, "kind" | "pricing" | "modality" | "term" | "days" | "dueOn">> & {
  premium?: unknown;
};

export function formSentence(values: SentenceInput): string | null {
  const { kind, pricing, modality, term } = values;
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
  });
}

function Heading({ id, children }: { id: string; children: string }) {
  return (
    <h2 id={id} className="text-lg font-semibold">
      {children}
    </h2>
  );
}

function FormSection({ id, title, children, first = false }: { id: string; title: string; children: ReactNode; first?: boolean }) {
  return (
    <section aria-labelledby={id} className="flex min-w-0 flex-col gap-4">
      {first ? null : <Separator />}
      <Heading id={id}>{title}</Heading>
      {children}
    </section>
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

function ContractFormBody({ mode, onRefresh }: { mode: Mode; onRefresh?: () => Promise<Contract> }) {
  const router = useRouter();
  const queryClient = useQueryClient();
  const [today] = useState(() => todayInBrasilia());
  const [current, setCurrent] = useState<Contract | null>(mode.kind === "edit" ? mode.contract : null);
  const editing = current !== null;
  const locks = useMemo(() => (current ? locksOf(current) : { terms: false, harvest: false, minQuantity: 0 }), [current]);
  const schema = useMemo(() => contractFormSchema({ minQuantity: locks.minQuantity }), [locks.minQuantity]);
  const form = useForm<ContractFormInput, unknown, ContractFormValues>({
    resolver: zodResolver(schema),
    mode: "onTouched",
    defaultValues: defaultsOf(mode, today),
  });
  const register = useRegisterContract();
  const update = useUpdateContract(current?.id ?? "");
  const canReadPartners = useCan("partner:read");
  const canReadProducts = useCan("product:read");
  const canReadHarvests = useCan("harvest:read");
  const values = useWatch({ control: form.control });
  const kind = values.kind ?? null;
  const pricing = values.pricing ?? null;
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
  const suggestedFor = useRef<string | null>(mode.kind === "create" && mode.prefill.harvest ? (mode.prefill.product ?? "") : null);
  const [announcement, setAnnouncement] = useState("");
  const [blocking, setBlocking] = useState<string | null>(null);
  const sentence = formSentence(values);
  const fixedDate = modality === "term" && term === "date" && sentence !== null;
  const harvestEditable = !editing || !locks.harvest;
  const blockers = [
    ...(!editing && !canReadPartners ? [PARTNERS_NO_PERMISSION] : []),
    ...(!editing && !canReadProducts ? [PRODUCTS_NO_PERMISSION] : []),
    ...(harvestEditable && !canReadHarvests ? [HARVESTS_NO_PERMISSION] : []),
  ];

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
    form.setValue("deliveryUntil", chosenHarvest.ends_on);
  }, [editing, chosenHarvest, form]);

  useEffect(() => {
    if (editing || !suggestion || product === null || suggestedFor.current === product) return;
    if (harvests.isPending) return;
    suggestedFor.current = product;
    if (form.getValues("harvest") !== null) return;
    form.setValue("harvest", suggestion.id);
    if (form.getValues("deliveryUntil") === "") form.setValue("deliveryUntil", suggestion.ends_on);
  }, [editing, suggestion, product, harvests.isPending, form]);

  const changeKind = (next: string) => {
    if (!isContractKind(next)) return;
    form.setValue("partner", null);
    form.setValue("premium", 0);
    if (needsPremium(next, form.getValues("pricing"))) setAnnouncement(CONTRACT_FORM_TEXTS.premiumShown);
  };

  const changePricing = (next: string) => {
    if (!isPricing(next)) return;
    if (next === "fixed" && form.getValues("modality") === "on_fixation") {
      form.setValue("modality", null);
      setAnnouncement(CONTRACT_FORM_TEXTS.modalityCleared);
    } else if (needsPremium(form.getValues("kind"), next)) {
      setAnnouncement(CONTRACT_FORM_TEXTS.premiumShown);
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

  const refreshPickers = () => {
    void queryClient.invalidateQueries({ queryKey: partnerKeys.all });
    void queryClient.invalidateQueries({ queryKey: productKeys.all });
    void queryClient.invalidateQueries({ queryKey: harvestKeys.all });
  };

  const refresh = async () => {
    setBlocking(null);
    if (!onRefresh) return;
    const fresh = await onRefresh();
    setCurrent(fresh);
    form.reset(defaultsOf({ kind: "edit", contract: fresh }, today));
  };

  const handleError = (error: unknown) => {
    if (!isApiError(error)) return;
    if (error.status === 404 || error.code === "harvest_crop_mismatch" || error.code === "product_not_grain") {
      refreshPickers();
    }
    if (error.code === "contract_in_use" || error.code === "contract_linked" || error.code === "conflict") {
      setBlocking(error.message);
    }
  };

  const onSubmit = async (valid: ContractFormValues) => {
    setBlocking(null);
    if (blockers.length > 0) return;
    if (current) {
      const body = contractChanges(current, valid, locks);
      if (Object.keys(body).length > 0) {
        try {
          await update.mutateAsync(body);
        } catch (error) {
          handleError(error);
          throw error;
        }
      }
      notify.success(CONTRACT_FORM_TEXTS.saved);
      router.push(contractPath(current.id));
      return;
    }
    let created: Contract;
    try {
      created = await register.mutateAsync(registerBody(valid));
    } catch (error) {
      handleError(error);
      throw error;
    }
    notify.success(CONTRACT_FORM_TEXTS.done);
    router.push(contractPath(created.id));
  };

  const partnerLabel = kind ? CONTRACT_KIND_TEXTS[kind].partner : CONTRACT_FORM_TEXTS.partner;
  const operationWord =
    kind === "sale" && pricing === "to_be_fixed" ? "fixação" : kind ? CONTRACT_KIND_TEXTS[kind].operation : "operação";
  const showDays = needsDays(modality, term);
  const showDueOn = modality === "term" && term === "date";
  const harvestHint = (type: string) =>
    type === "harvest_crop_mismatch" && crop ? `Escolha uma safra de ${cropLabel(crop)}.` : null;

  const kindField = editing && current ? (
    <Locked reason={CONTRACT_FORM_TEXTS.neverChanges}>
      <LabeledValue label={CONTRACT_FORM_TEXTS.kind} value={CONTRACT_KIND_TEXTS[kindOfContract(current.kind)].badge} />
      <LabeledValue label={CONTRACT_KIND_TEXTS[kindOfContract(current.kind)].partner} value={current.partner_name ?? REMOVED_PARTNER_LABEL} />
      <LabeledValue label={CONTRACT_FORM_TEXTS.product} value={current.product_name ?? REMOVED_PRODUCT_LABEL} />
    </Locked>
  ) : (
    <>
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
      <div className="grid grid-cols-1 gap-4 *:min-w-0 md:grid-cols-2">
        <FormField
          control={form.control}
          name="partner"
          label={partnerLabel}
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
        <FormField
          control={form.control}
          name="product"
          label={CONTRACT_FORM_TEXTS.product}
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
      </div>
    </>
  );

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
              form.setValue("deliveryUntil", harvest.ends_on);
            }
          }}
          onBlur={field.onBlur}
        />
      )}
    />
  ) : current ? (
    <Locked reason={CONTRACT_FORM_TEXTS.harvestLocked}>
      <LabeledValue label={CONTRACT_FORM_TEXTS.harvest} value={current.harvest_name} />
    </Locked>
  ) : null;

  const quantityField = (
    <FormField
      control={form.control}
      name="quantity"
      label={CONTRACT_FORM_TEXTS.quantity}
      description={editing && locks.minQuantity > 0 ? `Pelo menos ${sacks(locks.minQuantity)}.` : undefined}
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

  const priceSection =
    editing && current && locks.terms ? (
      <Locked reason={CONTRACT_FORM_TEXTS.termsLocked}>
        <LabeledValue label={CONTRACT_FORM_TEXTS.price} value={<ContractPrice contract={current} />} />
      </Locked>
    ) : (
      <>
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
              <>
                {CONTRACT_FORM_TEXTS.premium}
                <span className="sr-only">{` (${CONTRACT_FORM_TEXTS.per})`}</span>
              </>
            }
            description={CONTRACT_FORM_TEXTS.premiumHelp}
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
    editing && current && locks.terms ? (
      <Locked reason={CONTRACT_FORM_TEXTS.termsLocked}>
        <LabeledValue
          label={CONTRACT_FORM_TEXTS.modality}
          value={isPaymentModality(current.payment_modality) ? MODALITY_TEXTS[current.payment_modality].label : current.payment_modality}
        />
      </Locked>
    ) : (
      <RadioField
        control={form.control}
        name="modality"
        legend={CONTRACT_FORM_TEXTS.modality}
        options={PAYMENT_MODALITIES.map((each) => {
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

  const daysField = showDays ? (
    <FormField
      control={form.control}
      name="days"
      label={CONTRACT_FORM_TEXTS.days}
      description={editing ? CONTRACT_FORM_TEXTS.termHelp : undefined}
      render={({ field, controlProps }) => (
        <InputGroup className="md:max-w-40">
          <InputGroupInput
            {...controlProps}
            ref={field.ref}
            name={field.name}
            value={field.value}
            onChange={(event) => field.onChange(event.target.value.replace(/[^\d,.-]/g, ""))}
            onBlur={field.onBlur}
            type="text"
            inputMode="numeric"
            autoComplete="off"
            className="text-right tabular-nums max-md:h-11"
          />
          <InputGroupAddon align="inline-end">
            <InputGroupText>{CONTRACT_FORM_TEXTS.daysUnit}</InputGroupText>
          </InputGroupAddon>
        </InputGroup>
      )}
    />
  ) : null;

  const dueOnField = showDueOn ? (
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
  ) : null;

  return (
    <Form form={form} onSubmit={onSubmit} apiErrors={API_ERRORS} errorSummary className="gap-6">
      <p aria-live="polite" className="sr-only">
        {announcement}
      </p>
      {blocking ? (
        <RefreshAlert
          message={editing ? `${blocking} ${CONTRACT_FORM_TEXTS.lostOnRefresh}` : blocking}
          onRefresh={() => void refresh()}
        />
      ) : null}
      <InfoNotice messages={blockers} />
      <FormSection id="secao-contrato" title={CONTRACT_FORM_TEXTS.about} first>
        {kindField}
        <div className="grid grid-cols-1 gap-4 *:min-w-0 md:grid-cols-2">
          {harvestField}
          {quantityField}
        </div>
      </FormSection>
      <FormSection id="secao-preco" title={CONTRACT_FORM_TEXTS.price}>
        {priceSection}
      </FormSection>
      <FormSection id="secao-pagamento" title={CONTRACT_FORM_TEXTS.payment}>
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
        {daysField}
        {dueOnField}
      </FormSection>
      <FormSection id="secao-entrega" title={CONTRACT_FORM_TEXTS.delivery}>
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
      </FormSection>
      <PaymentSentence sentence={sentence} fixedDate={fixedDate} />
      <FormActions
        submitLabel={editing ? CONTRACT_FORM_TEXTS.save : CONTRACT_FORM_TEXTS.submit}
        pendingLabel={editing ? CONTRACT_FORM_TEXTS.saving : CONTRACT_FORM_TEXTS.submitting}
        onCancel={() => router.push(current ? contractPath(current.id) : COMMERCIAL_PATHS.contracts)}
        submitDisabled={blockers.length > 0}
      />
    </Form>
  );
}

function ContractReadOnly({ contract }: { contract: Contract }) {
  const router = useRouter();
  const kind = kindOfContract(contract.kind);
  const message =
    contract.status === "closed" && contract.closed_at
      ? `Este contrato foi encerrado em ${formatCalendarDate(brasiliaParts(contract.closed_at).date)}. Ele não pode mais ser alterado.`
      : READ_ONLY_TEXT;
  return (
    <div className="flex flex-col gap-4">
      <Alert variant="info" role="status">
        <Info aria-hidden="true" />
        <AlertDescription>{message}</AlertDescription>
      </Alert>
      <LabeledValueList>
        <LabeledValue label={CONTRACT_FORM_TEXTS.kind} value={CONTRACT_KIND_TEXTS[kind].badge} />
        <LabeledValue label={CONTRACT_KIND_TEXTS[kind].partner} value={contract.partner_name ?? REMOVED_PARTNER_LABEL} />
        <LabeledValue label={CONTRACT_FORM_TEXTS.product} value={contract.product_name ?? REMOVED_PRODUCT_LABEL} />
        <LabeledValue label={CONTRACT_FORM_TEXTS.harvest} value={contract.harvest_name} />
        <LabeledValue
          label={CONTRACT_FORM_TEXTS.quantity}
          value={<Quantity value={contract.quantity} unit="sc" also="kg" layout="inline" />}
        />
        <LabeledValue label={CONTRACT_FORM_TEXTS.price} value={<ContractPrice contract={contract} />} />
        {contract.premium !== null && kind === "purchase" ? (
          <LabeledValue label={CONTRACT_FORM_TEXTS.premium} value={<Money value={contract.premium} per="sc" />} />
        ) : null}
        <LabeledValue label={CONTRACT_FORM_TEXTS.payment} value={contractPaymentSentence(contract)} />
        <LabeledValue
          label={CONTRACT_FORM_TEXTS.delivery}
          value={`${formatCalendarDate(contract.delivery_from)} a ${formatCalendarDate(contract.delivery_until)}`}
        />
        <LabeledValue
          label={CONTRACT_FORM_TEXTS.notes}
          value={contract.notes ? <span className="whitespace-pre-line wrap-anywhere">{contract.notes}</span> : null}
        />
      </LabeledValueList>
      <div className="flex md:justify-end">
        <Button
          type="button"
          variant="outline"
          className="max-md:h-11 max-md:w-full"
          onClick={() => router.push(contractPath(contract.id))}
        >
          {CONTRACT_FORM_TEXTS.back}
        </Button>
      </div>
    </div>
  );
}

const LIST_STEP: BreadcrumbStep = { label: "Contratos", href: COMMERCIAL_PATHS.contracts };

function ContractEdit({ id }: { id: string }) {
  const queryClient = useQueryClient();
  const contract = useContract(id);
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
  if (isForbidden(contract.error)) return <ForbiddenState />;
  if (isNotFound(contract.error)) return <NotFoundState listName="contratos" listHref={COMMERCIAL_PATHS.contracts} />;
  if (!contract.data) {
    return (
      <div className="mx-auto w-full max-w-2xl">
        <PageHeader title={CONTRACT_FORM_TEXTS.edit} breadcrumb={<PageBreadcrumb trail={[LIST_STEP]} current={CONTRACT_FORM_TEXTS.edit} />} />
        <ErrorAlert message={errorMessage(contract.error)} onRetry={() => void contract.refetch()} />
      </div>
    );
  }
  const data = contract.data;
  const title = contractTitle(data);
  const partner = data.partner_name ?? REMOVED_PARTNER_LABEL;
  const editable = canUpdate && data.status === "open";
  return (
    <div className="mx-auto w-full max-w-2xl">
      <DocumentTitle title={title} />
      <PageHeader
        title={title}
        breadcrumb={
          <PageBreadcrumb
            trail={[LIST_STEP, { label: partner, href: contractPath(data.id) }]}
            current={CONTRACT_FORM_TEXTS.edit}
          />
        }
      />
      {editable ? (
        <ContractFormBody
          key={data.id}
          mode={{ kind: "edit", contract: data }}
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
};

function ContractCreate() {
  const [url] = useQueryStates(prefillParsers);
  const prefill: Prefill = {
    kind: url.tipo,
    partner: url.parceiro,
    product: url.produto,
    harvest: url.produto ? url.safra : null,
  };
  return (
    <div className="mx-auto w-full max-w-2xl">
      <PageHeader
        title={CONTRACT_FORM_TEXTS.newTitle}
        breadcrumb={<PageBreadcrumb trail={[LIST_STEP]} current={CONTRACT_FORM_TEXTS.newTitle} />}
      />
      <ContractFormBody mode={{ kind: "create", prefill }} />
    </div>
  );
}

export function ContractCreatePage() {
  const canCreate = useCan("contract:create");
  return canCreate ? <ContractCreate /> : <ForbiddenState />;
}

export function ContractEditPage({ id }: { id: string }) {
  const canRead = useCan("contract:read");
  return canRead ? <ContractEdit id={id} /> : <ForbiddenState />;
}

