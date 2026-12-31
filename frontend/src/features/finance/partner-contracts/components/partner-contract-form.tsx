"use client";

import Link from "next/link";
import { zodResolver } from "@hookform/resolvers/zod";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { FileUser } from "lucide-react";
import { useSearchParams } from "next/navigation";
import { useEffect, useRef, useState } from "react";
import { useForm, useWatch, type UseFormReturn } from "react-hook-form";

import { DateInput } from "@/components/shared/date-input";
import { DocumentTitle } from "@/components/shared/document-title";
import { EarlierRecordActions } from "@/components/shared/earlier-record-actions";
import { EmptyState } from "@/components/shared/empty-state";
import { ErrorAlert } from "@/components/shared/error-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { Form } from "@/components/shared/form";
import { FormActions } from "@/components/shared/form-actions";
import { FormField } from "@/components/shared/form-field";
import { HARVEST_PAGE_SIZE, HARVESTS_NO_PERMISSION, HarvestSelect } from "@/components/shared/harvest-select";
import { LabeledValue, LabeledValueList } from "@/components/shared/labeled-value";
import { MoneyInput } from "@/components/shared/money-input";
import { NotAvailableState } from "@/components/shared/not-available-state";
import { NotFoundState } from "@/components/shared/not-found-state";
import { PageBreadcrumb } from "@/components/shared/page-breadcrumb";
import { PageHeader } from "@/components/shared/page-header";
import { PARTNERS_NO_PERMISSION, PartnerCombobox } from "@/components/shared/partner-combobox";
import { PRODUCTS_NO_PERMISSION, ProductCombobox } from "@/components/shared/product-combobox";
import { QuantityInput } from "@/components/shared/quantity-input";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { Skeleton } from "@/components/ui/skeleton";
import { Textarea } from "@/components/ui/textarea";
import { useActiveCompany, useCan } from "@/lib/account/active-company-context";
import { getActiveCompanyId } from "@/lib/active-company";
import { isApiError } from "@/lib/api/api-error";
import { REGISTER_KEY_ERRORS, isFirstAnswerLost, useRegisterKey } from "@/lib/api/register-key";
import type { ApiErrorOptions } from "@/lib/form-errors";
import { formatCalendarDate, formatMoney } from "@/lib/formatters";
import { notify } from "@/lib/notify";
import { todayInBrasilia } from "@/lib/period";
import { GRAIN_CATEGORY } from "@/lib/product-categories";
import { harvestListQueryOptions } from "@/lib/records/harvests";
import { productKeys, productQueryOptions } from "@/lib/records/products";
import { useFormRouter } from "@/lib/use-form-router";
import { useRegisterOutcome } from "@/lib/use-register-outcome";

import {
  REGISTER_PARTNER_CONTRACT_PATH,
  useEligibleSellers,
  useNextPartnerContractNumber,
  usePartnerContract,
  useRegisterPartnerContract,
  useUpdatePartnerContract,
} from "../api/partner-contracts";
import type { PartnerContract } from "../api/types";
import {
  PARTNER_CONTRACTS_PATH,
  fullName,
  kilos,
  partnerContractPath,
  productLine,
  sacks,
} from "../lib/names";
import {
  PARTNER_NUMBER_MAX_LENGTH,
  QUANTITY_UNITS,
  partnerContractSchema,
  type PartnerContractFormInput,
  type PartnerContractFormValues,
} from "../schemas/partner-contract-schema";
import { SuggestedNumberInput } from "../../components/suggested-number-input";
import { deliveryEndOf } from "../../lib/contracts";
import { SellerBalanceHint } from "./seller-balance-hint";

