"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { ChevronDown, CircleAlert, Info } from "lucide-react";
import Link from "next/link";
import { useRouter } from "next/navigation";
import { useId, useRef, useState } from "react";
import { useForm, useFormState, type UseFormReturn } from "react-hook-form";

import { DateInput } from "@/components/shared/date-input";
import { EarlierRecordActions } from "@/components/shared/earlier-record-actions";
import { ErrorAlert } from "@/components/shared/error-state";
import { Form } from "@/components/shared/form";
import { FormActions } from "@/components/shared/form-actions";
import { FormField } from "@/components/shared/form-field";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { LabeledValue, LabeledValueList } from "@/components/shared/labeled-value";
import { NameInput } from "@/components/shared/name-input";
import { NotFoundState } from "@/components/shared/not-found-state";
import { PageBreadcrumb } from "@/components/shared/page-breadcrumb";
import { PageHeader } from "@/components/shared/page-header";
import { PRODUCTS_NO_PERMISSION, ProductCombobox } from "@/components/shared/product-combobox";
import { QuantityInput } from "@/components/shared/quantity-input";
import { PendingButton } from "@/components/shared/pending-button";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Collapsible, CollapsibleContent, CollapsibleTrigger } from "@/components/ui/collapsible";
import { Input } from "@/components/ui/input";
import { Skeleton } from "@/components/ui/skeleton";
import { Textarea } from "@/components/ui/textarea";
import { useActiveCompany, useCan } from "@/lib/account/active-company-context";
import { useMe } from "@/lib/account/queries";
import { errorMessage, isApiError } from "@/lib/api/api-error";
import {
  ALREADY_SAVED_MESSAGE,
  REGISTER_KEY_ERRORS,
  isFirstAnswerLost,
  useRegisterKey,
} from "@/lib/api/register-key";
import { sayReadError } from "@/lib/api/say-read-error";
import { getActiveCompanyId } from "@/lib/active-company";
import type { ApiErrorOptions } from "@/lib/form-errors";
import { formatCalendarDate } from "@/lib/formatters";
import { notify } from "@/lib/notify";
import { todayInBrasilia } from "@/lib/period";
import { DECIMAL_QUANTITY_MESSAGES } from "@/lib/units";
import { useMediaQuery } from "@/lib/use-media-query";
import { useRegisterOutcome } from "@/lib/use-register-outcome";

import { procurementKeys } from "../api/keys";
import {
  REGISTER_PURCHASE_REQUEST_PATH,
  fetchPersonNames,
  usePurchaseRequest,
  useRegisterPurchaseRequest,
  useUpdatePurchaseRequest,
  type PurchaseRequest,
  type UpdatePurchaseRequestBody,
} from "../api/purchase-requests";
import { PURCHASE_UNITS, TEXT_MAX, quantityText } from "../lib/labels";
import { REQUESTS_PATH, requestHref } from "../lib/paths";
import { requestSchema, type RequestInput, type RequestValues } from "../schemas/procurement-schemas";

export const FORM_TEXTS = {
  markFell: "Item corrigido. Como o total da escolhida mudou, escolha de novo.",
  newTitle: "Novo pedido",
  itemExample: "Exemplo: Cimento CP-II 50 kg, ou Solda do eixo da carreta.",
  productHelp:
    "Escolha se o item é um produto que a companhia guarda no estoque, como óleo ou peça. O financeiro sugere lançá-lo no estoque quando comprar.",
  grainNote: "É grão: use a compra de grão.",
  itemFilled: "Item preenchido com o nome do produto.",
  more: "Mais detalhes (opcional)",
  register: "Registrar pedido",
  registerAnother: "Registrar e pedir outro",
  saved: "Alterações salvas.",
  choiceLocked: "A loja já foi escolhida. Desfaça a escolha no pedido para mudar o item e a quantidade.",
  boughtLocked: "O pedido já foi comprado. Desfaça a compra no pedido para mudar o item e a quantidade.",
  quotesFollow: "Os totais das cotações acompanham a quantidade.",
  canceled: "O pedido está cancelado e não pode mais mudar.",
  conflictHint: "Ao atualizar, o que você digitou se perde.",
};

const STALE_CODES = new Set([
  "purchase_request_choice_made",
  "purchase_request_bought",
  "purchase_request_canceled",
  "purchase_request_not_bought",
]);

const API_ERRORS: ApiErrorOptions<RequestInput> = {
  fields: { quantity: "amount", unit: "amount" },
  codes: { product_is_grain: "product_id", not_found: "alert", ...REGISTER_KEY_ERRORS },
};

