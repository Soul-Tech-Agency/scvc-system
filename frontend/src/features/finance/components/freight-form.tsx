"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { CircleAlert, Info } from "lucide-react";
import Link from "next/link";
import { useRouter } from "next/navigation";
import { parseAsString, useQueryStates } from "nuqs";
import { useId, useMemo, useRef, useState } from "react";
import { useForm, useWatch } from "react-hook-form";

import { DateInput } from "@/components/shared/date-input";
import { DocumentTitle } from "@/components/shared/document-title";
import { ErrorAlert } from "@/components/shared/error-state";
import { EarlierRecordActions } from "@/components/shared/earlier-record-actions";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { Form } from "@/components/shared/form";
import { FormActions } from "@/components/shared/form-actions";
import { FormField } from "@/components/shared/form-field";
import { DateTime, Money } from "@/components/shared/formatted-values";
import { LabeledValue, LabeledValueList } from "@/components/shared/labeled-value";
import { MoneyInput } from "@/components/shared/money-input";
import { NotFoundState } from "@/components/shared/not-found-state";
import { NumberTextInput } from "@/components/shared/number-text-input";
import { OperationInvoices } from "@/components/shared/operation-invoices";
import { PageBreadcrumb } from "@/components/shared/page-breadcrumb";
import { PageHeader } from "@/components/shared/page-header";
import { PARTNERS_NO_PERMISSION, PartnerCombobox } from "@/components/shared/partner-combobox";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import {
  InputGroup,
  InputGroupAddon,
  InputGroupText,
} from "@/components/ui/input-group";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { Skeleton } from "@/components/ui/skeleton";
import { useActiveCompany, useCan } from "@/lib/account/active-company-context";
import { getActiveCompanyId } from "@/lib/active-company";
import { errorMessage, isApiError } from "@/lib/api/api-error";
import { REGISTER_KEY_ERRORS, isFirstAnswerLost, useRegisterKey } from "@/lib/api/register-key";
import { sayReadError } from "@/lib/api/say-read-error";
import { formatMoney } from "@/lib/formatters";
import type { ApiErrorOptions } from "@/lib/form-errors";
import { notify } from "@/lib/notify";
import { partnerKeys } from "@/lib/records/partners";
import { useFormRouter } from "@/lib/use-form-router";
import { useInitialFocus } from "@/lib/use-initial-focus";
import { useRegisterOutcome } from "@/lib/use-register-outcome";

import {
  REGISTER_FREIGHT_PATH,
  freightQueryOptions,
  useFreight,
  useRegisterFreight,
  useUpdateFreight,
  type Freight,
  type RegisterFreightBody,
  type UpdateFreightBody,
} from "../api/freights";
import { financeTicketKeys } from "../api/keys";
import { ticketQueryOptions, type Ticket } from "../api/stock";
import {
  freightValue,
  measureInputText,
  parseMeasure,
  sanitizeMeasure,
  tonsOfKilograms,
} from "../lib/freight";
import {
  FREIGHT_METHODS,
  FREIGHT_METHOD_TEXTS,
  FREIGHT_TERMS,
  FREIGHT_TERMS_TEXTS,
  REMOVED_CARRIER_LABEL,
  isFreightMethod,
  isFreightTerms,
  type FreightMethod,
  type FreightTerms,
} from "../lib/labels";
import { isForbidden, isNotFound } from "../lib/page-errors";
import { OPERATION_PATHS, ticketPath, titleHref } from "../lib/paths";
import { useSettlementAdvice } from "../lib/settlement-advice";
import { useCanAll } from "../lib/use-can-all";
import { usePoliteText } from "../lib/use-polite-text";
import {
  freightFormSchema,
  payerOf,
  type FreightFormInput,
  type FreightFormValues,
} from "../schemas/freight-schema";
import { BlocksSkeleton, InfoNotice, READ_ONLY_TEXT, RefreshAlert, TitleSkeleton } from "./detail-parts";
import { RadioField } from "@/components/shared/radio-field";
import { RemoveFreightDialog } from "./remove-freight-dialog";
import { TicketField, TICKET_FIELD_TEXTS, directionWord } from "./ticket-field";