export const PARTNER_FORM_TEXTS = {
  newTitle: "Novo contrato de sócio",
  description:
    "A venda é do sócio: o comprador paga direto a ele e nada entra nas contas nem no resultado da empresa.",
  contract: "O contrato",
  delivery: "Entrega",
  number: "Número do contrato",
  numberSuggested: "Sugerido pelo sistema. Os contratos de sócios têm numeração própria, separada dos contratos da empresa.",
  numberOwn: "Os contratos de sócios têm numeração própria, separada dos contratos da empresa.",
  numberFailed: "Não foi possível buscar o próximo número. Deixe em branco: o sistema escolhe ao salvar.",
  seller: "Vendedor (sócio)",
  sellerFixed: "O vendedor não muda depois de cadastrado.",
  sellerNoName: "Sócio sem nome visível",
  buyer: "Comprador",
  product: "Produto",
  harvest: "Safra",
  quantity: "Quantidade",
  price: "Preço por saca",
  per: "por saca",
  from: "De",
  until: "Até",
  notes: "Observações",
  submit: "Cadastrar contrato de sócio",
  submitting: "Cadastrando…",
  save: "Salvar alterações",
  saving: "Salvando…",
  done: (number: string) => `Contrato de sócio ${number} cadastrado.`,
  saved: "Alterações salvas.",
  buyerCleared: "O comprador não pode ser o próprio vendedor. Escolha outro.",
  conflict: "Este contrato foi alterado por outra pessoa.",
  refresh: "Atualizar",
  closed: "Este contrato está encerrado. Reabra-o para mudar.",
  noShareholderTitle: "Nenhum sócio informado",
  noShareholderText: "Só um sócio cadastrado nas configurações pode vender por aqui. Nenhum sócio foi informado ainda.",
  noShareholderOwner: "Informar os sócios",
  noShareholderOthers: "Peça a um dono da empresa para informar os sócios em Configurações.",
  firstProduct: "Escolha o produto primeiro.",
};

const TRAIL = [{ label: "Contratos de sócios", href: PARTNER_CONTRACTS_PATH }] as const;
const SETTINGS_SHAREHOLDERS_PATH = "/financeiro/configuracoes#socios";

const API_ERRORS: ApiErrorOptions<PartnerContractFormInput> = {
  fields: {
    number: "number",
    seller_id: "seller",
    buyer_id: "buyer",
    product_id: "product",
    harvest_id: "harvest",
    quantity: "quantity",
    price_per_sack: "price",
    delivery_from: "deliveryFrom",
    delivery_until: "deliveryUntil",
    notes: "notes",
  },
  codes: {
    partner_contract_number_in_use: "number",
    partner_contract_seller_not_shareholder: "seller",
    product_not_grain: "product",
    harvest_crop_mismatch: "harvest",
    conflict: "none",
    ...REGISTER_KEY_ERRORS,
  },
};

type SellerOption = { id: string; name: string };

function useSellerOptions(enabled: boolean) {
  const eligible = useEligibleSellers({ enabled });
  if (eligible.data) {
    const options: SellerOption[] = eligible.data.map((seller) => ({
      id: seller.partner_id,
      name: seller.name ?? PARTNER_FORM_TEXTS.sellerNoName,
    }));
    return { options, isPending: false, error: null as unknown };
  }
  return { options: [] as SellerOption[], isPending: eligible.isPending && enabled, error: eligible.error as unknown };
}

function sellerName(options: readonly SellerOption[], id: string | null): string {
  return options.find((option) => option.id === id)?.name ?? PARTNER_FORM_TEXTS.sellerNoName;
}

function defaultsOf(contract: PartnerContract | null, prefill: Partial<PartnerContractFormInput>): PartnerContractFormInput {
  if (contract) {
    return {
      number: contract.number,
      numberTouched: false,
      numberSuggestion: "",
      seller: contract.seller_id,
      buyer: contract.buyer_id,
      product: contract.product_id,
      harvest: contract.harvest_id,
      quantity: contract.quantity,
      unit: "sc",
      price: contract.price_per_sack,
      deliveryFrom: contract.delivery_from,
      deliveryUntil: contract.delivery_until,
      notes: contract.notes ?? "",
    };
  }
  return {
    number: "",
    numberTouched: false,
    numberSuggestion: "",
    seller: null,
    buyer: null,
    product: null,
    harvest: null,
    quantity: null,
    unit: "sc",
    price: null,
    deliveryFrom: todayInBrasilia(),
    deliveryUntil: "",
    notes: "",
    ...prefill,
  };
}