type Form_ = UseFormReturn<RequestInput, unknown, RequestValues>;

function productOptionState(product: { category: string }) {
  return product.category === "grain" ? { disabled: true, note: FORM_TEXTS.grainNote } : undefined;
}

function ItemField({ form, autoFocus }: { form: Form_; autoFocus?: boolean }) {
  return (
    <FormField
      control={form.control}
      name="item"
      label="Item ou serviço"
      description={FORM_TEXTS.itemExample}
      render={({ field, controlProps }) => (
        <Input {...controlProps} {...field} autoComplete="off" maxLength={TEXT_MAX} autoFocus={autoFocus} className="max-md:h-11" />
      )}
    />
  );
}

function QuantityField({ form, note }: { form: Form_; note?: string }) {
  return (
    <FormField
      control={form.control}
      name="amount"
      label="Quantidade"
      note={note}
      render={({ field, controlProps, fieldState }) => (
        <QuantityInput
          {...controlProps}
          base="decimal"
          units={PURCHASE_UNITS}
          stackOnPhone
          name={field.name}
          ref={field.ref}
          value={field.value}
          onChange={field.onChange}
          onBlur={field.onBlur}
          unitInvalid={fieldState.error?.message === DECIMAL_QUANTITY_MESSAGES.unit}
        />
      )}
    />
  );
}

function ProductField({ form, onStatus }: { form: Form_; onStatus: (text: string) => void }) {
  const canRead = useCan("product:read");
  const filledWith = useRef<string | null>(null);
  if (!canRead) {
    return (
      <div className="flex flex-col gap-1 text-sm">
        <span className="font-medium">Produto do estoque (opcional)</span>
        <span className="text-muted-foreground">{PRODUCTS_NO_PERMISSION}</span>
      </div>
    );
  }
  return (
    <FormField
      control={form.control}
      name="product_id"
      label="Produto do estoque"
      optional
      description={FORM_TEXTS.productHelp}
      render={({ field, controlProps }) => (
        <ProductCombobox
          {...controlProps}
          ref={field.ref}
          value={field.value}
          onBlur={field.onBlur}
          clearLabel="Limpar produto"
          optionState={productOptionState}
          onChange={(value, product) => {
            field.onChange(value);
            if (!product) return;
            const item = form.getValues("item").trim();
            if (item === "" || item === filledWith.current) {
              form.setValue("item", product.name, { shouldDirty: true, shouldValidate: form.formState.isSubmitted });
              onStatus(FORM_TEXTS.itemFilled);
            }
            filledWith.current = product.name;
          }}
        />
      )}
    />
  );
}

function PersonField({ form, name, label }: { form: Form_; name: "requested_by" | "bought_by"; label: string }) {
  return (
    <FormField
      control={form.control}
      name={name}
      label={label}
      render={({ field, controlProps }) => (
        <NameInput
          {...controlProps}
          name={field.name}
          ref={field.ref}
          value={field.value}
          onChange={field.onChange}
          onBlur={field.onBlur}
          suggest={fetchPersonNames}
          suggestKey={procurementKeys.personNames}
          className="max-md:h-11"
        />
      )}
    />
  );
}

function DateField({ form, name, label }: { form: Form_; name: "requested_on" | "bought_on"; label: string }) {
  return (
    <FormField
      control={form.control}
      name={name}
      label={label}
      render={({ field, controlProps }) => (
        <DateInput {...controlProps} name={field.name} ref={field.ref} value={field.value} onChange={field.onChange} onBlur={field.onBlur} />
      )}
    />
  );
}

function NotesField({ form }: { form: Form_ }) {
  return (
    <FormField
      control={form.control}
      name="notes"
      label="Observações"
      optional
      render={({ field, controlProps }) => (
        <Textarea
          {...controlProps}
          {...field}
          rows={2}
          maxLength={TEXT_MAX}
          onKeyDown={(event) => {
            if (event.key === "Enter") event.stopPropagation();
          }}
        />
      )}
    />
  );
}

function MoreDetails({ form }: { form: Form_ }) {
  const [opened, setOpened] = useState(false);
  const { errors } = useFormState({ control: form.control, name: ["requested_on", "notes"] });
  const open = opened || Boolean(errors.requested_on || errors.notes);
  return (
    <Collapsible open={open} onOpenChange={setOpened}>
      <CollapsibleTrigger asChild>
        <Button type="button" variant="ghost" className="-ml-3" aria-expanded={open}>
          <ChevronDown aria-hidden="true" className={open ? "rotate-180" : undefined} />
          {FORM_TEXTS.more}
        </Button>
      </CollapsibleTrigger>
      <CollapsibleContent className="flex flex-col gap-4 pt-2">
        <DateField form={form} name="requested_on" label="Data do pedido" />
        <NotesField form={form} />
      </CollapsibleContent>
    </Collapsible>
  );
}

