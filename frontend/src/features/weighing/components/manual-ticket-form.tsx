"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { ChevronRight, CircleAlert, Info, TriangleAlert } from "lucide-react";
import Link from "next/link";
import { useRouter } from "next/navigation";
import { parseAsInteger, useQueryState } from "nuqs";
import { useEffect, useRef, useState, type ReactNode } from "react";
import { useFieldArray, useForm, useFormState, useWatch, type UseFormReturn } from "react-hook-form";

import { DateInput } from "@/components/shared/date-input";
import { EarlierRecordActions } from "@/components/shared/earlier-record-actions";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { FieldLabelText, FormField, OPTIONAL_MARK } from "@/components/shared/form-field";
import { HarvestSelect, LET_STOCK_CHOOSE_LABEL, HARVEST_PAGE_SIZE } from "@/components/shared/harvest-select";
import { LabeledValue } from "@/components/shared/labeled-value";
import { PageBreadcrumb } from "@/components/shared/page-breadcrumb";
import { PageHeader } from "@/components/shared/page-header";
import { COMPANY_STOCK_LABEL, PARTNERS_NO_PERMISSION, PartnerCombobox } from "@/components/shared/partner-combobox";
import { PRODUCTS_NO_PERMISSION, ProductCombobox } from "@/components/shared/product-combobox";
import { QuantityInput } from "@/components/shared/quantity-input";
import { RadioField } from "@/components/shared/radio-field";
import { StepForm, type StepDefinition, type StepSubmitContext } from "@/components/shared/step-form";
import { TimeInput } from "@/components/shared/time-input";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Collapsible, CollapsibleContent, CollapsibleTrigger } from "@/components/ui/collapsible";
import { Input } from "@/components/ui/input";
import { useActiveCompany, useCan } from "@/lib/account/active-company-context";
import { accountKeys } from "@/lib/account/keys";
import { getActiveCompanyId } from "@/lib/active-company";
import { ApiError, isApiError } from "@/lib/api/api-error";
import {
  ALREADY_SAVED_MESSAGE,
  REGISTER_KEY_ERRORS,
  RENEWED_CODE,
  isFirstAnswerLost,
  isLostAnswer,
  useRegisterKey,
} from "@/lib/api/register-key";
import type { ApiErrorOptions } from "@/lib/form-errors";
import { formatCalendarDate } from "@/lib/formatters";
import { notify } from "@/lib/notify";
import { todayInBrasilia } from "@/lib/period";
import { GRAIN_CATEGORY, cropLabel } from "@/lib/product-categories";
import { harvestKeys, harvestListQueryOptions, harvestQueryOptions } from "@/lib/records/harvests";
import { partnerKeys, partnerQueryOptions } from "@/lib/records/partners";
import { productKeys, productQueryOptions } from "@/lib/records/products";
import { formatQuantity } from "@/lib/units";
import { useFormRouter } from "@/lib/use-form-router";
import { useRegisterOutcome } from "@/lib/use-register-outcome";
import { cn } from "@/lib/utils";

import { MANUAL_REASONS } from "../lib/manual-ticket";
import {
  REGISTER_MANUAL_TICKET_PATH,
  useDuplicateCheck,
  useRegisterManualTicket,
  type SavedManualTicket,
} from "../api/manual-tickets";
import {
  DIRECTIONS,
  DIRECTION_LABELS,
  MANUAL_PERMISSION,
  MANUAL_REASON_LABELS,
  NEW_MANUAL_TICKET_LABEL,
  REASON_NOT_GIVEN,
  TICKETS_PATH,
  manualReasonText,
  situationOf,
  ticketHref,
} from "../lib/labels";
import { manualDiscountsText } from "../lib/manual-discounts";
import { MANUAL_EXCLUDED_PARTNER_TYPES } from "../lib/manual-limits";
import {
  LET_STOCK_CHOOSE,
  MANUAL_MESSAGES,
  MANUAL_SOURCE_DOCUMENT_COUNTER_FROM,
  MANUAL_SOURCE_DOCUMENT_MAX,
  MAX_TRAILER_PLATES,
  OWN_STOCK,
  duplicateCheckBody,
  finalGrams,
  hasTypedAny,
  isDirection,
  isManualReason,
  keptForAnother,
  manualTicketBody,
  manualTicketDefaults,
  manualTicketSchema,
  needsWeightConfirmation,
  netKilos,
  singleLine,
  textLength,
  trailerPlates,
  weighingInstant,
  wholeKilos,
  type ManualTicketInput,
  type ManualTicketValues,
} from "../schemas/manual-ticket-schema";
import { manualDiscountPercentages, normalizePlate } from "../schemas/correction-schema";
import { PLATE_HELP, TrailerPlates } from "./correction-parts";
import { ManualDiscountFields } from "./manual-discount-fields";
import { DUPLICATE_STATUS, DuplicateWarning } from "./manual-ticket-duplicates";
import {
  WEIGHT_NOT_CONFIRMED,
  isWeightConfirmationRequired,
  notConfirmedError,
  useWeightConfirm,
} from "./weight-confirm";