function changesOf(contract: PartnerContract, values: PartnerContractFormValues) {
  const body: Record<string, unknown> = { version: contract.version };
  if (values.number !== null && values.number !== contract.number) body.number = values.number;
  if (values.buyer_id !== contract.buyer_id) body.buyer_id = values.buyer_id;
  if (values.quantity !== contract.quantity) body.quantity = values.quantity;
  if (values.price_per_sack !== contract.price_per_sack) body.price_per_sack = values.price_per_sack;
  if (values.delivery_from !== contract.delivery_from) body.delivery_from = values.delivery_from;
  if (values.delivery_until !== contract.delivery_until) body.delivery_until = values.delivery_until;
  if (values.notes !== contract.notes) body.notes = values.notes;
  return body as { version: number } & Partial<Record<string, unknown>>;
}

type FieldsProps = {
  form: UseFormReturn<PartnerContractFormInput, unknown, PartnerContractFormValues>;
  contract: PartnerContract | null;
  sellers: readonly SellerOption[];
  announce: (text: string) => void;
};

function PartnerContractFields({ form, contract, sellers, announce }: FieldsProps) {
  const editing = contract !== null;
  const canReadPartners = useCan("partner:read");
  const canReadProducts = useCan("product:read");
  const canReadHarvests = useCan("harvest:read");
  const queryClient = useQueryClient();
  const values = useWatch({ control: form.control });
  const next = useNextPartnerContractNumber({ enabled: !editing });
  const numberTouched = values.numberTouched ?? false;
  const quantity = typeof values.quantity === "number" ? values.quantity : null;
  const seller = values.seller ?? null;
  const [chosenHarvestName, setChosenHarvestName] = useState<string | null>(null);
  const [today] = useState(() => todayInBrasilia());
  const productId = values.product ?? null;
  const productQuery = useQuery({
    ...productQueryOptions(productId ?? ""),
    enabled: !editing && productId !== null && canReadProducts,
    retry: false,
  });
  const crop = productQuery.data?.subcategory ?? null;
  const harvestsQuery = useQuery({
    ...harvestListQueryOptions({ per_page: HARVEST_PAGE_SIZE, crop: crop ?? "" }),
    enabled: !editing && crop !== null && canReadHarvests,
  });
  const inProgressNow = (harvestsQuery.data?.data ?? []).filter(
    (harvest) => harvest.starts_on <= today && today <= harvest.ends_on,
  );
  const suggestedHarvest = inProgressNow.length === 1 ? (inProgressNow[0] ?? null) : null;
  const suggestedFor = useRef<string | null>(!editing && values.harvest ? (values.product ?? "") : null);

  useEffect(() => {
    if (editing || !suggestedHarvest || productId === null || suggestedFor.current === productId) return;
    if (harvestsQuery.isPending) return;
    suggestedFor.current = productId;
    if (form.getValues("harvest") !== null) return;
    form.setValue("harvest", suggestedHarvest.id);
    if (!form.getFieldState("deliveryUntil").isDirty) {
      form.setValue("deliveryUntil", deliveryEndOf(suggestedHarvest, form.getValues("deliveryFrom")));
    }
  }, [editing, suggestedHarvest, productId, harvestsQuery.isPending, form]);
  const suggestion = next.data ?? "";

  useEffect(() => {
    if (!editing && !form.getValues("numberTouched")) form.setValue("numberSuggestion", suggestion);
  }, [editing, suggestion, form]);

  const numberHelp = editing
    ? PARTNER_FORM_TEXTS.numberOwn
    : next.isError
      ? PARTNER_FORM_TEXTS.numberFailed
      : suggestion !== "" && !numberTouched
        ? PARTNER_FORM_TEXTS.numberSuggested
        : PARTNER_FORM_TEXTS.numberOwn;
  const numberValue = !editing && !numberTouched ? suggestion : (values.number ?? "");

  return (
    <>
      <section className="flex flex-col gap-4" aria-labelledby="secao-contrato">
        <h2 id="secao-contrato" className="text-lg font-medium">
          {PARTNER_FORM_TEXTS.contract}
        </h2>
        <FormField
          control={form.control}
          name="number"
          label={PARTNER_FORM_TEXTS.number}
          optional={!editing}
          description={numberHelp}
          render={({ field, controlProps }) => (
            <SuggestedNumberInput
              {...controlProps}
              ref={field.ref}
              name={field.name}
              value={numberValue}
              suggested={!editing && !numberTouched}
              maxLength={PARTNER_NUMBER_MAX_LENGTH + 10}
              autoComplete="off"
              className="tabular-nums md:max-w-60"
              onChange={(event) => {
                form.setValue("numberTouched", true);
                field.onChange(event.target.value);
              }}
              onBlur={field.onBlur}
            />
          )}
        />
        <div className="grid gap-4 md:grid-cols-2">
          {editing ? (
            <LabeledValueList>
              <LabeledValue label={PARTNER_FORM_TEXTS.seller} value={contract.seller_name ?? PARTNER_FORM_TEXTS.sellerNoName} />
              <p className="text-sm text-muted-foreground">{PARTNER_FORM_TEXTS.sellerFixed}</p>
            </LabeledValueList>
          ) : (
            <FormField
              control={form.control}
              name="seller"
              label={PARTNER_FORM_TEXTS.seller}
              render={({ field, controlProps }) => (
                <Select
                  value={field.value ?? ""}
                  onValueChange={(id) => {
                    field.onChange(id);
                    if (form.getValues("buyer") === id) {
                      form.setValue("buyer", null, { shouldDirty: true });
                      announce(PARTNER_FORM_TEXTS.buyerCleared);
                    }
                  }}
                >
                  <SelectTrigger {...controlProps} ref={field.ref} onBlur={field.onBlur} className="w-full">
                    <SelectValue placeholder="Escolha o sócio" />
                  </SelectTrigger>
                  <SelectContent>
                    {sellers.map((option) => (
                      <SelectItem key={option.id} value={option.id}>
                        {option.name}
                      </SelectItem>
                    ))}
                  </SelectContent>
                </Select>
              )}
            />
          )}
          <FormField
            control={form.control}
            name="buyer"
            label={PARTNER_FORM_TEXTS.buyer}
            description={!canReadPartners ? PARTNERS_NO_PERMISSION : undefined}
            render={({ field, controlProps }) => (
              <PartnerCombobox
                {...controlProps}
                ref={field.ref}
                value={field.value}
                onChange={(id, record) => {
                  if (id !== null && id === seller) {
                    field.onChange(null);
                    announce(PARTNER_FORM_TEXTS.buyerCleared);
                    return;
                  }
                  void record;
                  field.onChange(id);
                }}
                onBlur={field.onBlur}
              />
            )}
          />
          {editing ? (
            <LabeledValueList>
              <LabeledValue label={PARTNER_FORM_TEXTS.product} value={contract.product_name} />
              <LabeledValue label={PARTNER_FORM_TEXTS.harvest} value={contract.harvest_name} />
            </LabeledValueList>
          ) : (
            <>
              <FormField
                control={form.control}
                name="product"
                label={PARTNER_FORM_TEXTS.product}
                description={!canReadProducts ? PRODUCTS_NO_PERMISSION : undefined}
                render={({ field, controlProps }) => (
                  <ProductCombobox
                    {...controlProps}
                    ref={field.ref}
                    category={GRAIN_CATEGORY}
                    value={field.value}
                    onChange={(id, record) => {
                      if (record) queryClient.setQueryData(productKeys.detail(record.id), record);
                      if (id !== field.value && field.value !== null) {
                        form.setValue("harvest", null);
                        setChosenHarvestName(null);
                      }
                      field.onChange(id);
                    }}
                    onBlur={field.onBlur}
                  />
                )}
              />
              <FormField
                control={form.control}
                name="harvest"
                label={PARTNER_FORM_TEXTS.harvest}
                description={
                  !canReadHarvests
                    ? HARVESTS_NO_PERMISSION
                    : !values.product
                      ? PARTNER_FORM_TEXTS.firstProduct
                      : suggestedHarvest && values.harvest === suggestedHarvest.id
                        ? "Sugerida"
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
                      field.onChange(id);
                      setChosenHarvestName(harvest?.name ?? null);
                      if (harvest && !form.getFieldState("deliveryUntil").isDirty) {
                        form.setValue("deliveryUntil", deliveryEndOf(harvest, form.getValues("deliveryFrom")));
                      }
                    }}
                    onBlur={field.onBlur}
                  />
                )}
              />
            </>
          )}
          <FormField
            control={form.control}
            name="quantity"
            label={PARTNER_FORM_TEXTS.quantity}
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
          <FormField
            control={form.control}
            name="price"
            label={PARTNER_FORM_TEXTS.price}
            render={({ field, controlProps }) => (
              <MoneyInput
                {...controlProps}
                ref={field.ref}
                name={field.name}
                value={field.value}
                onChange={field.onChange}
                onBlur={field.onBlur}
                suffix={PARTNER_FORM_TEXTS.per}
                className="md:max-w-60"
              />
            )}
          />
        </div>
        <SellerBalanceHint
          sellerId={editing ? contract.seller_id : seller}
          sellerName={editing ? (contract.seller_name ?? PARTNER_FORM_TEXTS.sellerNoName) : sellerName(sellers, seller)}
          productId={editing ? contract.product_id : (values.product ?? null)}
          harvestId={editing ? contract.harvest_id : (values.harvest ?? null)}
          harvestName={editing ? contract.harvest_name : (chosenHarvestName ?? (suggestedHarvest && values.harvest === suggestedHarvest.id ? suggestedHarvest.name : "a safra escolhida"))}
          quantity={quantity}
          {...(editing ? { excludeId: contract.id, savedQuantity: contract.quantity } : {})}
        />
      </section>
      <section className="flex flex-col gap-4" aria-labelledby="secao-entrega">
        <h2 id="secao-entrega" className="text-lg font-medium">
          {PARTNER_FORM_TEXTS.delivery}
        </h2>
        <div className="grid gap-4 md:grid-cols-2">
          <FormField
            control={form.control}
            name="deliveryFrom"
            label={PARTNER_FORM_TEXTS.from}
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
            label={PARTNER_FORM_TEXTS.until}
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
          label={PARTNER_FORM_TEXTS.notes}
          optional
          render={({ field, controlProps }) => (
            <Textarea {...controlProps} ref={field.ref} name={field.name} value={field.value} rows={3} onChange={field.onChange} onBlur={field.onBlur} />
          )}
        />
      </section>
    </>
  );
}