function NewRequestForm({ me }: { me: string }) {
  const router = useRouter();
  const register = useRegisterPurchaseRequest();
  const { companyId, renew: renewKey } = useRegisterKey(REGISTER_PURCHASE_REQUEST_PATH);
  const outcome = useRegisterOutcome();
  const answerLost = useRef(false);
  const repeatAnother = useRef(false);
  const canRead = useCan("purchase_request:read");
  const isDesktop = useMediaQuery("(min-width: 768px)", true);
  const formId = useId();
  const again = useRef(false);
  const [today] = useState(() => todayInBrasilia());
  const [status, setStatus] = useState("");
  const [round, setRound] = useState(0);
  const defaults = (requestedBy: string): RequestInput => ({
    item: "",
    amount: { quantity: null, unit: null },
    product_id: null,
    requested_by: requestedBy,
    requested_on: today,
    notes: "",
    bought_on: "",
    bought_by: "",
  });
  const form = useForm<RequestInput, unknown, RequestValues>({
    resolver: zodResolver(requestSchema(today)),
    mode: "onTouched",
    defaultValues: defaults(me),
  });

  const onSubmit = async (values: RequestValues) => {
    const keepGoing = again.current;
    again.current = false;
    repeatAnother.current = keepGoing;
    const sent = {
      item: values.item,
      quantity: values.amount.quantity,
      unit: values.amount.unit,
      requested_by: values.requested_by,
      ...(values.product_id ? { product_id: values.product_id } : {}),
      ...(values.notes ? { notes: values.notes } : {}),
      ...(values.requested_on && values.requested_on !== today ? { requested_on: values.requested_on } : {}),
    };
    let result: Awaited<ReturnType<typeof register.mutateAsync>>;
    try {
      result = await register.mutateAsync({ ...sent, answerLost: answerLost.current });
    } catch (error) {
      if (outcome.refusedAfterLeaving(error)) return;
      if (isFirstAnswerLost(error)) answerLost.current = true;
      throw error;
    }
    answerLost.current = false;
    const { request: saved, alreadySaved } = result;
    const done = `Pedido ${saved.number} registrado.`;
    outcome.saved(alreadySaved, done);
    if (outcome.hasLeft()) return;
    const activeCompanyId = getActiveCompanyId();
    if (activeCompanyId && activeCompanyId !== companyId) {
      router.push(REQUESTS_PATH);
      return;
    }
    if (!keepGoing) {
      router.push(requestHref(saved.id));
      return;
    }
    form.reset(defaults(values.requested_by));
    setRound((count) => count + 1);
    setStatus(`${alreadySaved ? ALREADY_SAVED_MESSAGE : done} Formulário limpo.`);
    form.setFocus("item");
  };

  const another = (
    <PendingButton
      type="submit"
      form={formId}
      variant="outline"
      pending={form.formState.isSubmitting}
      pendingLabel="Registrando…"
      onClick={() => {
        again.current = true;
      }}
      className="max-md:w-full"
    >
      {FORM_TEXTS.registerAnother}
    </PendingButton>
  );

  return (
    <>
      <PageHeader
        title={FORM_TEXTS.newTitle}
        breadcrumb={<PageBreadcrumb trail={[{ label: "Pedidos de compra", href: REQUESTS_PATH }]} current={FORM_TEXTS.newTitle} />}
        primaryAction={isDesktop ? null : another}
      />
      <Form id={formId} form={form} onSubmit={onSubmit} apiErrors={API_ERRORS} className="gap-5">
        <EarlierRecordActions
          href={canRead ? REQUESTS_PATH : undefined}
          label="Ver pedidos de compra"
          onRegisterAsNew={() => {
            renewKey();
            answerLost.current = false;
            again.current = repeatAnother.current;
          }}
        />
        <ItemField form={form} autoFocus />
        <QuantityField form={form} />
        <ProductField key={round} form={form} onStatus={setStatus} />
        <PersonField form={form} name="requested_by" label="Solicitado por" />
        <MoreDetails key={`more-${round}`} form={form} />
        <p role="status" className="sr-only">
          {status}
        </p>
        <FormActions
          submitLabel={FORM_TEXTS.register}
          pendingLabel="Registrando…"
          onCancel={() => router.push(REQUESTS_PATH)}
          secondaryAction={isDesktop ? another : undefined}
        />
      </Form>
    </>
  );
}