export const MANUAL_FORM_DESCRIPTION =
  "Para a carga que a balança não registrou. O ticket só entra no estoque depois que um responsável aprovar.";
export const MANUAL_FORBIDDEN_TEXT = "Você não tem permissão para criar ticket manual.";
export const OUTBOUND_HARVEST_LINE = "Na saída, o estoque escolhe a safra.";
export const HEAVY_WEIGHT_NOTE = "Peso alto: você vai confirmar de novo ao registrar.";
export const NET_ZERO_LINE = "O peso líquido fica em 0 kg: o ticket não vai para o estoque.";
export const STOCK_CHOOSES = "O estoque escolhe";
export const CHANGE_DATE_LABEL = "Mudar a data";
const HARVEST_CLOSED_CODE = "manual_ticket_harvest_closed";

const FORM_ID = "ticket-manual";
const DRAFT_VERSION = 1;
const PENDING_LABEL = "Registrando…";
const SUBMIT_LABEL = "Registrar ticket";
const ANOTHER_LABEL = "Registrar e adicionar outro";
const TRAIL = [{ label: "Tickets", href: TICKETS_PATH }] as const;

const STEP_TITLES = {
  ticket: "O ticket",
  weighings: "As pesagens",
};

const OWNER_HELP = {
  inbound: "O dono do grão que entra.",
  outbound: "O dono do grão que sai.",
} as const;

const MORE_SUMMARY = "1ª pesagem, motivo, documento e transporte.";
const MORE_INBOUND_SUMMARY = "1ª pesagem, motivo, documento, cliente e transporte.";
const MORE_FIELDS = [
  "first_date",
  "first_time",
  "reason",
  "reason_text",
  "source_document",
  "trailer_plates",
  "carrier",
  "driver",
  "grain_merchant",
] as const;
const MORE_INBOUND_FIELDS = ["manual_discounts", "harvest_id", "customer", ...MORE_FIELDS] as const;

const ROLE_PLACEHOLDERS = {
  producer: "Escolha o produtor",
  customer: "Escolha o cliente",
  carrier: "Escolha a transportadora",
  driver: "Escolha o motorista",
  grain_merchant: "Escolha a cerealista",
} as const;

const MISSING_RECORD_CODE = "manual_missing_record";

const API_ERRORS: ApiErrorOptions<ManualTicketInput> = {
  fields: {
    own_stock: "producer",
    "partners.producer": "producer",
    "partners.customer": "customer",
    "partners.carrier": "carrier",
    "partners.driver": "driver",
    "partners.grain_merchant": "grain_merchant",
    first_weighing_at: "first_date",
    second_weighing_at: "second_date",
  },
  codes: {
    product_not_in_kilograms: "product_id",
    [HARVEST_CLOSED_CODE]: "none",
    [MISSING_RECORD_CODE]: "records",
    [WEIGHT_NOT_CONFIRMED]: "none",
    ...REGISTER_KEY_ERRORS,
  },
};

type FormApi = UseFormReturn<ManualTicketInput, unknown, ManualTicketValues>;

function kilos(value: number): string {
  return formatQuantity(value, "kg", { base: "kg" });
}

function netText(net: number, grain: boolean): string {
  return grain ? `${kilos(net)} (${formatQuantity(net * 1000, "sc")})` : kilos(net);
}

function whenText(date: string, time: string): string | null {
  return weighingInstant(date, time) ? `${formatCalendarDate(date)} ${time}` : null;
}

function ProductName({ id }: { id: string | null }) {
  const canRead = useCan("product:read");
  const product = useQuery({ ...productQueryOptions(id ?? ""), enabled: id !== null && canRead });
  return <>{product.data?.name ?? ""}</>;
}

function PartnerName({ id }: { id: string | null }) {
  const canRead = useCan("partner:read");
  const partner = useQuery({
    ...partnerQueryOptions(id ?? ""),
    enabled: id !== null && id !== OWN_STOCK && canRead,
  });
  if (id === OWN_STOCK) return <>{COMPANY_STOCK_LABEL}</>;
  return <>{partner.data?.name ?? ""}</>;
}

function HarvestName({ id }: { id: string }) {
  const canRead = useCan("harvest:read");
  const harvest = useQuery({ ...harvestQueryOptions(id), enabled: id !== LET_STOCK_CHOOSE && canRead });
  if (id === LET_STOCK_CHOOSE) return <>{STOCK_CHOOSES}</>;
  return <>{harvest.data?.name ?? ""}</>;
}