function FormSkeleton() {
  return (
    <div className="flex flex-col gap-4" aria-busy="true">
      <Skeleton className="h-10 w-full" />
      <Skeleton className="h-10 w-full" />
      <Skeleton className="h-10 w-full" />
    </div>
  );
}

export function prefillOf(search: URLSearchParams): Partial<PartnerContractFormInput> {
  const prefill: Partial<PartnerContractFormInput> = {};
  const seller = search.get("socio");
  const product = search.get("produto");
  const harvest = search.get("safra");
  if (seller) prefill.seller = seller;
  if (product) prefill.product = product;
  if (harvest) prefill.harvest = harvest;
  return prefill;
}

type FormShellProps = { contract: PartnerContract | null; sellers: readonly SellerOption[]; prefill?: Partial<PartnerContractFormInput> };

function PartnerContractFormBody({ contract, sellers, prefill = {} }: FormShellProps) {
  const router = useFormRouter();
  const editing = contract !== null;
  const register = useRegisterPartnerContract();
  const { companyId, renew: renewKey } = useRegisterKey(REGISTER_PARTNER_CONTRACT_PATH);
  const outcome = useRegisterOutcome();
  const answerLost = useRef(false);
  const canReadContracts = useCan("partner_contract:read");
  const leavePath = canReadContracts ? PARTNER_CONTRACTS_PATH : "/";
  const update = useUpdatePartnerContract(contract?.id ?? "");
  const [announcement, setAnnouncement] = useState("");
  const [conflict, setConflict] = useState(false);
  const form = useForm<PartnerContractFormInput, unknown, PartnerContractFormValues>({
    resolver: zodResolver(partnerContractSchema({ numberRequired: editing })),
    defaultValues: defaultsOf(contract, prefill),
  });
  const queryClient = useQueryClient();
  const back = () => router.push(contract ? partnerContractPath(contract.id) : leavePath);

  const onSubmit = async (valid: PartnerContractFormValues) => {
    setConflict(false);
    try {
      if (contract) {
        const body = changesOf(contract, valid);
        if (Object.keys(body).length > 1) await update.mutateAsync(body);
        notify.success(PARTNER_FORM_TEXTS.saved);
        router.push(partnerContractPath(contract.id));
        return;
      }
      const { contract: created, alreadySaved } = await register.mutateAsync({
        answerLost: answerLost.current,
        ...(valid.number && valid.number !== valid.numberSuggestion ? { number: valid.number } : {}),
        seller_id: valid.seller_id,
        buyer_id: valid.buyer_id,
        product_id: valid.product_id,
        harvest_id: valid.harvest_id,
        quantity: valid.quantity,
        price_per_sack: valid.price_per_sack,
        delivery_from: valid.delivery_from,
        delivery_until: valid.delivery_until,
        ...(valid.notes ? { notes: valid.notes } : {}),
      });
      outcome.saved(alreadySaved, PARTNER_FORM_TEXTS.done(created.number));
      const activeCompanyId = getActiveCompanyId();
      const companyChanged = Boolean(activeCompanyId) && activeCompanyId !== companyId;
      router.push(canReadContracts && !companyChanged ? partnerContractPath(created.id) : leavePath);
    } catch (error) {
      if (!contract && outcome.refusedAfterLeaving(error)) return;
      if (isFirstAnswerLost(error)) answerLost.current = true;
      if (isApiError(error) && error.status === 409 && error.code === "conflict") setConflict(true);
      throw error;
    }
  };

  const refresh = () => {
    setConflict(false);
    if (contract) void queryClient.invalidateQueries({ queryKey: ["finance", "partner-contracts", "detail", contract.id] });
  };

  return (
    <Form form={form} onSubmit={onSubmit} apiErrors={API_ERRORS} className="gap-6">
      <p aria-live="polite" className="sr-only">
        {announcement}
      </p>
      {conflict ? (
        <Alert variant="destructive" role="alert" tabIndex={-1}>
          <AlertDescription className="flex flex-col items-start gap-3">
            <p>{PARTNER_FORM_TEXTS.conflict}</p>
            <Button type="button" variant="outline" className="text-foreground" onClick={refresh}>
              {PARTNER_FORM_TEXTS.refresh}
            </Button>
          </AlertDescription>
        </Alert>
      ) : null}
      <EarlierRecordActions
        href={canReadContracts ? PARTNER_CONTRACTS_PATH : undefined}
        label="Ver contratos de sócios"
        onRegisterAsNew={() => {
          renewKey();
          answerLost.current = false;
        }}
      />
      <PartnerContractFields form={form} contract={contract} sellers={sellers} announce={setAnnouncement} />
      <FormActions
        submitLabel={editing ? PARTNER_FORM_TEXTS.save : PARTNER_FORM_TEXTS.submit}
        pendingLabel={editing ? PARTNER_FORM_TEXTS.saving : PARTNER_FORM_TEXTS.submitting}
        onCancel={back}
      />
    </Form>
  );
}