export const FREIGHT_FORM_TEXTS = {
  newTitle: "Registrar frete",
  submit: "Registrar frete",
  done: "Frete registrado.",
  saved: "Alterações salvas.",
  carrier: "Transportadora",
  suggested: "Sugerida",
  terms: "Condição do frete",
  payer: "Quem paga",
  companyPays: "A companhia paga",
  otherPays: "O outro lado paga",
  otherPaysSentence: "O outro lado paga este frete. Aqui ele fica só registrado, sem conta a pagar.",
  payerLocked: "Para mudar quem paga, remova este frete e registre outro.",
  payerLockedAsk: "Para mudar quem paga, peça a quem pode remover e registrar o frete de novo.",
  method: "Forma de cobrança",
  dueOn: "Vencimento da conta a pagar",
  informed: "Valor informado pela transportadora",
  paymentShown: "Campos do pagamento mostrados",
  settled:
    "A conta a pagar deste frete já tem baixa, então a transportadora, o valor e o vencimento não podem mudar. Para mudá-los, estorne a baixa na conta.",
  seeTitle: "Ver a conta a pagar",
  updatesTitle: "A conta a pagar do frete é atualizada junto.",
  remove: "Remover frete",
  lostOnRefresh: "Ao atualizar, o que você digitou se perde.",
  list: "Fretes",
  listLower: "fretes",
};

export function payerSentence(direction: string, terms: FreightTerms, companyPays: boolean): string {
  const how = `é uma ${directionWord(direction).toLowerCase()} com ${FREIGHT_TERMS_TEXTS[terms].label}.`;
  return companyPays ? `A companhia paga este frete: ${how}` : `O outro lado paga este frete: ${how}`;
}

export function netWeightHelp(netKg: number): string {
  return `Peso líquido do ticket: ${tonsOfKilograms(netKg)} t. Você pode mudar.`;
}

export function freightTitle(freight: Pick<Freight, "carrier_name">): string {
  return `Frete de ${freight.carrier_name ?? REMOVED_CARRIER_LABEL}`;
}

const API_ERRORS: ApiErrorOptions<FreightFormInput> = {
  codes: {
    not_found: "alert",
    forbidden: "alert",
    conflict: "none",
    title_has_settlements: "none",
    freight_payer_fixed: "none",
    ...REGISTER_KEY_ERRORS,
  },
  fields: {
    carrier_id: "carrier",
    terms: "terms",
    company_pays: "payer",
    "payment.method": "method",
    "payment.rate": "rate",
    "payment.measure": "measure",
    "payment.due_on": "dueOn",
    informed_value: "informedValue",
    ticket_id: "ticket",
  },
};

type Mode = { kind: "create"; ticket: Ticket | null; fromTicket: boolean } | { kind: "edit"; freight: Freight };

function suggestedCarrier(ticket: Ticket | null): string | null {
  return ticket?.participants.find((participant) => participant.partner_type === "carrier")?.partner_id ?? null;
}

function defaultsOf(mode: Mode): FreightFormInput {
  if (mode.kind === "create") {
    return {
      ticket: mode.ticket?.id ?? null,
      ticketDirection: mode.ticket?.direction ?? null,
      carrier: suggestedCarrier(mode.ticket),
      terms: null,
      payer: null,
      method: null,
      rate: null,
      measure: "",
      dueOn: "",
      informedValue: null,
    };
  }
  const { freight } = mode;
  const method = freight.payment?.method;
  return {
    ticket: freight.ticket_id,
    ticketDirection: null,
    carrier: freight.carrier_id,
    terms: isFreightTerms(freight.terms) ? freight.terms : null,
    payer: freight.company_pays ? "company" : "other",
    method: isFreightMethod(method) ? method : null,
    rate: freight.payment?.rate ?? null,
    measure: measureInputText(freight.payment?.measure),
    dueOn: freight.payment?.due_on ?? "",
    informedValue: freight.informed_value,
  };
}

function sameMeasure(a: string | null | undefined, b: string | null): boolean {
  const left = parseMeasure(measureInputText(a));
  const right = parseMeasure(measureInputText(b));
  const leftValue = left.status === "ok" ? left.thousandths : null;
  const rightValue = right.status === "ok" ? right.thousandths : null;
  return leftValue === rightValue;
}