function lockReason(status: string): string | null {
  if (status === "awaiting_approval" || status === "approved") return FORM_TEXTS.choiceLocked;
  if (status === "bought") return FORM_TEXTS.boughtLocked;
  return null;
}

function editDefaults(request: PurchaseRequest): RequestInput {
  return {
    item: request.item,
    amount: { quantity: request.quantity, unit: request.unit },
    product_id: request.product_id,
    requested_by: request.requested_by,
    requested_on: request.requested_on,
    notes: request.notes ?? "",
    bought_on: request.bought?.bought_on ?? "",
    bought_by: request.bought?.bought_by ?? "",
  };
}

export function updateBodyOf(values: RequestValues, request: PurchaseRequest, locked: boolean): UpdatePurchaseRequestBody {
  const body: UpdatePurchaseRequestBody = {};
  if (!locked) {
    if (values.item !== request.item) body.item = values.item;
    if (values.product_id !== request.product_id) body.product_id = values.product_id;
    if (values.amount.quantity !== request.quantity) body.quantity = values.amount.quantity;
    if (values.amount.unit !== request.unit) body.unit = values.amount.unit;
  }
  if (values.requested_by !== request.requested_by) body.requested_by = values.requested_by;
  if (values.requested_on && values.requested_on !== request.requested_on) body.requested_on = values.requested_on;
  if (values.notes !== (request.notes ?? "")) body.notes = values.notes === "" ? null : values.notes;
  if (request.bought) {
    if (values.bought_on && values.bought_on !== request.bought.bought_on) body.bought_on = values.bought_on;
    if (values.bought_by.trim() !== request.bought.bought_by) body.bought_by = values.bought_by.trim();
  }
  return body;
}

function ReadOnlyRequest({ request, canceled }: { request: PurchaseRequest; canceled: boolean }) {
  return (
    <div className="flex flex-col gap-5">
      {canceled ? (
        <Alert variant="info">
          <Info aria-hidden="true" />
          <AlertDescription>{FORM_TEXTS.canceled}</AlertDescription>
        </Alert>
      ) : null}
      <LabeledValueList>
        <LabeledValue label="Item ou serviço" value={request.item} />
        <LabeledValue label="Quantidade" value={quantityText(request)} />
        {request.product_id ? <LabeledValue label="Produto do estoque" value={request.product_name ?? "Produto removido"} /> : null}
        <LabeledValue label="Solicitado por" value={request.requested_by} />
        <LabeledValue label="Data do pedido" value={formatCalendarDate(request.requested_on)} />
        <LabeledValue label="Observações" value={request.notes} />
      </LabeledValueList>
      <div>
        <Button asChild variant="outline">
          <Link href={requestHref(request.id)}>Voltar</Link>
        </Button>
      </div>
    </div>
  );
}