function NoShareholders() {
  const isOwner = useActiveCompany()?.membership.role === "owner";
  return (
    <EmptyState
      icon={FileUser}
      title={PARTNER_FORM_TEXTS.noShareholderTitle}
      description={isOwner ? PARTNER_FORM_TEXTS.noShareholderText : `${PARTNER_FORM_TEXTS.noShareholderText} ${PARTNER_FORM_TEXTS.noShareholderOthers}`}
      action={
        isOwner ? (
          <Button asChild>
            <Link href={SETTINGS_SHAREHOLDERS_PATH}>{PARTNER_FORM_TEXTS.noShareholderOwner}</Link>
          </Button>
        ) : undefined
      }
    />
  );
}

export function PartnerContractNewPage() {
  const canCreate = useCan("partner_contract:create");
  const canReadContracts = useCan("partner_contract:read");
  const company = useActiveCompany()?.company;
  const isFarm = company?.kind === "farm";
  const search = useSearchParams();
  const sellers = useSellerOptions(canCreate && !isFarm);
  if (isFarm) return <NotAvailableState />;
  if (!canCreate) return <ForbiddenState />;
  const prefill = prefillOf(search ?? new URLSearchParams());
  if (prefill.seller && !sellers.options.some((option) => option.id === prefill.seller)) delete prefill.seller;
  return (
    <div className="mx-auto flex w-full max-w-2xl flex-col gap-6">
      <DocumentTitle title={PARTNER_FORM_TEXTS.newTitle} />
      <PageHeader
        title={PARTNER_FORM_TEXTS.newTitle}
        description={PARTNER_FORM_TEXTS.description}
        breadcrumb={<PageBreadcrumb trail={canReadContracts ? TRAIL : [{ label: TRAIL[0].label }]} current={PARTNER_FORM_TEXTS.newTitle} />}
      />
      {sellers.isPending ? (
        <FormSkeleton />
      ) : sellers.error ? (
        <ErrorAlert message="Não foi possível carregar os sócios." onRetry={() => window.location.reload()} />
      ) : sellers.options.length === 0 ? (
        <NoShareholders />
      ) : (
        <PartnerContractFormBody key={company?.id} contract={null} sellers={sellers.options} prefill={prefill} />
      )}
    </div>
  );
}