function PartnerField({
  form,
  name,
  label,
  description,
  optional = false,
  leading = false,
}: {
  form: FormApi;
  name: "producer" | "customer" | "carrier" | "driver" | "grain_merchant";
  label: string;
  description?: string;
  optional?: boolean;
  leading?: boolean;
}) {
  const queryClient = useQueryClient();
  return (
    <FormField
      control={form.control}
      name={name}
      label={label}
      optional={optional}
      description={description}
      render={({ field, controlProps }) => (
        <PartnerCombobox
          {...controlProps}
          aria-required={optional ? undefined : controlProps["aria-required"]}
          ref={field.ref}
          typeFirst={name}
          excludeTypes={MANUAL_EXCLUDED_PARTNER_TYPES}
          value={field.value}
          onChange={(next, record) => {
            if (next && record) queryClient.setQueryData(partnerKeys.detail(next), record);
            field.onChange(next);
          }}
          onBlur={field.onBlur}
          placeholder={ROLE_PLACEHOLDERS[name]}
          leadingOptions={leading ? [{ value: OWN_STOCK, label: COMPANY_STOCK_LABEL }] : undefined}
          clearLabel={optional ? `Limpar ${label.toLocaleLowerCase("pt-BR")}` : undefined}
        />
      )}
    />
  );
}

function WeighingPair({
  form,
  which,
}: {
  form: FormApi;
  which: "first" | "second";
}) {
  const first = which === "first";
  const label = first ? "1ª pesagem" : "2ª pesagem";
  return (
    <div className="grid grid-cols-[minmax(0,3fr)_minmax(0,2fr)] items-start gap-2">
      <FormField
        control={form.control}
        name={first ? "first_date" : "second_date"}
        label={label}
        optional={first}
        description={first ? "Se ficar vazia, vale a hora da 2ª pesagem." : "A data e a hora em que a balança fechou o ticket."}
        render={({ field, controlProps }) => (
          <DateInput
            {...controlProps}
            aria-required={first ? undefined : controlProps["aria-required"]}
            ref={field.ref}
            name={field.name}
            value={field.value}
            onChange={field.onChange}
            onBlur={field.onBlur}
            className="max-md:h-11 max-md:text-base"
          />
        )}
      />
      <FormField
        control={form.control}
        name={first ? "first_time" : "second_time"}
        label="Hora"
        render={({ field, controlProps }) => (
          <TimeInput
            {...controlProps}
            aria-required={first ? undefined : controlProps["aria-required"]}
            ref={field.ref}
            name={field.name}
            value={field.value}
            onChange={field.onChange}
            onBlur={field.onBlur}
            aria-label={`Hora da ${label}`}
            className="max-md:h-11 max-md:text-base"
          />
        )}
      />
    </div>
  );
}

function WeightFields({ form, grain }: { form: FormApi; grain: boolean }) {
  const [gross, tare] = useWatch({ control: form.control, name: ["gross_weight_kg", "tare_weight_kg"] });
  const grossKg = wholeKilos(gross);
  const net = netKilos({ gross_weight_kg: gross, tare_weight_kg: tare });
  const heavy = needsWeightConfirmation(grossKg);
  return (
    <div className="flex flex-col gap-4">
      <div className="grid gap-4 md:grid-cols-2">
        {(["gross_weight_kg", "tare_weight_kg"] as const).map((name) => (
          <FormField
            key={name}
            control={form.control}
            name={name}
            label={name === "gross_weight_kg" ? "Peso bruto" : "Tara"}
            note={
              name === "gross_weight_kg" && heavy ? (
                <span className="flex items-center gap-1.5">
                  <TriangleAlert aria-hidden="true" className="size-4 shrink-0" />
                  {HEAVY_WEIGHT_NOTE}
                </span>
              ) : undefined
            }
            render={({ field, controlProps }) => (
              <QuantityInput
                {...controlProps}
                ref={field.ref}
                name={field.name}
                value={field.value}
                onChange={field.onChange}
                onBlur={field.onBlur}
                unit="kg"
                base="kg"
                inputMode="numeric"
                className="max-md:h-11 max-md:text-base"
              />
            )}
          />
        ))}
      </div>
      {net !== null ? (
        <p className="text-sm tabular-nums text-muted-foreground">{`Peso líquido ${netText(net, grain)}`}</p>
      ) : null}
      {net === 0 ? (
        <Alert variant="info" role="status">
          <Info aria-hidden="true" />
          <AlertDescription>{NET_ZERO_LINE}</AlertDescription>
        </Alert>
      ) : null}
    </div>
  );
}

function TractorPlateField({ form }: { form: FormApi }) {
  return (
    <FormField
      control={form.control}
      name="tractor_plate"
      label="Placa do cavalo"
      description={PLATE_HELP}
      render={({ field, controlProps }) => (
        <Input
          {...controlProps}
          {...field}
          autoComplete="off"
          autoCapitalize="characters"
          spellCheck={false}
          className="tabular-nums uppercase max-md:h-11 max-md:text-base md:max-w-48"
          onChange={(event) => field.onChange(normalizePlate(event.target.value))}
        />
      )}
    />
  );
}