export function freightChanges(
  freight: Freight,
  values: FreightFormValues,
  { paymentLocked, termsLocked }: { paymentLocked: boolean; termsLocked: boolean },
): UpdateFreightBody {
  const body: UpdateFreightBody = {};
  if (!paymentLocked && values.carrier !== freight.carrier_id) body.carrier_id = values.carrier;
  if (!termsLocked && values.terms !== freight.terms) body.terms = values.terms;
  if (values.companyPays && !paymentLocked && values.payment) {
    const before = freight.payment;
    const next = values.payment;
    if (
      !before ||
      before.method !== next.method ||
      before.rate !== next.rate ||
      before.due_on !== next.due_on ||
      !sameMeasure(before.measure, next.measure)
    ) {
      body.payment = {
        method: next.method,
        rate: next.rate,
        due_on: next.due_on,
        ...(next.measure ? { measure: next.measure } : {}),
      };
    }
  }
  if (!values.companyPays && values.informedValue !== freight.informed_value) {
    body.informed_value = values.informedValue;
  }
  return body;
}

export function registerBody(values: FreightFormValues): RegisterFreightBody {
  return {
    carrier_id: values.carrier,
    terms: values.terms,
    ...(values.ticket ? { ticket_id: values.ticket } : { company_pays: values.companyPays }),
    ...(values.payment
      ? {
          payment: {
            method: values.payment.method,
            rate: values.payment.rate,
            due_on: values.payment.due_on,
            ...(values.payment.measure ? { measure: values.payment.measure } : {}),
          },
        }
      : {}),
    ...(!values.companyPays && values.informedValue !== null ? { informed_value: values.informedValue } : {}),
  };
}

function MeasureInput({
  unit,
  value,
  onChange,
  ...props
}: {
  id: string;
  unit: string;
  value: string;
  onChange: (value: string) => void;
  onBlur: () => void;
  name: string;
  ref: (element: HTMLInputElement | null) => void;
  "aria-invalid": true | undefined;
  "aria-describedby": string | undefined;
  "aria-required": true | undefined;
}) {
  return (
    <InputGroup className="md:max-w-60">
      <NumberTextInput
        {...props}
        inputMode="decimal"
        value={value}
        sanitize={sanitizeMeasure}
        onChange={onChange}
        className="text-right tabular-nums max-md:h-11"
        grouped
      />
      <InputGroupAddon align="inline-end">
        <InputGroupText>{unit}</InputGroupText>
      </InputGroupAddon>
    </InputGroup>
  );
}

function ValueLine({ id, value }: { id: string; value: number | null }) {
  const text = value === null ? "" : `Valor do frete: ${formatMoney(value)}`;
  const polite = usePoliteText(text);
  return (
    <>
      {value !== null ? (
        <p id={id} className="font-medium tabular-nums">
          {text}
        </p>
      ) : null}
      <p role="status" className="sr-only">
        {polite}
      </p>
    </>
  );
}

function useTicketAccess() {
  const kind = useActiveCompany()?.company.kind;
  const canRead = useCan("ticket:read");
  return { merchant: kind === "grain_merchant", canRead };
}