function ClosedContract({ contract }: { contract: PartnerContract }) {
  const canUpdate = useCan("partner_contract:update");
  return (
    <div className="flex flex-col gap-4">
      <Alert variant="info" role="status">
        <AlertDescription className="flex flex-col items-start gap-3">
          <p>{PARTNER_FORM_TEXTS.closed}</p>
          {canUpdate ? (
            <Button asChild variant="outline">
              <Link href={partnerContractPath(contract.id)}>Reabrir contrato</Link>
            </Button>
          ) : null}
        </AlertDescription>
      </Alert>
      <LabeledValueList>
        <LabeledValue label="Número" value={contract.number} />
        <LabeledValue label={PARTNER_FORM_TEXTS.seller} value={contract.seller_name} />
        <LabeledValue label={PARTNER_FORM_TEXTS.buyer} value={contract.buyer_name} />
        <LabeledValue label="Produto · Safra" value={productLine(contract)} />
        <LabeledValue label={PARTNER_FORM_TEXTS.quantity} value={`${sacks(contract.quantity)} (${kilos(contract.quantity)})`} />
        <LabeledValue label={PARTNER_FORM_TEXTS.price} value={formatMoney(contract.price_per_sack)} />
        <LabeledValue
          label={PARTNER_FORM_TEXTS.delivery}
          value={`${formatCalendarDate(contract.delivery_from)} a ${formatCalendarDate(contract.delivery_until)}`}
        />
        <LabeledValue label={PARTNER_FORM_TEXTS.notes} value={contract.notes} />
      </LabeledValueList>
    </div>
  );
}