function TrailerPlatesField({ form }: { form: FormApi }) {
  const plates = useFieldArray({ control: form.control, name: "trailer_plates" });
  const focusPlate = useRef<number | null>(null);
  const focusLater = (index: number) => {
    focusPlate.current = index;
    window.setTimeout(() => {
      const target = focusPlate.current;
      focusPlate.current = null;
      if (target !== null && target >= 0) form.setFocus(`trailer_plates.${target}.value`);
    }, 0);
  };
  return (
    <TrailerPlates
      fields={plates.fields}
      max={MAX_TRAILER_PLATES}
      optional
      onAdd={() => {
        if (plates.fields.length >= MAX_TRAILER_PLATES) return;
        plates.append({ value: "" }, { shouldFocus: false });
        focusLater(plates.fields.length);
      }}
      onRemove={(index) => {
        plates.remove(index);
        focusLater(index - 1);
      }}
    />
  );
}

function MoreData({
  form,
  fields,
  summary,
  startsOpen,
  hasWarning,
  children,
}: {
  form: FormApi;
  fields: readonly (keyof ManualTicketInput)[];
  summary: string;
  startsOpen: boolean;
  hasWarning: boolean;
  children: ReactNode;
}) {
  const { errors } = useFormState({ control: form.control });
  const [open, setOpen] = useState(() => startsOpen || hasWarning || hasTypedAny(form.getValues(), fields));
  const [seenWarning, setSeenWarning] = useState(hasWarning);
  if (hasWarning !== seenWarning) {
    setSeenWarning(hasWarning);
    if (hasWarning) setOpen(true);
  }
  if (!open && fields.some((name) => errors[name])) setOpen(true);
  return (
    <Collapsible open={open} onOpenChange={setOpen}>
      <CollapsibleTrigger asChild>
        <Button
          type="button"
          variant="ghost"
          className="h-auto w-full justify-start px-0 py-2 text-left whitespace-normal max-md:min-h-11"
        >
          <ChevronRight
            aria-hidden="true"
            className={cn("transition-transform motion-reduce:transition-none", open && "rotate-90")}
          />
          <span className="flex min-w-0 flex-col items-start">
            <span>
              <FieldLabelText label="Mais dados" optional />
            </span>
            {open ? null : <span className="text-sm font-normal text-muted-foreground">{summary}</span>}
          </span>
        </Button>
      </CollapsibleTrigger>
      <CollapsibleContent className="flex flex-col gap-4 pt-2">{children}</CollapsibleContent>
    </Collapsible>
  );
}

function ReasonFields({ form }: { form: FormApi }) {
  const [reason, document] = useWatch({
    control: form.control,
    name: ["reason", "source_document"],
  });
  const documentLength = textLength(document);
  return (
    <>
      <RadioField
        control={form.control}
        name="reason"
        legend={`Motivo do ticket manual ${OPTIONAL_MARK}`}
        options={[
          { value: "", label: REASON_NOT_GIVEN },
          ...MANUAL_REASONS.map((value) => ({ value, label: MANUAL_REASON_LABELS[value] })),
        ]}
      />
      {reason === "other" ? (
        <FormField
          control={form.control}
          name="reason_text"
          label="Explique o motivo"
          description="Escreva pelo menos 10 caracteres."
          render={({ field, controlProps }) => (
            <Input
              {...controlProps}
              {...field}
              autoComplete="off"
              className="max-md:h-11 max-md:text-base"
              onChange={(event) => field.onChange(singleLine(event.target.value))}
            />
          )}
        />
      ) : null}
      <FormField
        control={form.control}
        name="source_document"
        label="Nº do documento de origem"
        optional
        description="O número do ticket de papel ou da outra balança."
        note={
          documentLength >= MANUAL_SOURCE_DOCUMENT_COUNTER_FROM ? (
            <span aria-hidden="true">{`${documentLength}/${MANUAL_SOURCE_DOCUMENT_MAX}`}</span>
          ) : undefined
        }
        render={({ field, controlProps }) => (
          <Input
            {...controlProps}
            {...field}
            aria-required={undefined}
            autoComplete="off"
            className="max-md:h-11 max-md:text-base md:max-w-80"
            onChange={(event) => field.onChange(singleLine(event.target.value))}
          />
        )}
      />
    </>
  );
}

function MissingRecordAlert({ form }: { form: FormApi }) {
  const { errors } = useFormState({ control: form.control, name: "records" });
  const message = errors.records?.message;
  if (!message) return null;
  return (
    <Alert variant="destructive" role="alert" tabIndex={-1} data-invalid="true">
      <CircleAlert aria-hidden="true" />
      <AlertDescription>{message}</AlertDescription>
    </Alert>
  );
}

function FocusSecondDate({ form, onDone }: { form: FormApi; onDone: () => void }) {
  useEffect(() => {
    const timer = window.setTimeout(() => {
      form.setFocus("second_date");
      onDone();
    }, 0);
    return () => window.clearTimeout(timer);
  }, [form, onDone]);
  return null;
}