function FreightFormBody({ mode }: { mode: Mode }) {
  const router = useFormRouter();
  const queryClient = useQueryClient();
  const valueId = useId();
  const editing = mode.kind === "edit";
  const freight = mode.kind === "edit" ? mode.freight : null;
  const [current, setCurrent] = useState<Freight | null>(freight);
  const paymentLocked = current?.title_has_settlements === true && current.company_pays;
  const termsLocked = current !== null && current.ticket_id !== null;
  const schema = useMemo(() => freightFormSchema({ paymentLocked }), [paymentLocked]);
  const form = useForm<FreightFormInput, unknown, FreightFormValues>({
    resolver: zodResolver(schema),
    mode: "onTouched",
    defaultValues: defaultsOf(mode),
  });
  const register = useRegisterFreight();
  const { companyId, renew: renewKey } = useRegisterKey(REGISTER_FREIGHT_PATH);
  const outcome = useRegisterOutcome();
  const answerLost = useRef(false);
  const update = useUpdateFreight(current?.id ?? "");
  const access = useTicketAccess();
  const canReadPartners = useCan("partner:read");
  const canReadFreights = useCan("freight:read");
  const canRedo = useCanAll("freight:delete", "freight:create", "partner:read");
  const advice = useSettlementAdvice();
  const leavePath = canReadFreights ? OPERATION_PATHS.freights : "/";
  const [ticket, setTicket] = useState<Ticket | null>(mode.kind === "create" ? mode.ticket : null);
  const editTicket = useQuery({
    ...ticketQueryOptions(current?.ticket_id ?? ""),
    enabled: current?.ticket_id != null && access.canRead && access.merchant,
    retry: false,
  });
  const knownTicket = ticket ?? editTicket.data ?? null;
  const [announcement, setAnnouncement] = useState("");
  const [blocking, setBlocking] = useState<{ message: string; conflict: boolean } | null>(null);
  const codeInput = useRef<HTMLInputElement | null>(null);
  const values = useWatch({ control: form.control });
  const terms = values.terms ?? null;
  const method = values.method ?? null;
  const companyPays = payerOf({
    ticketDirection: values.ticketDirection ?? null,
    terms,
    payer: values.payer ?? null,
  });
  const carrier = values.carrier ?? null;
  const suggested = suggestedCarrier(knownTicket);
  const methodTexts = method ? FREIGHT_METHOD_TEXTS[method] : null;
  const measure = parseMeasure(values.measure ?? "");
  const rate = typeof values.rate === "number" ? values.rate : null;
  const preview =
    companyPays && method && rate !== null && rate > 0
      ? method === "fixed"
        ? rate
        : measure.status === "ok"
          ? freightValue(rate, measure.thousandths)
          : null
      : null;
  const shownPayment = useRef(companyPays === true);
  const blockers = canReadPartners || paymentLocked ? [] : [PARTNERS_NO_PERMISSION];

  useInitialFocus(!editing, () => {
    if (mode.kind === "create" && !mode.ticket && access.merchant && access.canRead) codeInput.current?.focus();
    else form.setFocus("carrier");
  });

  const announcePayment = (next: boolean | null) => {
    if (next === true && !shownPayment.current) setAnnouncement(FREIGHT_FORM_TEXTS.paymentShown);
    shownPayment.current = next === true;
  };

  const prefillTons = (chosen: FreightMethod | null, source: Ticket | null) => {
    if (chosen !== "per_ton" || !source || form.getValues("measure").trim() !== "") return;
    form.setValue("measure", tonsOfKilograms(source.net_weight_kg));
  };

  const chooseTicket = (next: Ticket | null) => {
    setTicket(next);
    form.setValue("ticket", next?.id ?? null);
    form.setValue("ticketDirection", next?.direction ?? null);
    if (next) {
      const proposal = suggestedCarrier(next);
      if (proposal && form.getValues("carrier") === null) form.setValue("carrier", proposal);
      prefillTons(form.getValues("method"), next);
      announcePayment(
        payerOf({ ticketDirection: next.direction, terms: form.getValues("terms"), payer: null }),
      );
    }
  };

  const refresh = async () => {
    void queryClient.invalidateQueries({ queryKey: partnerKeys.all });
    if (!current) {
      setBlocking(null);
      return;
    }
    const fresh = await queryClient.fetchQuery({ ...freightQueryOptions(current.id), staleTime: 0 }).catch(sayReadError);
    if (!fresh) return;
    setBlocking(null);
    setCurrent(fresh);
    form.reset(defaultsOf({ kind: "edit", freight: fresh }));
  };

  const handleError = (error: unknown) => {
    if (!isApiError(error)) return;
    if (error.status === 404) {
      void queryClient.invalidateQueries({ queryKey: partnerKeys.all });
      void queryClient.invalidateQueries({ queryKey: financeTicketKeys.all });
    }
    if (error.code === "conflict") setBlocking({ message: error.message, conflict: true });
    if (error.code === "title_has_settlements" || error.code === "freight_payer_fixed") {
      setBlocking({ message: error.message, conflict: false });
    }
  };

  const onSubmit = async (valid: FreightFormValues) => {
    setBlocking(null);
    if (blockers.length > 0) return;
    if (current) {
      const body = freightChanges(current, valid, { paymentLocked, termsLocked });
      if (Object.keys(body).length > 0) {
        try {
          await update.mutateAsync(body);
        } catch (error) {
          handleError(error);
          throw error;
        }
      }
      notify.success(FREIGHT_FORM_TEXTS.saved);
      router.push(OPERATION_PATHS.freights);
      return;
    }
    let alreadySaved: boolean;
    try {
      ({ alreadySaved } = await register.mutateAsync({ ...registerBody(valid), answerLost: answerLost.current }));
    } catch (error) {
      if (isFirstAnswerLost(error)) answerLost.current = true;
      handleError(error);
      if (outcome.refusedAfterLeaving(error)) return;
      throw error;
    }
    outcome.saved(alreadySaved, FREIGHT_FORM_TEXTS.done);
    if (outcome.hasLeft()) return;
    const activeCompanyId = getActiveCompanyId();
    if (activeCompanyId && activeCompanyId !== companyId) {
      router.push(leavePath);
      return;
    }
    const back = mode.kind === "create" && mode.fromTicket && valid.ticket ? ticketPath(valid.ticket) : null;
    router.push(back ?? leavePath);
  };

  const paymentBlock = companyPays ? (
    paymentLocked && current?.payment ? (
      <LabeledValueList>
        <LabeledValue
          label={FREIGHT_FORM_TEXTS.method}
          value={isFreightMethod(current.payment.method) ? FREIGHT_METHOD_TEXTS[current.payment.method].label : current.payment.method}
        />
        <LabeledValue
          label={
            isFreightMethod(current.payment.method)
              ? FREIGHT_METHOD_TEXTS[current.payment.method].rate
              : FREIGHT_METHOD_TEXTS.fixed.rate
          }
          value={<Money value={current.payment.rate} />}
        />
        {current.payment.measure ? (
          <LabeledValue
            label={
              isFreightMethod(current.payment.method)
                ? (FREIGHT_METHOD_TEXTS[current.payment.method].measure ?? "")
                : ""
            }
            value={`${measureInputText(current.payment.measure)} ${
              isFreightMethod(current.payment.method) ? (FREIGHT_METHOD_TEXTS[current.payment.method].unit ?? "") : ""
            }`}
          />
        ) : null}
        <LabeledValue label={FREIGHT_FORM_TEXTS.dueOn} value={<DateTime value={current.payment.due_on} format="date" />} />
        <LabeledValue label="Valor do frete" value={<Money value={current.payment.value} />} />
      </LabeledValueList>
    ) : (
      <div className="flex flex-col gap-4">
        <FormField
          control={form.control}
          name="method"
          label={FREIGHT_FORM_TEXTS.method}
          render={({ field, controlProps }) => (
            <Select
              value={field.value ?? ""}
              onValueChange={(next) => {
                const chosen = FREIGHT_METHODS.find((each) => each === next) ?? null;
                if (chosen !== field.value) form.setValue("measure", "");
                field.onChange(chosen);
                field.onBlur();
                prefillTons(chosen, knownTicket);
              }}
            >
              <SelectTrigger {...controlProps} ref={field.ref} className="w-full max-md:h-11 md:max-w-60">
                <SelectValue placeholder="Escolha a forma de cobrança" />
              </SelectTrigger>
              <SelectContent position="popper" align="start">
                {FREIGHT_METHODS.map((each) => (
                  <SelectItem key={each} value={each}>
                    {FREIGHT_METHOD_TEXTS[each].label}
                  </SelectItem>
                ))}
              </SelectContent>
            </Select>
          )}
        />
        {methodTexts ? (
          <div className="grid grid-cols-1 gap-4 *:min-w-0 md:grid-cols-2">
            <FormField
              control={form.control}
              name="rate"
              label={methodTexts.rate}
              render={({ field, controlProps }) => (
                <MoneyInput
                  {...controlProps}
                  aria-describedby={[controlProps["aria-describedby"], preview !== null ? valueId : null]
                    .filter(Boolean)
                    .join(" ") || undefined}
                  ref={field.ref}
                  name={field.name}
                  value={field.value}
                  onChange={field.onChange}
                  onBlur={field.onBlur}
                  suffix={methodTexts.per ?? undefined}
                />
              )}
            />
            {methodTexts.measure && methodTexts.unit ? (
              <FormField
                control={form.control}
                name="measure"
                label={methodTexts.measure}
                description={method === "per_ton" && knownTicket ? netWeightHelp(knownTicket.net_weight_kg) : undefined}
                render={({ field, controlProps }) => (
                  <MeasureInput
                    {...controlProps}
                    aria-describedby={[controlProps["aria-describedby"], preview !== null ? valueId : null]
                      .filter(Boolean)
                      .join(" ") || undefined}
                    ref={field.ref}
                    name={field.name}
                    unit={methodTexts.unit ?? ""}
                    value={field.value}
                    onChange={field.onChange}
                    onBlur={field.onBlur}
                  />
                )}
              />
            ) : null}
          </div>
        ) : null}
        <FormField
          control={form.control}
          name="dueOn"
          label={FREIGHT_FORM_TEXTS.dueOn}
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
        <ValueLine id={valueId} value={preview} />
      </div>
    )
  ) : companyPays === false ? (
    <FormField
      control={form.control}
      name="informedValue"
      label={FREIGHT_FORM_TEXTS.informed}
      optional
      render={({ field, controlProps }) => (
        <MoneyInput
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

  const withTicket = (values.ticket ?? null) !== null;
  const ticketDirection = values.ticketDirection ?? null;

  return (
    <Form form={form} onSubmit={onSubmit} apiErrors={API_ERRORS} className="gap-4">
      <p aria-live="polite" className="sr-only">
        {announcement}
      </p>
      {blocking ? (
        blocking.conflict ? (
          <RefreshAlert
            message={`${blocking.message} ${FREIGHT_FORM_TEXTS.lostOnRefresh}`}
            onRefresh={() => void refresh()}
          />
        ) : (
          <Alert variant="destructive" role="alert">
            <CircleAlert aria-hidden="true" />
            <AlertDescription className="flex flex-col items-start gap-1">
              <p>{blocking.message}</p>
              {current?.title_id ? (
                <Link href={titleHref(current.title_id, "payable")} className="font-medium">
                  {FREIGHT_FORM_TEXTS.seeTitle}
                </Link>
              ) : null}
            </AlertDescription>
          </Alert>
        )
      ) : null}
      <EarlierRecordActions
        href={canReadFreights ? OPERATION_PATHS.freights : undefined}
        label="Ver fretes"
        onRegisterAsNew={() => {
          renewKey();
          answerLost.current = false;
        }}
      />
      <InfoNotice messages={blockers} />
      {paymentLocked && current ? (
        <Alert variant="info" role="status">
          <Info aria-hidden="true" />
          <AlertDescription className="flex flex-col items-start gap-1">
            <p>{advice(FREIGHT_FORM_TEXTS.settled)}</p>
            {current.title_id ? (
              <Link href={titleHref(current.title_id, "payable")} className="font-medium">
                {FREIGHT_FORM_TEXTS.seeTitle}
              </Link>
            ) : null}
          </AlertDescription>
        </Alert>
      ) : null}
      {current ? (
        current.ticket_id ? (
          <LabeledValueList>
            <LabeledValue label={TICKET_FIELD_TEXTS.legend} value={`Ticket ${current.ticket_scale_code ?? ""}`.trim()} />
          </LabeledValueList>
        ) : null
      ) : access.merchant ? (
        access.canRead ? (
          <TicketField
            ticket={ticket}
            loading={false}
            onChoose={chooseTicket}
            inputRef={(element) => {
              codeInput.current = element;
            }}
          />
        ) : (
          <p className="text-sm text-muted-foreground">{TICKET_FIELD_TEXTS.noPermission}</p>
        )
      ) : null}
      <div className="grid grid-cols-1 gap-4 *:min-w-0 md:grid-cols-2">
        {paymentLocked && current ? (
          <LabeledValueList>
            <LabeledValue
              label={FREIGHT_FORM_TEXTS.carrier}
              value={current.carrier_name ?? REMOVED_CARRIER_LABEL}
              className="sm:grid-cols-1 sm:gap-1"
            />
          </LabeledValueList>
        ) : (
          <FormField
            control={form.control}
            name="carrier"
            label={FREIGHT_FORM_TEXTS.carrier}
            description={suggested && carrier === suggested ? FREIGHT_FORM_TEXTS.suggested : undefined}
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
        )}
        {termsLocked && current && isFreightTerms(current.terms) ? (
          <LabeledValueList>
            <LabeledValue
              label={FREIGHT_FORM_TEXTS.terms}
              value={`${FREIGHT_TERMS_TEXTS[current.terms].label}: ${FREIGHT_TERMS_TEXTS[current.terms].meaning}`}
              className="sm:grid-cols-1 sm:gap-1"
            />
          </LabeledValueList>
        ) : (
          <RadioField
            control={form.control}
            name="terms"
            legend={FREIGHT_FORM_TEXTS.terms}
            options={FREIGHT_TERMS.map((each) => ({
              value: each,
              label: FREIGHT_TERMS_TEXTS[each].label,
              description: FREIGHT_TERMS_TEXTS[each].meaning,
            }))}
            onValueChange={(next) => {
              if (!isFreightTerms(next) || !ticketDirection) return;
              announcePayment(payerOf({ ticketDirection, terms: next, payer: null }));
            }}
            className="sm:grid-cols-2"
          />
        )}
      </div>
      {current ? (
        <div className="flex flex-col gap-1">
          <LabeledValueList>
            <LabeledValue
              label={FREIGHT_FORM_TEXTS.payer}
              value={current.company_pays ? FREIGHT_FORM_TEXTS.companyPays : FREIGHT_FORM_TEXTS.otherPays}
            />
          </LabeledValueList>
          <p className="text-sm text-muted-foreground">
            {canRedo ? FREIGHT_FORM_TEXTS.payerLocked : FREIGHT_FORM_TEXTS.payerLockedAsk}
          </p>
        </div>
      ) : withTicket && ticketDirection ? (
        <div role="status">
          {terms ? (
            <p className="flex items-start gap-2 text-sm">
              <Info aria-hidden="true" className="mt-0.5 size-4 shrink-0 text-info" />
              <span>{payerSentence(ticketDirection, terms, companyPays === true)}</span>
            </p>
          ) : null}
        </div>
      ) : (
        <RadioField
          control={form.control}
          name="payer"
          legend={FREIGHT_FORM_TEXTS.payer}
          options={[
            { value: "company", label: FREIGHT_FORM_TEXTS.companyPays },
            { value: "other", label: FREIGHT_FORM_TEXTS.otherPays },
          ]}
          onValueChange={(next) => announcePayment(next === "company")}
          description={companyPays === false ? FREIGHT_FORM_TEXTS.otherPaysSentence : undefined}
          className="sm:grid-cols-2"
        />
      )}
      {paymentBlock}
      <div className="flex flex-col gap-2">
        <FormActions
          submitLabel={editing ? "Salvar" : FREIGHT_FORM_TEXTS.submit}
          pendingLabel={editing ? "Salvando…" : "Registrando…"}
          onCancel={() => router.push(leavePath)}
          submitDisabled={blockers.length > 0}
        />
        {editing && current?.company_pays && !paymentLocked ? (
          <p className="text-sm text-muted-foreground md:text-right">{FREIGHT_FORM_TEXTS.updatesTitle}</p>
        ) : null}
      </div>
    </Form>
  );
}

function FreightReadOnly({ freight }: { freight: Freight }) {
  const router = useRouter();
  const method = freight.payment && isFreightMethod(freight.payment.method) ? freight.payment.method : null;
  return (
    <div className="flex flex-col gap-4">
      <Alert variant="info" role="status">
        <Info aria-hidden="true" />
        <AlertDescription>{READ_ONLY_TEXT}</AlertDescription>
      </Alert>
      <LabeledValueList>
        {freight.ticket_id ? (
          <LabeledValue label={TICKET_FIELD_TEXTS.legend} value={`Ticket ${freight.ticket_scale_code ?? ""}`.trim()} />
        ) : null}
        <LabeledValue label={FREIGHT_FORM_TEXTS.carrier} value={freight.carrier_name ?? REMOVED_CARRIER_LABEL} />
        <LabeledValue
          label={FREIGHT_FORM_TEXTS.terms}
          value={isFreightTerms(freight.terms) ? FREIGHT_TERMS_TEXTS[freight.terms].label : freight.terms}
        />
        <LabeledValue
          label={FREIGHT_FORM_TEXTS.payer}
          value={freight.company_pays ? FREIGHT_FORM_TEXTS.companyPays : FREIGHT_FORM_TEXTS.otherPays}
        />
        {freight.payment ? (
          <>
            <LabeledValue label={FREIGHT_FORM_TEXTS.method} value={method ? FREIGHT_METHOD_TEXTS[method].label : null} />
            <LabeledValue label="Valor do frete" value={<Money value={freight.payment.value} />} />
            <LabeledValue label={FREIGHT_FORM_TEXTS.dueOn} value={<DateTime value={freight.payment.due_on} format="date" />} />
          </>
        ) : (
          <LabeledValue
            label={FREIGHT_FORM_TEXTS.informed}
            value={freight.informed_value === null ? null : <Money value={freight.informed_value} />}
          />
        )}
      </LabeledValueList>
      <div className="flex md:justify-end">
        <Button
          type="button"
          variant="outline"
          className="max-md:w-full"
          onClick={() => router.push(OPERATION_PATHS.freights)}
        >
          Voltar
        </Button>
      </div>
    </div>
  );
}

const TRAIL = [{ label: FREIGHT_FORM_TEXTS.list, href: OPERATION_PATHS.freights }] as const;

function FreightEdit({ id }: { id: string }) {
  const router = useRouter();
  const freight = useFreight(id);
  const canUpdate = useCan("freight:update");
  const canDelete = useCan("freight:delete");
  const [confirming, setConfirming] = useState(false);

  if (freight.isPending) {
    return (
      <div className="mx-auto w-full max-w-2xl">
        <div className="pb-3">
          <PageBreadcrumb trail={TRAIL} current="Frete" />
        </div>
        <TitleSkeleton />
        <BlocksSkeleton blocks={5} />
      </div>
    );
  }
  if (freight.isLoadingError && isForbidden(freight.error)) return <ForbiddenState />;
  if (freight.isLoadingError && isNotFound(freight.error)) {
    return <NotFoundState listName={FREIGHT_FORM_TEXTS.listLower} listHref={OPERATION_PATHS.freights} />;
  }
  if (!freight.data) {
    return (
      <div className="mx-auto w-full max-w-2xl">
        <PageHeader title="Frete" breadcrumb={<PageBreadcrumb trail={TRAIL} current="Frete" />} />
        <ErrorAlert message={errorMessage(freight.error)} onRetry={() => void freight.refetch()} />
      </div>
    );
  }
  const data = freight.data;
  const title = freightTitle(data);
  const leave = () => router.push(OPERATION_PATHS.freights);
  return (
    <div className="mx-auto flex w-full max-w-2xl flex-col gap-8">
      <div>
        <DocumentTitle title={title} />
        <PageHeader
          title={title}
          breadcrumb={<PageBreadcrumb trail={TRAIL} current={title} />}
          actions={
            canDelete ? (
              <Button
                type="button"
                variant="outline"
                className="border-destructive text-destructive hover:text-destructive max-sm:w-full"
                onClick={() => setConfirming(true)}
              >
                {FREIGHT_FORM_TEXTS.remove}
              </Button>
            ) : null
          }
        />
        {canUpdate ? <FreightFormBody key={data.id} mode={{ kind: "edit", freight: data }} /> : <FreightReadOnly freight={data} />}
      </div>
      <OperationInvoices operation="freight" operationId={data.id} />
      <RemoveFreightDialog
        target={data}
        open={confirming}
        onOpenChange={setConfirming}
        onRemoved={leave}
        onGone={leave}
      />
    </div>
  );
}

function FreightCreate() {
  const canReadFreights = useCan("freight:read");
  const [url] = useQueryStates({ ticket: parseAsString });
  const access = useTicketAccess();
  const prefill = useQuery({
    ...ticketQueryOptions(url.ticket ?? ""),
    enabled: url.ticket !== null && access.canRead && access.merchant,
    retry: false,
  });
  const loading = url.ticket !== null && access.canRead && access.merchant && prefill.isPending;
  return (
    <div className="mx-auto w-full max-w-2xl">
      <PageHeader
        title={FREIGHT_FORM_TEXTS.newTitle}
        breadcrumb={
          <PageBreadcrumb
            trail={canReadFreights ? TRAIL : [{ label: FREIGHT_FORM_TEXTS.list }]}
            current={FREIGHT_FORM_TEXTS.newTitle}
          />
        }
      />
      {loading ? (
        <div className="flex flex-col gap-4">
          <Skeleton className="h-5 w-72 max-w-full" />
          <BlocksSkeleton blocks={4} />
        </div>
      ) : (
        <FreightFormBody
          mode={{ kind: "create", ticket: prefill.data ?? null, fromTicket: url.ticket !== null }}
        />
      )}
    </div>
  );
}

export function FreightCreatePage() {
  const canCreate = useCan("freight:create");
  const companyId = useActiveCompany()?.company.id;
  return canCreate ? <FreightCreate key={companyId} /> : <ForbiddenState />;
}

export function FreightEditPage({ id }: { id: string }) {
  const canRead = useCan("freight:read");
  return canRead ? <FreightEdit id={id} /> : <ForbiddenState />;
}