export function PartnerContractEditPage({ id }: { id: string }) {
  const canRead = useCan("partner_contract:read");
  const canUpdate = useCan("partner_contract:update");
  const isFarm = useActiveCompany()?.company.kind === "farm";
  const contract = usePartnerContract(id);
  if (isFarm) return <NotAvailableState />;
  if (!canRead) return <ForbiddenState />;
  if (contract.isLoadingError && isApiError(contract.error) && contract.error.status === 404) {
    return <NotFoundState listName="contratos de sócios" listHref={PARTNER_CONTRACTS_PATH} />;
  }
  if (contract.isLoadingError && isApiError(contract.error) && contract.error.status === 403) return <ForbiddenState />;
  const data = contract.data;
  const title = data ? fullName(data) : "Editar contrato de sócio";
  return (
    <div className="mx-auto flex w-full max-w-2xl flex-col gap-6">
      <DocumentTitle title={data ? `Editar ${fullName(data)}` : title} />
      <PageHeader
        title={title}
        breadcrumb={
          <PageBreadcrumb
            trail={data ? [...TRAIL, { label: data.number, href: partnerContractPath(data.id) }] : TRAIL}
            current="Editar"
          />
        }
      />
      {contract.isLoadingError ? (
        <ErrorAlert message={contract.error.message} onRetry={() => void contract.refetch()} />
      ) : !data ? (
        <FormSkeleton />
      ) : data.status === "closed" || !canUpdate ? (
        <>
          {!canUpdate && data.status === "open" ? (
            <Alert variant="info" role="status">
              <AlertDescription>Você pode ver estes dados, mas não pode alterá-los.</AlertDescription>
            </Alert>
          ) : null}
          <ClosedContract contract={data} />
        </>
      ) : (
        <PartnerContractFormBody key={data.version} contract={data} sellers={[]} />
      )}
    </div>
  );
}