function ClosedHarvestAlert({ message, onChangeDate }: { message: string; onChangeDate: () => void }) {
  const alert = useRef<HTMLDivElement>(null);
  useEffect(() => {
    alert.current?.focus();
  }, []);
  return (
    <Alert
      ref={alert}
      variant="destructive"
      role="alert"
      tabIndex={-1}
    >
      <CircleAlert aria-hidden="true" />
      <AlertDescription className="flex flex-col items-start gap-3">
        <p>{message}</p>
        <Button type="button" variant="outline" className="text-foreground" onClick={onChangeDate}>
          {CHANGE_DATE_LABEL}
        </Button>
      </AlertDescription>
    </Alert>
  );
}

function consequenceText(values: ManualTicketInput, productName: string | null): string | null {
  const net = netKilos(values);
  const final = finalGrams(values);
  if (net === null || final === null || !isDirection(values.direction)) return null;
  if (net === 0) return "O peso líquido é 0 kg: o ticket é registrado, mas não vai para o estoque.";
  if (final === 0) return "O peso final é 0 kg: o ticket é registrado, mas não vai para o estoque.";
  const movement = values.direction === "inbound" ? "a entrada" : "a saída";
  return `Ao registrar, o ticket espera a aprovação de um responsável. Depois dela, o estoque lança ${movement} de ${formatQuantity(final, "kg")} de ${productName ?? "produto"}. O ticket recebe o número na hora.`;
}