function EditRequestForm({ request, onRefresh }: { request: PurchaseRequest; onRefresh: () => void }) {
  const router = useRouter();
  const update = useUpdatePurchaseRequest(request.id);
  const [today] = useState(() => todayInBrasilia());
  const [problem, setProblem] = useState<{ message: string; conflict: boolean } | null>(null);
  const locked = lockReason(request.status);
  const bought = request.status === "bought";
  const form = useForm<RequestInput, unknown, RequestValues>({
    resolver: zodResolver(requestSchema(today, bought)),
    mode: "onTouched",
    defaultValues: editDefaults(request),
  });

  const back = () => router.push(requestHref(request.id));

  const onSubmit = async (values: RequestValues) => {
    const body = updateBodyOf(values, request, locked !== null);
    if (Object.keys(body).length === 0) {
      back();
      return;
    }
    setProblem(null);
    try {
      const saved = await update.mutateAsync({ ...body, version: request.version });
      notify.success(request.mark && saved.mark === null ? FORM_TEXTS.markFell : FORM_TEXTS.saved);
    } catch (error) {
      if (isApiError(error) && (error.code === "conflict" || STALE_CODES.has(error.code))) {
        setProblem({ message: error.message, conflict: error.code === "conflict" });
        return;
      }
      throw error;
    }
    back();
  };

  return (
    <Form form={form} onSubmit={onSubmit} apiErrors={API_ERRORS} className="gap-6">
      {problem ? (
        <Alert variant="destructive" role="alert">
          <CircleAlert aria-hidden="true" />
          <AlertDescription className="flex flex-col items-start gap-2">
            <p>{problem.message}</p>
            {problem.conflict ? (
              <>
                <p>{FORM_TEXTS.conflictHint}</p>
                <Button type="button" variant="outline" size="sm" onClick={onRefresh}>
                  Atualizar
                </Button>
              </>
            ) : (
              <Link href={requestHref(request.id)} className="font-medium underline underline-offset-4">
                Ver o pedido
              </Link>
            )}
          </AlertDescription>
        </Alert>
      ) : null}
      <section aria-labelledby="section-request" className="flex flex-col gap-4">
        <h2 id="section-request" className="text-lg font-semibold">
          O pedido
        </h2>
        {locked ? (
          <div className="flex flex-col gap-2">
            <LabeledValueList>
              <LabeledValue label="Item ou serviço" value={request.item} />
              <LabeledValue label="Quantidade" value={quantityText(request)} />
              {request.product_id ? (
                <LabeledValue label="Produto do estoque" value={request.product_name ?? "Produto removido"} />
              ) : null}
            </LabeledValueList>
            <p className="text-sm text-muted-foreground">{locked}</p>
          </div>
        ) : (
          <>
            <ItemField form={form} />
            <QuantityField form={form} note={request.status === "quoting" ? FORM_TEXTS.quotesFollow : undefined} />
            <ProductField form={form} onStatus={() => undefined} />
          </>
        )}
      </section>
      <section aria-labelledby="section-who" className="flex flex-col gap-4 border-t pt-6">
        <h2 id="section-who" className="text-lg font-semibold">
          Quem pediu
        </h2>
        <PersonField form={form} name="requested_by" label="Solicitado por" />
        <DateField form={form} name="requested_on" label="Data do pedido" />
        <NotesField form={form} />
      </section>
      {bought ? (
        <section aria-labelledby="section-bought" className="flex flex-col gap-4 border-t pt-6">
          <h2 id="section-bought" className="text-lg font-semibold">
            A compra
          </h2>
          <DateField form={form} name="bought_on" label="Data da compra" />
          <PersonField form={form} name="bought_by" label="Quem comprou" />
        </section>
      ) : null}
      <FormActions submitLabel="Salvar" pendingLabel="Salvando…" onCancel={back} />
    </Form>
  );
}

function EditPage({ id }: { id: string }) {
  const canUpdate = useCan("purchase_request:update");
  const request = usePurchaseRequest(id);
  if (request.isLoadingError && isApiError(request.error) && request.error.status === 403) return <ForbiddenState />;
  if (request.isLoadingError && isApiError(request.error) && request.error.status === 404) {
    return <NotFoundState listName="pedidos de compra" listHref={REQUESTS_PATH} />;
  }
  const data = request.data;
  const title = data ? `Editar pedido ${data.number}` : "Editar pedido";
  const trail = data
    ? ([
        { label: "Pedidos de compra", href: REQUESTS_PATH },
        { label: `Pedido ${data.number}`, href: requestHref(data.id) },
      ] as const)
    : ([{ label: "Pedidos de compra", href: REQUESTS_PATH }] as const);
  return (
    <div className="mx-auto w-full max-w-2xl">
      <PageHeader title={title} breadcrumb={<PageBreadcrumb trail={trail} current="Editar" />} />
      {!data ? (
        request.error ? (
          <ErrorAlert message={errorMessage(request.error)} onRetry={() => void request.refetch()} />
        ) : (
          <div className="flex flex-col gap-4" aria-busy="true">
            <Skeleton className="h-40" />
            <Skeleton className="h-32" />
          </div>
        )
      ) : data.status === "canceled" || !canUpdate ? (
        <ReadOnlyRequest request={data} canceled={data.status === "canceled"} />
      ) : (
        <EditRequestForm key={data.version} request={data} onRefresh={() => void request.refetch({ throwOnError: true }).catch(sayReadError)} />
      )}
    </div>
  );
}

export function NewPurchaseRequestPage() {
  const canCreate = useCan("purchase_request:create");
  const companyId = useActiveCompany()?.company.id;
  const me = useMe();
  if (!canCreate) return <ForbiddenState />;
  return (
    <div className="mx-auto w-full max-w-2xl">
      {me.data || me.isError ? (
        <NewRequestForm key={companyId} me={me.data?.name ?? ""} />
      ) : (
        <>
          <PageHeader
            title={FORM_TEXTS.newTitle}
            breadcrumb={<PageBreadcrumb trail={[{ label: "Pedidos de compra", href: REQUESTS_PATH }]} current={FORM_TEXTS.newTitle} />}
          />
          <Skeleton className="h-64" />
        </>
      )}
    </div>
  );
}

export function EditPurchaseRequestPage({ id }: { id: string }) {
  return <EditPage id={id} />;
}