function ManualTicketForm() {
  const router = useFormRouter();
  const { push } = useRouter();
  const queryClient = useQueryClient();
  const [today] = useState(() => todayInBrasilia());
  const canReadProducts = useCan("product:read");
  const canReadPartners = useCan("partner:read");
  const canReadHarvests = useCan("harvest:read");
  const canReadTickets = useCan("ticket:read");
  const leavePath = canReadTickets ? TICKETS_PATH : "/";
  const register = useRegisterManualTicket({ cacheDetail: canReadTickets });
  const { companyId, renew: renewKey } = useRegisterKey(REGISTER_MANUAL_TICKET_PATH);
  const outcome = useRegisterOutcome();
  const answerLost = useRef(false);
  const confirmed = useRef<string | null>(null);
  const cleared = useRef("");
  const [closedHarvest, setClosedHarvest] = useState<string | null>(null);
  const [focusSecond, setFocusSecond] = useState(false);
  const [announcement, setAnnouncement] = useState("");
  const form = useForm<ManualTicketInput, unknown, ManualTicketValues>({
    resolver: zodResolver(manualTicketSchema),
    mode: "onTouched",
    defaultValues: manualTicketDefaults(today),
  });
  const weight = useWeightConfirm<SavedManualTicket>({
    confirmLabel: "Confirmar e registrar",
    pendingLabel: PENDING_LABEL,
  });
  const [etapa, setEtapa] = useQueryState("etapa", parseAsInteger);
  useWatch({ control: form.control });
  const values = form.getValues();
  const product = useQuery({
    ...productQueryOptions(values.product_id ?? ""),
    enabled: values.product_id !== null && canReadProducts,
  });
  const grain = product.data?.category === GRAIN_CATEGORY;
  const crop = grain ? (product.data?.subcategory ?? null) : null;
  const outbound = values.direction === "outbound";
  const showsHarvest = values.direction === "inbound" && grain && canReadHarvests;
  const moreFields = outbound ? MORE_FIELDS : MORE_INBOUND_FIELDS;
  const harvests = useQuery({
    ...harvestListQueryOptions({ per_page: HARVEST_PAGE_SIZE, ...(crop ? { crop } : {}) }),
    enabled: showsHarvest,
  });
  const [seenOutbound, setSeenOutbound] = useState(outbound);
  const [seenOther, setSeenOther] = useState(values.reason === "other");

  if (outbound !== seenOutbound) {
    setSeenOutbound(outbound);
    setAnnouncement(outbound ? "Campo do cliente mostrado" : "Campo do cliente oculto");
  }
  if ((values.reason === "other") !== seenOther) {
    setSeenOther(values.reason === "other");
    if (values.reason === "other") setAnnouncement("Campo do motivo mostrado");
  }

  const blockers = [
    canReadProducts ? null : PRODUCTS_NO_PERMISSION,
    canReadPartners ? null : PARTNERS_NO_PERMISSION,
  ].filter((text): text is string => text !== null);

  const newestId = harvests.data?.data[0]?.id ?? null;
  const day = values.second_date;
  const overlapping = (harvests.data?.data ?? []).filter(
    (harvest) => harvest.starts_on <= day && day <= harvest.ends_on,
  ).length;
  const overlapWarning =
    showsHarvest && crop && overlapping > 1
      ? `Esta data cai em mais de uma safra de ${cropLabel(crop).toLocaleLowerCase("pt-BR")}. O sistema escolheu a que começou por último; troque se for outra.`
      : null;
  const harvestHelp = ["Sem escolher, o estoque usa a safra do período do ticket.", overlapWarning]
    .filter(Boolean)
    .join(" ");

  const translate = (error: unknown): unknown => {
    if (!isApiError(error)) return error;
    if (error.code === HARVEST_CLOSED_CODE) {
      setClosedHarvest(error.message);
      return error;
    }
    if (error.status === 403) {
      void queryClient.invalidateQueries({ queryKey: accountKeys.companies() });
      return error;
    }
    if (error.status !== 404) return error;
    if (error.field === "harvest_id") {
      void queryClient.invalidateQueries({ queryKey: harvestKeys.all });
      return new ApiError({ status: 422, code: "invalid", field: "harvest_id", message: error.message });
    }
    void Promise.all([
      queryClient.invalidateQueries({ queryKey: productKeys.all }),
      queryClient.invalidateQueries({ queryKey: partnerKeys.all }),
      queryClient.invalidateQueries({ queryKey: harvestKeys.all }),
    ]);
    return new ApiError({ status: 404, code: MISSING_RECORD_CODE, message: MANUAL_MESSAGES.missingRecord });
  };

  const onSubmit = async (_valid: ManualTicketValues, context: StepSubmitContext) => {
    const current = form.getValues();
    setClosedHarvest(null);
    const gross = wholeKilos(current.gross_weight_kg);
    const typed = JSON.stringify(current);
    const send = (weightConfirmed: boolean) => {
      const body = manualTicketBody(current, { weightConfirmed, withHarvest: showsHarvest });
      if (!body) return Promise.reject(notConfirmedError());
      if (weightConfirmed) confirmed.current = typed;
      return register.mutateAsync({ ...body, answerLost: answerLost.current });
    };
    const net = netKilos(current);
    const details =
      gross !== null && net !== null
        ? `Peso bruto ${kilos(gross)} · Tara ${kilos(gross - net)} · Líquido ${kilos(net)}`
        : null;
    let ask = needsWeightConfirmation(gross);
    let saved: SavedManualTicket | null = null;
    while (saved === null) {
      try {
        if (confirmed.current === typed) saved = await send(true);
        else if (ask && gross !== null && !outcome.hasLeft()) saved = await weight.ask(gross, () => send(true), details);
        else saved = await send(false);
      } catch (error) {
        if (!isLostAnswer(error)) confirmed.current = null;
        if (isWeightConfirmationRequired(error) && gross !== null && !outcome.hasLeft()) {
          ask = true;
          continue;
        }
        if (isFirstAnswerLost(error)) answerLost.current = true;
        if (outcome.refusedAfterLeaving(error)) throw new ApiError({ status: 422, code: RENEWED_CODE, message: "" });
        throw translate(error);
      }
    }
    answerLost.current = false;
    confirmed.current = null;
    const { ticket, alreadySaved } = saved;
    const waits = situationOf(ticket) === "esperando_aprovacao" ? " Ele espera a aprovação de um responsável." : "";
    const done = alreadySaved ? ALREADY_SAVED_MESSAGE : `Ticket manual ${ticket.scale_code} registrado.${waits}`;
    const say = alreadySaved ? notify.info : notify.success;
    const activeCompanyId = getActiveCompanyId();
    const companyChanged = Boolean(activeCompanyId) && activeCompanyId !== companyId;
    if (outcome.hasLeft() || companyChanged) {
      say(done);
      if (!outcome.hasLeft()) router.push(leavePath);
      return;
    }
    if (!context.another && canReadTickets) {
      say(done);
      router.push(ticketHref(ticket.id));
      return;
    }
    cleared.current = `${done} Formulário limpo.`;
    if (canReadTickets) {
      const href = ticketHref(ticket.id);
      say(cleared.current, { action: { label: "Ver ticket", onClick: () => push(href) } });
    } else {
      say(cleared.current);
    }
    form.reset(keptForAnother(current, today));
  };

  const reviewValue = (label: string, value: string | null) => <LabeledValue label={label} value={value} />;
  const customerValue = ({ customer }: ManualTicketInput) => (
    <LabeledValue label="Cliente" value={customer ? <PartnerName id={customer} /> : null} />
  );

  const net = netKilos(values);

  const steps: StepDefinition<ManualTicketInput>[] = [
    {
      id: "ticket",
      title: STEP_TITLES.ticket,
      fields: [
        "direction",
        "product_id",
        "producer",
        ...(outbound ? (["customer"] as const) : []),
        "tractor_plate",
        "records",
      ],
      sensitive: [{ name: "tractor_plate", label: "placa do cavalo" }],
      render: () => (
        <>
          <MissingRecordAlert form={form} />
          {blockers.length > 0 ? (
            <Alert variant="info" role="status">
              <Info aria-hidden="true" />
              <AlertDescription>
                {blockers.map((text) => (
                  <p key={text}>{text}</p>
                ))}
              </AlertDescription>
            </Alert>
          ) : null}
          <RadioField
            control={form.control}
            name="direction"
            legend="Sentido"
            inline
            options={DIRECTIONS.map((value) => ({ value, label: DIRECTION_LABELS[value] }))}
          />
          <div className="grid gap-4 md:grid-cols-2 md:items-start">
            <FormField
              control={form.control}
              name="product_id"
              label="Produto"
              description="Só aparecem produtos medidos em quilos."
              render={({ field, controlProps }) => (
                <ProductCombobox
                  {...controlProps}
                  ref={field.ref}
                  unit="kilogram"
                  value={field.value}
                  placeholder="Escolha o produto"
                  onChange={(next, record) => {
                    if (next && record) queryClient.setQueryData(productKeys.detail(next), record);
                    if ((record?.subcategory ?? null) !== crop) form.setValue("harvest_id", LET_STOCK_CHOOSE);
                    field.onChange(next);
                  }}
                  onBlur={field.onBlur}
                />
              )}
            />
            <PartnerField
              form={form}
              name="producer"
              label="Produtor"
              description={isDirection(values.direction) ? OWNER_HELP[values.direction] : undefined}
              leading
            />
            {outbound ? (
              <PartnerField form={form} name="customer" label="Cliente" description="Quem recebe o grão." optional />
            ) : null}
            <TractorPlateField form={form} />
          </div>
        </>
      ),
      review: (current) => (
        <>
          {reviewValue("Sentido", isDirection(current.direction) ? DIRECTION_LABELS[current.direction] : null)}
          <LabeledValue label="Produto" value={<ProductName id={current.product_id} />} />
          <LabeledValue label="Produtor" value={<PartnerName id={current.producer} />} />
          {outbound ? customerValue(current) : null}
          {reviewValue("Placa do cavalo", normalizePlate(current.tractor_plate) || null)}
        </>
      ),
    },
    {
      id: "pesagens",
      title: STEP_TITLES.weighings,
      description: "Os horários são os de Brasília. O que está no ticket de papel.",
      fields: ["gross_weight_kg", "tare_weight_kg", "second_date", "second_time", ...moreFields],
      sensitive: [{ name: "trailer_plates", label: "placas da carreta" }],
      render: ({ omitted }) => (
        <>
          {focusSecond ? <FocusSecondDate form={form} onDone={() => setFocusSecond(false)} /> : null}
          <WeightFields form={form} grain={grain} />
          <div className="grid gap-4 md:grid-cols-2">
            <WeighingPair form={form} which="second" />
          </div>
          <p role="status" className="sr-only">
            {overlapWarning}
          </p>
          <MoreData
            form={form}
            fields={moreFields}
            summary={outbound ? MORE_SUMMARY : `Descontos, ${showsHarvest ? "safra, " : ""}${MORE_INBOUND_SUMMARY}`}
            startsOpen={omitted.includes("trailer_plates")}
            hasWarning={overlapWarning !== null}
          >
            {outbound ? null : <ManualDiscountFields netGrams={net === null ? null : net * 1000} />}
            <div className="grid gap-4 md:grid-cols-2 md:items-start">
              {showsHarvest ? (
                <FormField
                  control={form.control}
                  name="harvest_id"
                  label="Safra"
                  optional
                  description={harvestHelp}
                  render={({ field, controlProps }) => (
                    <HarvestSelect
                      {...controlProps}
                      aria-required={undefined}
                      ref={field.ref}
                      value={field.value}
                      crop={crop}
                      leadingOptions={[{ value: LET_STOCK_CHOOSE, label: LET_STOCK_CHOOSE_LABEL }]}
                      optionNote={(value) => (value === newestId ? "Mais recente" : null)}
                      onChange={(next) => field.onChange(next ?? LET_STOCK_CHOOSE)}
                      onBlur={field.onBlur}
                    />
                  )}
                />
              ) : outbound && grain ? (
                <p className="text-sm text-muted-foreground">{OUTBOUND_HARVEST_LINE}</p>
              ) : null}
              <WeighingPair form={form} which="first" />
            </div>
            <ReasonFields form={form} />
            <div className="grid gap-4 md:grid-cols-2 md:items-start">
              <TrailerPlatesField form={form} />
              {outbound ? null : <PartnerField form={form} name="customer" label="Cliente" optional />}
              <PartnerField form={form} name="carrier" label="Transportadora" optional />
              <PartnerField form={form} name="driver" label="Motorista" optional />
              <PartnerField form={form} name="grain_merchant" label="Cerealista" optional />
            </div>
          </MoreData>
        </>
      ),
      review: (current) => {
        const gross = wholeKilos(current.gross_weight_kg);
        const tare = wholeKilos(current.tare_weight_kg);
        const net = netKilos(current);
        const final = finalGrams(current);
        const discounts =
          current.direction === "inbound"
            ? manualDiscountsText(manualDiscountPercentages(current.manual_discounts) ?? {})
            : "";
        const second = whenText(current.second_date, current.second_time);
        const first = whenText(current.first_date, current.first_time);
        const trailers = trailerPlates(current);
        return (
          <>
            {reviewValue("Peso bruto", gross === null ? null : kilos(gross))}
            {reviewValue("Tara", tare === null ? null : kilos(tare))}
            {reviewValue("Peso líquido", net === null ? null : kilos(net))}
            {current.direction === "inbound" ? reviewValue("Descontos", discounts || null) : null}
            {discounts ? reviewValue("Peso final", final === null ? null : formatQuantity(final, "kg")) : null}
            {reviewValue("2ª pesagem", second)}
            {reviewValue("1ª pesagem", first ?? (second ? `${second} (igual à 2ª)` : null))}
            {grain ? (
              <LabeledValue
                label="Safra"
                value={showsHarvest ? <HarvestName id={current.harvest_id} /> : STOCK_CHOOSES}
              />
            ) : null}
            {reviewValue(
              "Motivo",
              isManualReason(current.reason)
                ? manualReasonText(current.reason, current.reason_text.trim() || null)
                : REASON_NOT_GIVEN,
            )}
            {reviewValue("Documento", current.source_document.trim() || null)}
            {reviewValue("Placas da carreta", trailers.length > 0 ? trailers.join(", ") : null)}
            {outbound ? null : customerValue(current)}
            <LabeledValue label="Transportadora" value={current.carrier ? <PartnerName id={current.carrier} /> : null} />
            <LabeledValue label="Motorista" value={current.driver ? <PartnerName id={current.driver} /> : null} />
            <LabeledValue
              label="Cerealista"
              value={current.grain_merchant ? <PartnerName id={current.grain_merchant} /> : null}
            />
          </>
        );
      },
    },
  ];

  const onReview = etapa === steps.length + 1;
  const duplicateBody = onReview ? duplicateCheckBody(values) : null;
  const duplicates = useDuplicateCheck(duplicateBody);
  const duplicateShown = duplicateBody !== null && (duplicates.data?.count ?? 0) > 0;
  const changeDate = () => {
    setClosedHarvest(null);
    setFocusSecond(true);
    void setEtapa(2);
  };

  return (
    <div className="mx-auto flex w-full max-w-3xl flex-col">
      <PageHeader
        title={NEW_MANUAL_TICKET_LABEL}
        description={MANUAL_FORM_DESCRIPTION}
        breadcrumb={
          <PageBreadcrumb
            trail={canReadTickets ? TRAIL : [{ label: TRAIL[0].label }]}
            current={NEW_MANUAL_TICKET_LABEL}
          />
        }
      />
      <p role="status" aria-live="polite" className="sr-only">
        {announcement}
      </p>
      <p role="status" aria-live="polite" className="sr-only">
        {duplicateShown ? DUPLICATE_STATUS : ""}
      </p>
      <StepForm
        form={form}
        steps={steps}
        mode="steps"
        formId={FORM_ID}
        draftVersion={DRAFT_VERSION}
        submitLabel={SUBMIT_LABEL}
        pendingLabel={PENDING_LABEL}
        onSubmit={onSubmit}
        onCancel={() => router.push(leavePath)}
        apiErrors={API_ERRORS}
        review={{
          before: () => (
            <>
              <EarlierRecordActions
                href={canReadTickets ? TICKETS_PATH : undefined}
                label="Ver tickets"
                onRegisterAsNew={() => {
                  renewKey();
                  answerLost.current = false;
                }}
              />
              {closedHarvest ? <ClosedHarvestAlert message={closedHarvest} onChangeDate={changeDate} /> : null}
              {duplicateBody && duplicates.data && duplicateShown ? (
                <DuplicateWarning plate={duplicateBody.tractor_plate ?? ""} answer={duplicates.data} />
              ) : null}
            </>
          ),
          consequence: (current) => consequenceText(current, product.data?.name ?? null),
        }}
        another={
          canReadTickets
            ? {
                label: ANOTHER_LABEL,
                pendingLabel: PENDING_LABEL,
                announcement: () => cleared.current,
              }
            : undefined
        }
        restartOnSave={canReadTickets ? undefined : { announcement: () => cleared.current }}
        submitDisabled={blockers.length > 0}
      />
      {weight.dialog}
    </div>
  );
}

function ManualTicketForbidden() {
  const canReadTickets = useCan("ticket:read");
  return (
    <ForbiddenState
      description={MANUAL_FORBIDDEN_TEXT}
      action={
        <Button asChild>
          {canReadTickets ? <Link href={TICKETS_PATH}>Voltar para tickets</Link> : <Link href="/">Ir para o início</Link>}
        </Button>
      }
    />
  );
}

export function ManualTicketPage() {
  const canCreate = useCan(MANUAL_PERMISSION);
  const companyId = useActiveCompany()?.company.id;
  return canCreate ? <ManualTicketForm key={companyId} /> : <ManualTicketForbidden />;
}
