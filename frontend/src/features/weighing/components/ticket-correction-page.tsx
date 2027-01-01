"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useQueryClient } from "@tanstack/react-query";
import { CircleAlert, Info, TriangleAlert, X } from "lucide-react";
import Link from "next/link";
import { useRouter } from "next/navigation";
import { useEffect, useId, useRef, useState, type MouseEvent, type ReactNode } from "react";
import {
  Controller,
  useFieldArray,
  useForm,
  useFormState,
  useWatch,
  type UseFormReturn,
} from "react-hook-form";

import { CANCEL_LABEL, ConfirmDialog } from "@/components/shared/confirm-dialog";
import { DateInput } from "@/components/shared/date-input";
import { DocumentTitle } from "@/components/shared/document-title";
import { ErrorAlert } from "@/components/shared/error-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { Form } from "@/components/shared/form";
import { DISCARD_CHANGES } from "@/components/shared/form-actions";
import { FieldErrorMessage, FormField } from "@/components/shared/form-field";
import { NotFoundState } from "@/components/shared/not-found-state";
import { NumberTextInput } from "@/components/shared/number-text-input";
import { PageBreadcrumb } from "@/components/shared/page-breadcrumb";
import { PageHeader } from "@/components/shared/page-header";
import { PendingButton } from "@/components/shared/pending-button";
import { QuantityInput } from "@/components/shared/quantity-input";
import { StillWaitingNotice } from "@/components/shared/still-waiting-notice";
import { TextLink } from "@/components/shared/text-link";
import { TimeInput } from "@/components/shared/time-input";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { Field, FieldDescription, FieldLabel, FieldLegend, FieldSet } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { InputGroup, InputGroupAddon, InputGroupText } from "@/components/ui/input-group";
import { Skeleton } from "@/components/ui/skeleton";
import { Textarea } from "@/components/ui/textarea";
import { useCan, useCanAny } from "@/lib/account/active-company-context";
import { ApiError, errorMessage, isApiError } from "@/lib/api/api-error";
import { sayReadError } from "@/lib/api/say-read-error";
import type { ApiErrorOptions } from "@/lib/form-errors";
import { formatCalendarDate, formatDateTime } from "@/lib/formatters";
import { COMPANY_STOCK_LABEL, PARTNERS_NO_PERMISSION, PartnerCombobox } from "@/components/shared/partner-combobox";
import { PRODUCTS_NO_PERMISSION, ProductCombobox } from "@/components/shared/product-combobox";
import { REGISTER_MOVEMENT } from "@/lib/permissions";
import { GRAIN_CATEGORY } from "@/lib/product-categories";
import { partnerKeys } from "@/lib/records/partners";
import { productKeys } from "@/lib/records/products";
import { notify } from "@/lib/notify";
import { formatQuantity, kgDecimalToGrams } from "@/lib/units";

import { discountAliasKeys, participantAliasKeys, productAliasKeys } from "../api/keys";
import { isManualTicket, manualOf, type ManualInfo } from "../lib/manual-ticket";
import {
  MANUAL_EXCLUDED_PARTNER_TYPES,
  MANUAL_GROSS_CONFIRM_FROM_KG,
  MANUAL_GROSS_MAX_KG,
  MANUAL_LIMIT_MESSAGES,
  MANUAL_MAX_TRAILER_PLATES,
} from "../lib/manual-limits";
import {
  ticketQueryOptions,
  useRepostTicket,
  useUpdateTicket,
  type Ticket,
} from "../api/tickets";
import {
  MANUAL_OWN_STOCK,
  ROLE_FIELDS,
  NOTHING_CHANGED,
  NOTHING_CHANGED_YET,
  changeCountText,
  choiceSummary,
  correctionDefaults,
  correctionDiff,
  isGrainChoice,
  stockFieldDefaults,
  type RoleField,
} from "../lib/correction";
import type { CodeChoice } from "../lib/code-choice";
import { manualDiscountsText, manualDiscountsTotal } from "../lib/manual-discounts";
import { EXIT_COVERS_TICKET, coveredTicketOf, duplicateLines, type CoveredTicket } from "../lib/do-not-post";
import {
  DIRECTION_LABELS,
  MANUAL_REASON_LABELS,
  PARTNER_TYPE_LABELS,
  REASON_NOT_GIVEN,
  TICKETS_PATH,
  isInStock,
  isRepostable,
  isWaiting,
  situationOf,
  ticketHref,
  type Situation,
} from "../lib/labels";
import { isForbidden, isNotFound } from "../lib/page-errors";
import { NOTE_HAS_PURCHASE, rejectionCause, reversalRejection } from "../lib/ticket-view";
import { useCanUntieNote } from "../lib/use-can-untie-note";
import { settledText, useWaitedTicket } from "../lib/use-waited-ticket";
import {
  brasiliaParts,
  correctionSchema,
  manualDiscountPercentages,
  normalizePlate,
  type CorrectionInput,
  type CorrectionValues,
} from "../schemas/correction-schema";
import { AliasCombobox, useCanReadCodes, type AliasKind } from "./alias-combobox";
import {
  DirectionField,
  LockedValue,
  NoCodesValue,
  PLATE_HELP,
  TrailerPlates,
  lockedLine,
} from "./correction-parts";
import { ManualDiscountFields } from "./manual-discount-fields";
import { RevertTicketDialog } from "./stock-dialogs";
import { DirectionBadge, SituationBadge } from "./ticket-badges";
import { STOCK_WHO } from "./ticket-status-block";
import {
  WEIGHT_NOT_CONFIRMED,
  isWeightConfirmationRequired,
  useWeightConfirm,
} from "./weight-confirm";

type CorrectionForm = UseFormReturn<CorrectionInput, unknown, CorrectionValues>;

export const READ_ONLY_TEXT = "Você pode ver este ticket, mas não pode corrigi-lo.";
export const UNLOCKED_TEXT =
  "Situação do ticket: Lançamento desfeito. Os campos que mexem no estoque estão liberados.";
export const NOT_FOUND_HINT =
  "Confira o produto, os participantes e os descontos: algum código pode ter deixado de existir.";
export const REASON_HELP = "Fica registrado com o seu nome, a data e os campos que você mudou.";
export const REFRESH_TICKET = "Atualizar o ticket";
export const MANUAL_NOT_FOUND_HINT = "Algum cadastro deixou de existir: o produto ou um parceiro. Escolha de novo.";
export const MANUAL_NUMBER_HELP = "O número é do sistema e não muda.";

const AVULSA_HELP = "Caminhão de terceiros pesado na balança. Não entra no estoque e não gera cobrança.";
const AVULSA_MARKING = "Ao salvar, o ticket sai do estoque e fica como “Fora do estoque”.";
const AVULSA_UNMARKING =
  "Ao salvar, o ticket passa pela mesma checagem de um ticket novo: entra no estoque se o produto e o produtor estiverem vinculados; senão, fica aguardando vínculo.";

const API_ERRORS: ApiErrorOptions<CorrectionInput> = {
  fields: {
    product_id: "product",
    own_stock: "producer",
    "partners.producer": "producer",
    "partners.customer": "customer",
    "partners.carrier": "carrier",
    "partners.driver": "driver",
    "partners.grain_merchant": "grain_merchant",
    first_weighing_at: "first_date",
    second_weighing_at: "second_date",
    discounts: "discounts",
    trailer_plates: "trailer_plates",
  },
  codes: {
    [EXIT_COVERS_TICKET]: "none",
    ticket_unchanged: "none",
    ticket_in_stock: "none",
    not_found: "none",
    conflict: "none",
    [WEIGHT_NOT_CONFIRMED]: "none",
    [NOTE_HAS_PURCHASE]: "alert",
  },
};

const ROLE_PLACEHOLDERS: Readonly<Record<RoleField, string>> = {
  producer: "Escolha o produtor",
  customer: "Escolha o cliente",
  carrier: "Escolha a transportadora",
  driver: "Escolha o motorista",
  grain_merchant: "Escolha a cerealista",
};

type TopProblem = {
  kind: "in_stock" | "not_found" | "conflict" | "covers_ticket";
  message: string;
  covered?: CoveredTicket | null;
};

function SectionTitle({ id, children }: { id?: string; children: ReactNode }) {
  return (
    <h2 id={id} className="text-lg font-semibold tracking-tight">
      {children}
    </h2>
  );
}

function LockedNote({ fields }: { fields: readonly string[] }) {
  return <p className="text-sm text-muted-foreground">{lockedLine(fields)}</p>;
}

function choiceLine(choice: CodeChoice | null): string {
  if (!choice) return "";
  if (choice.name === null) return `Código ${choice.code ?? ""}`.trim();
  return choice.code ? `${choice.name} · código ${choice.code}` : choice.name;
}

function SituationNotice({
  ticket,
  timedOut,
  refreshing,
  onRefresh,
  onRevert,
}: {
  ticket: Ticket;
  timedOut: boolean;
  refreshing: boolean;
  onRefresh: () => void;
  onRevert: () => void;
}) {
  const canRegister = useCanAny(REGISTER_MOVEMENT);
  const canUntieNote = useCanUntieNote();
  const situation = situationOf(ticket);
  switch (situation) {
    case "conferir_duplicado": {
      const lines = duplicateLines(ticket).map((line) => line.text);
      return (
        <Alert variant="warning" role="status">
          <TriangleAlert aria-hidden="true" />
          <AlertDescription className="flex flex-col gap-1 [&_p:not(:last-child)]:mb-0">
            {(lines.length > 0 ? lines : [rejectionCause(ticket.stock_rejection ?? "").text]).map((line) => (
              <p key={line}>{line}</p>
            ))}
          </AlertDescription>
        </Alert>
      );
    }
    case "esperando_aprovacao":
    case "aprovacao_recusada": {
      const reason = manualOf(ticket)?.approval?.reason;
      return (
        <Alert variant="info" role="status">
          <Info aria-hidden="true" />
          <AlertDescription className="flex flex-col gap-1 [&_p:not(:last-child)]:mb-0">
            {situation === "aprovacao_recusada" ? (
              <>
                <p>Um responsável recusou este ticket. Ao salvar a correção, ele volta a esperar aprovação.</p>
                {reason ? <p className="wrap-anywhere">{`Motivo da recusa: ${reason}`}</p> : null}
              </>
            ) : (
              <p>Este ticket está esperando a aprovação de um responsável, que verá os dados já corrigidos.</p>
            )}
          </AlertDescription>
        </Alert>
      );
    }
    case "rejected": {
      const cause = rejectionCause(ticket.stock_rejection ?? "", ticket, canUntieNote);
      return (
        <Alert variant="info" role="status">
          <Info aria-hidden="true" />
          <AlertDescription className="flex flex-col gap-1 [&_p:not(:last-child)]:mb-0">
            {cause.fix === "note" ? null : (
              <p>O estoque recusou este ticket. Corrija o que estiver errado e relance o ticket.</p>
            )}
            <p>{cause.text}</p>
            {cause.code ? <p>{`Código: ${cause.code}`}</p> : null}
          </AlertDescription>
        </Alert>
      );
    }
    case "reverted":
      return (
        <Alert variant="info" role="status">
          <Info aria-hidden="true" />
          <AlertDescription>O lançamento foi desfeito. Corrija o que estiver errado e relance o ticket.</AlertDescription>
        </Alert>
      );
    case "posted": {
      const refusal = ticket.stock_rejection
        ? reversalRejection(ticket.stock_rejection, ticket.closed_month, canRegister)
        : null;
      return (
        <Alert variant="warning" role="status">
          <TriangleAlert aria-hidden="true" />
          <AlertTitle>Este ticket está no estoque</AlertTitle>
          <AlertDescription className="flex flex-col items-start gap-3 [&_p:not(:last-child)]:mb-0">
            <p>
              {isManualTicket(ticket)
                ? "Documento de origem, 1ª pesagem, placas, transportadora, motorista e cerealista podem ser corrigidos agora. Para mudar pesos, descontos, 2ª pesagem, sentido, produto, produtor ou cliente, primeiro desfaça o lançamento no estoque."
                : "Código, 1ª pesagem, placas, descontos, transportadora, motorista e cerealista podem ser corrigidos agora. Para mudar pesos, 2ª pesagem, sentido, produto, produtor, cliente ou pesagem avulsa, primeiro desfaça o lançamento no estoque."}
            </p>
            {refusal ? (
              <p>
                {`Não foi possível desfazer o lançamento. ${refusal.text}`}
                {refusal.code ? ` Código: ${refusal.code}` : null}
              </p>
            ) : null}
            <Button type="button" variant="outline" className="text-foreground max-sm:w-full" onClick={onRevert}>
              Desfazer lançamento
            </Button>
          </AlertDescription>
        </Alert>
      );
    }
    case "requested":
    case "reversal_requested":
      return (
        <Alert variant="info" role="status">
          <Info aria-hidden="true" />
          <AlertTitle>O estoque está respondendo</AlertTitle>
          <AlertDescription className="flex flex-col gap-2">
            <p>Os campos que mexem no estoque abrem quando ele responder. Costuma levar poucos segundos.</p>
            {timedOut ? (
              <StillWaitingNotice who={STOCK_WHO} onRefresh={onRefresh} refreshing={refreshing} className="text-foreground" />
            ) : null}
          </AlertDescription>
        </Alert>
      );
    default:
      return null;
  }
}

function useCorrectionValues(form: CorrectionForm): CorrectionInput {
  useWatch({ control: form.control });
  return form.getValues();
}

function netGramsOf(values: CorrectionInput): number | null {
  const { gross_weight_kg: gross, tare_weight_kg: tare } = values;
  return typeof gross === "number" && typeof tare === "number" && gross >= tare ? (gross - tare) * 1000 : null;
}

function discountGrams(values: CorrectionInput): number {
  if (values.manual) {
    const percentages = values.direction === "outbound" ? null : manualDiscountPercentages(values.manual_discounts);
    return manualDiscountsTotal(netGramsOf(values) ?? 0, percentages ?? {});
  }
  return values.discounts.reduce(
    (sum, row) => sum + (typeof row.weight_kg === "string" ? (kgDecimalToGrams(row.weight_kg) ?? 0) : 0),
    0,
  );
}

function WeightsLine({ ticket, form }: { ticket: Ticket; form: CorrectionForm }) {
  const values = useCorrectionValues(form);
  const gross = typeof values.gross_weight_kg === "number" ? values.gross_weight_kg : null;
  const tare = typeof values.tare_weight_kg === "number" ? values.tare_weight_kg : null;
  const discounts = discountGrams(values);
  const grain = isGrainChoice(ticket, values.product);
  const text = (grams: number | null) => {
    if (grams === null) return "—";
    const kilos = formatQuantity(grams, "kg");
    return grain ? `${kilos} (${formatQuantity(grams, "sc")})` : kilos;
  };
  const net = gross !== null && tare !== null ? (gross - tare) * 1000 : null;
  const final = net !== null ? net - discounts : null;
  return (
    <p className="text-sm tabular-nums text-muted-foreground">
      {`Peso líquido ${text(net)} · Peso final ${text(final)}`}
    </p>
  );
}

function DiscountsTotal({ form }: { form: CorrectionForm }) {
  const values = useCorrectionValues(form);
  const total = discountGrams(values);
  return (
    <p className="text-sm tabular-nums">{`Total dos descontos: ${formatQuantity(total, "kg")}`}</p>
  );
}

function ManualDiscounts({ form, locked }: { form: CorrectionForm; locked: boolean }) {
  const values = useCorrectionValues(form);
  if (locked) {
    const text = manualDiscountsText(manualDiscountPercentages(values.manual_discounts) ?? {});
    return <LockedValue label="Descontos" value={text} />;
  }
  return values.direction === "outbound" ? null : <ManualDiscountFields netGrams={netGramsOf(values)} />;
}

function CodeField({
  form,
  name,
  label,
  kind,
  scaleId,
  placeholder,
  partnerType,
  locked,
}: {
  form: CorrectionForm;
  name: "product" | RoleField;
  label: string;
  kind: AliasKind;
  scaleId: string;
  placeholder: string;
  partnerType?: RoleField;
  locked: boolean;
}) {
  const canRead = useCanReadCodes(kind);
  const current = form.getValues(name);
  if (locked) return <LockedValue label={label} value={choiceLine(current)} />;
  if (!canRead) return <NoCodesValue label={label} value={choiceLine(current) || "—"} />;
  return (
    <FormField
      control={form.control}
      name={name}
      label={label}
      render={({ field, controlProps }) => (
        <AliasCombobox
          {...controlProps}
          aria-required={undefined}
          ref={field.ref}
          kind={kind}
          scaleId={scaleId}
          partnerType={partnerType}
          value={field.value}
          onChange={field.onChange}
          onBlur={field.onBlur}
          placeholder={placeholder}
          searchLabel={`Buscar ${label.toLowerCase()}`}
          sheetTitle={label}
          clearLabel={`Limpar ${label.toLowerCase()}`}
        />
      )}
    />
  );
}

function ManualRecordField({
  form,
  name,
  label,
  placeholder,
  locked,
}: {
  form: CorrectionForm;
  name: "product" | RoleField;
  label: string;
  placeholder: string;
  locked: boolean;
}) {
  const queryClient = useQueryClient();
  const product = name === "product";
  const canRead = useCan(product ? "product:read" : "partner:read");
  const current = form.getValues(name);
  const required = name === "product" || name === "producer";
  if (locked) return <LockedValue label={label} value={current?.name ?? ""} />;
  if (!canRead) {
    return (
      <dl className="flex flex-col gap-1.5">
        <dt className="text-sm font-medium">{label}</dt>
        <dd>{current?.name ?? "—"}</dd>
        <dd className="text-sm text-muted-foreground">{product ? PRODUCTS_NO_PERMISSION : PARTNERS_NO_PERMISSION}</dd>
      </dl>
    );
  }
  return (
    <FormField
      control={form.control}
      name={name}
      label={label}
      optional={!required}
      render={({ field, controlProps }) =>
        product ? (
          <ProductCombobox
            {...controlProps}
            ref={field.ref}
            unit="kilogram"
            placeholder={placeholder}
            value={field.value?.id ?? null}
            onChange={(next, record) => {
              if (next && record) queryClient.setQueryData(productKeys.detail(next), record);
              field.onChange(
                next
                  ? { id: next, name: record?.name ?? null, code: null, link: null, grain: record?.category === GRAIN_CATEGORY }
                  : null,
              );
            }}
            onBlur={field.onBlur}
          />
        ) : (
          <PartnerCombobox
            {...controlProps}
            aria-required={required ? controlProps["aria-required"] : undefined}
            ref={field.ref}
            typeFirst={name}
            excludeTypes={MANUAL_EXCLUDED_PARTNER_TYPES}
            placeholder={placeholder}
            value={field.value?.id ?? null}
            leadingOptions={name === "producer" ? [{ value: MANUAL_OWN_STOCK, label: COMPANY_STOCK_LABEL }] : undefined}
            clearLabel={required ? undefined : `Limpar ${label.toLowerCase()}`}
            onChange={(next, record) => {
              if (next && record) queryClient.setQueryData(partnerKeys.detail(next), record);
              field.onChange(
                next
                  ? {
                      id: next,
                      name: next === MANUAL_OWN_STOCK ? COMPANY_STOCK_LABEL : (record?.name ?? null),
                      code: null,
                      link: null,
                      grain: false,
                    }
                  : null,
              );
            }}
            onBlur={field.onBlur}
          />
        )
      }
    />
  );
}

function manualReasonLine(ticket: Ticket, manual: ManualInfo): string {
  const date = formatCalendarDate(brasiliaParts(ticket.created_at).date);
  const reason = manual.reason_text === REASON_NOT_GIVEN ? REASON_NOT_GIVEN : MANUAL_REASON_LABELS[manual.reason];
  return `Lançado em ${date}: ${reason}`;
}

function DateTimeField({
  form,
  which,
  locked,
  ticket,
}: {
  form: CorrectionForm;
  which: "first" | "second";
  locked: boolean;
  ticket: Ticket;
}) {
  const label = which === "first" ? "1ª pesagem" : "2ª pesagem";
  if (locked) {
    return (
      <LockedValue
        label={label}
        value={formatDateTime(which === "first" ? ticket.first_weighing_at : ticket.second_weighing_at)}
      />
    );
  }
  return (
    <div className="grid grid-cols-[minmax(0,1fr)_6rem] items-start gap-2">
      <FormField
        control={form.control}
        name={which === "first" ? "first_date" : "second_date"}
        label={label}
        render={({ field, controlProps }) => (
          <DateInput
            {...controlProps}
            ref={field.ref}
            name={field.name}
            value={field.value}
            onChange={field.onChange}
            onBlur={field.onBlur}
            className="max-md:h-11"
          />
        )}
      />
      <FormField
        control={form.control}
        name={which === "first" ? "first_time" : "second_time"}
        label="Hora"
        render={({ field, controlProps }) => (
          <TimeInput
            {...controlProps}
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

function keepText(text: string): string {
  return text;
}

function DiscountRows({
  form,
  scaleId,
}: {
  form: CorrectionForm;
  scaleId: string;
}) {
  const discounts = useFieldArray({ control: form.control, name: "discounts" });
  const values = useCorrectionValues(form);
  const { errors } = useFormState({ control: form.control, name: "discounts" });
  const groupError = errors.discounts?.root?.message ?? errors.discounts?.message;
  const groupErrorId = useId();
  const usedIds = values.discounts.flatMap((row) => (row.alias ? [row.alias.id] : []));
  const canRead = useCanReadCodes("discount");
  const focusAfter = useRef<number | null>(null);

  useEffect(() => {
    const index = focusAfter.current;
    if (index === null) return;
    focusAfter.current = null;
    if (index >= 0 && index < discounts.fields.length) form.setFocus(`discounts.${index}.alias`);
  }, [discounts.fields.length, form]);

  return (
    <FieldSet data-invalid={groupError ? true : undefined} className="min-w-0 gap-4">
      <FieldLegend className="mb-0">
        <SectionTitle>Descontos</SectionTitle>
      </FieldLegend>
      <ul className="flex flex-col gap-4">
        {discounts.fields.map((item, index) => (
          <li key={item.id} className="flex min-w-0 flex-col gap-3 max-md:surface max-md:p-3 md:grid md:grid-cols-[minmax(0,2fr)_repeat(3,minmax(0,1fr))_auto] md:items-start">
            {canRead ? (
              <FormField
                control={form.control}
                name={`discounts.${index}.alias`}
                label="Desconto"
                render={({ field, controlProps }) => (
                  <AliasCombobox
                    {...controlProps}
                    ref={field.ref}
                    kind="discount"
                    scaleId={scaleId}
                    value={field.value}
                    onChange={field.onChange}
                    onBlur={field.onBlur}
                    placeholder="Escolha o desconto"
                    searchLabel="Buscar desconto"
                    sheetTitle="Desconto"
                    usedIds={usedIds}
                  />
                )}
              />
            ) : (
              <NoCodesValue label="Desconto" value={choiceSummary(values.discounts[index]?.alias ?? null)} />
            )}
            <div className="grid grid-cols-[repeat(2,minmax(0,1fr))] gap-3 md:contents">
              <FormField
                control={form.control}
                name={`discounts.${index}.measured_value`}
                label="Medido"
                optional
                render={({ field, controlProps }) => (
                  <NumberTextInput
                    {...controlProps}
                    {...field}
                    sanitize={keepText}
                    inputMode="decimal"
                    className="tabular-nums max-md:h-11 max-md:text-base"
                  />
                )}
              />
              <FormField
                control={form.control}
                name={`discounts.${index}.discount_percentage`}
                label="Percentual"
                optional
                render={({ field, controlProps }) => (
                  <InputGroup className="max-md:h-11">
                    <NumberTextInput
                      grouped
                      {...controlProps}
                      {...field}
                      sanitize={keepText}
                      inputMode="decimal"
                      className="tabular-nums max-md:text-base"
                    />
                    <InputGroupAddon align="inline-end">
                      <InputGroupText>%</InputGroupText>
                    </InputGroupAddon>
                  </InputGroup>
                )}
              />
              <FormField
                control={form.control}
                name={`discounts.${index}.weight_kg`}
                label="Peso descontado"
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
                    decimals={3}
                    className="max-md:h-11 max-md:text-base"
                  />
                )}
              />
            </div>
            <Button
              type="button"
              variant="ghost"
              aria-label={`Remover desconto ${index + 1}`}
              className="self-start max-md:w-full md:mt-6 md:size-11 md:px-0"
              onClick={() => {
                focusAfter.current = index - 1;
                discounts.remove(index);
              }}
            >
              <X aria-hidden="true" />
              <span className="md:sr-only">Remover desconto</span>
            </Button>
          </li>
        ))}
      </ul>
      <div className="flex flex-col gap-2 md:flex-row md:items-center md:justify-between">
        <Button
          type="button"
          variant="link"
          className="self-start px-0 max-md:h-11"
          disabled={!canRead}
          onClick={() => {
            focusAfter.current = discounts.fields.length;
            discounts.append({ alias: null, measured_value: "", discount_percentage: "", weight_kg: null });
          }}
        >
          Adicionar desconto
        </Button>
        <DiscountsTotal form={form} />
      </div>
      {groupError ? <FieldErrorMessage id={groupErrorId} message={groupError} /> : null}
    </FieldSet>
  );
}

function ThirdPartyField({ form, ticket, locked }: { form: CorrectionForm; ticket: Ticket; locked: boolean }) {
  const checked = useWatch({ control: form.control, name: "third_party" });
  if (locked) {
    return <LockedValue label="Esta é uma pesagem avulsa" value={ticket.third_party ? "Sim" : "Não"} />;
  }
  const help =
    checked && !ticket.third_party ? AVULSA_MARKING : !checked && ticket.third_party ? AVULSA_UNMARKING : AVULSA_HELP;
  return (
    <Controller
      control={form.control}
      name="third_party"
      render={({ field }) => (
        <Field orientation="horizontal" className="items-start">
          <Checkbox
            id="pesagem-avulsa"
            ref={field.ref}
            checked={field.value}
            onCheckedChange={(next) => field.onChange(next === true)}
            aria-describedby="pesagem-avulsa-ajuda"
            className="mt-0.5"
          />
          <div className="flex flex-col gap-1">
            <FieldLabel htmlFor="pesagem-avulsa" className="font-normal">
              Esta é uma pesagem avulsa
            </FieldLabel>
            <FieldDescription id="pesagem-avulsa-ajuda">{help}</FieldDescription>
          </div>
        </Field>
      )}
    />
  );
}

function Summary({
  ticket,
  form,
  locked,
  notice,
}: {
  ticket: Ticket;
  form: CorrectionForm;
  locked: boolean;
  notice: string | null;
}) {
  const values = useCorrectionValues(form);
  const { lines } = correctionDiff(ticket, values, locked);
  const [announced, setAnnounced] = useState("");
  const text = lines.length > 0 ? changeCountText(lines.length) : "";

  useEffect(() => {
    const timer = window.setTimeout(() => setAnnounced(text), 1_000);
    return () => window.clearTimeout(timer);
  }, [text]);

  return (
    <div className="flex flex-col gap-2">
      <h3 className="font-semibold">O que vai mudar</h3>
      {notice ? (
        <Alert variant="info" role="status">
          <Info aria-hidden="true" />
          <AlertDescription>{notice}</AlertDescription>
        </Alert>
      ) : lines.length === 0 ? (
        <p className="text-sm text-muted-foreground">{NOTHING_CHANGED_YET}</p>
      ) : (
        <ul className="ml-5 list-disc text-sm">
          {lines.map((line) => (
            <li key={line}>{line}</li>
          ))}
        </ul>
      )}
      <p aria-live="polite" className="sr-only">
        {announced}
      </p>
    </div>
  );
}

function ReasonField({ form }: { form: CorrectionForm }) {
  return (
    <FormField
      control={form.control}
      name="reason"
      label="Motivo da correção"
      description={REASON_HELP}
      render={({ field, controlProps }) => (
        <Textarea {...controlProps} {...field} rows={3} autoComplete="off" className="max-md:text-base" />
      )}
    />
  );
}

function CorrectionActions({
  relaunchable,
  relaunching,
  blocked,
  onCancel,
  onRelaunch,
}: {
  blocked: boolean;
  relaunchable: boolean;
  relaunching: boolean;
  onCancel: () => void;
  onRelaunch: () => void;
}) {
  const { isDirty, isSubmitting } = useFormState();
  const [confirming, setConfirming] = useState(false);
  return (
    <div
      data-slot="form-actions"
      data-bottom-actions
      className="flex flex-wrap gap-2 max-md:sticky max-md:bottom-0 max-md:z-10 max-md:-mx-4 max-md:border-t max-md:bg-background max-md:p-4 max-md:pb-[calc(1rem+env(safe-area-inset-bottom))] md:justify-end"
    >
      <Button
        type="button"
        variant="outline"
        className="max-md:flex-1"
        onClick={() => (isDirty ? setConfirming(true) : onCancel())}
      >
        {CANCEL_LABEL}
      </Button>
      {relaunchable ? (
        <PendingButton
          type="button"
          variant="secondary"
          className="max-md:hidden"
          pending={isSubmitting && relaunching}
          pendingLabel="Salvando e relançando…"
          disabled={blocked}
          onClick={onRelaunch}
        >
          Salvar e relançar
        </PendingButton>
      ) : null}
      <PendingButton
        type="submit"
        className="max-md:flex-1"
        pending={isSubmitting && !relaunching}
        pendingLabel="Salvando…"
        disabled={isSubmitting || blocked}
      >
        Salvar correção
      </PendingButton>
      <ConfirmDialog
        open={confirming}
        onOpenChange={setConfirming}
        title={DISCARD_CHANGES.title}
        description={DISCARD_CHANGES.description}
        confirmLabel={DISCARD_CHANGES.confirm}
        cancelLabel={DISCARD_CHANGES.cancel}
        onConfirm={onCancel}
      />
    </div>
  );
}

function CorrectionForm({
  ticket,
  timedOut,
  refreshing,
  onRefresh,
}: {
  ticket: Ticket;
  timedOut: boolean;
  refreshing: boolean;
  onRefresh: () => void;
}) {
  const router = useRouter();
  const queryClient = useQueryClient();
  const formId = useId();
  const update = useUpdateTicket();
  const repost = useRepostTicket();
  const relaunch = useRef(false);
  const [relaunching, setRelaunching] = useState(false);
  const [top, setTop] = useState<TopProblem | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [reverting, setReverting] = useState(false);
  const locked = isInStock(ticket.stock_status);
  const relaunchable = isRepostable(ticket);
  const isManual = isManualTicket(ticket);
  const scaleId = ticket.scale_id;
  const manual = manualOf(ticket);
  const weight = useWeightConfirm<Ticket>({
    confirmLabel: "Confirmar e salvar",
    pendingLabel: "Salvando…",
  });
  const form = useForm<CorrectionInput, unknown, CorrectionValues>({
    resolver: zodResolver(correctionSchema),
    mode: "onTouched",
    defaultValues: correctionDefaults(ticket),
  });
  const plates = useFieldArray({ control: form.control, name: "trailer_plates" });
  const focusPlate = useRef<number | null>(null);

  useEffect(() => {
    if (!locked) return;
    const stock = stockFieldDefaults(ticket);
    form.setValue("direction", stock.direction);
    form.setValue("gross_weight_kg", stock.gross_weight_kg);
    form.setValue("tare_weight_kg", stock.tare_weight_kg);
    form.setValue("second_date", stock.second_date);
    form.setValue("second_time", stock.second_time);
    form.setValue("product", stock.product);
    form.setValue("producer", stock.producer);
    form.setValue("customer", stock.customer);
    form.setValue("manual_discounts", stock.manual_discounts);
    form.setValue("third_party", stock.third_party);
  }, [ticket, locked, form]);

  useEffect(() => {
    const index = focusPlate.current;
    if (index === null) return;
    focusPlate.current = null;
    if (index >= 0 && index < plates.fields.length) form.setFocus(`trailer_plates.${index}.value`);
  }, [plates.fields.length, form]);

  const resetStockFields = (fresh: Ticket) => {
    const stock = stockFieldDefaults(fresh);
    form.setValue("direction", stock.direction);
    form.setValue("gross_weight_kg", stock.gross_weight_kg);
    form.setValue("tare_weight_kg", stock.tare_weight_kg);
    form.setValue("second_date", stock.second_date);
    form.setValue("second_time", stock.second_time);
    form.setValue("product", stock.product);
    form.setValue("producer", stock.producer);
    form.setValue("customer", stock.customer);
    form.setValue("manual_discounts", stock.manual_discounts);
    form.setValue("third_party", stock.third_party);
  };

  const refreshTicket = async () => {
    try {
      const fresh = await queryClient.fetchQuery({ ...ticketQueryOptions(ticket.id), staleTime: 0 });
      resetStockFields(fresh);
      setTop(null);
    } catch (error) {
      sayReadError(error);
    }
  };

  const onSubmit = async (values: CorrectionValues) => {
    setTop(null);
    setNotice(null);
    const diff = correctionDiff(ticket, form.getValues(), locked);
    if (diff.lines.length === 0) {
      setNotice(NOTHING_CHANGED);
      form.setFocus(isManual ? "source_document" : "scale_code");
      return;
    }
    const body = { ...diff.body, reason: values.reason.trim() };
    const gross = diff.body.gross_weight_kg ?? undefined;
    if (gross !== undefined && gross > MANUAL_GROSS_MAX_KG) {
      throw new ApiError({
        status: 422,
        code: "invalid",
        message: MANUAL_LIMIT_MESSAGES.grossAboveMax,
        field: "gross_weight_kg",
      });
    }
    const send = (confirmed: boolean) =>
      update.mutateAsync({ id: ticket.id, body: confirmed ? { ...body, weight_confirmed: true } : body });
    let corrected: Ticket;
    try {
      let ask = gross !== undefined && gross >= MANUAL_GROSS_CONFIRM_FROM_KG;
      for (;;) {
        try {
          corrected = await (ask && gross !== undefined ? weight.ask(gross, () => send(true)) : send(false));
          break;
        } catch (error) {
          if (gross !== undefined && isWeightConfirmationRequired(error)) {
            ask = true;
            continue;
          }
          throw error;
        }
      }
    } catch (error) {
      if (isApiError(error)) {
        if (error.code === "ticket_unchanged") setNotice(error.message);
        if (error.code === "ticket_in_stock") setTop({ kind: "in_stock", message: error.message });
        if (error.code === "conflict") setTop({ kind: "conflict", message: error.message });
        if (error.code === EXIT_COVERS_TICKET) {
          setTop({ kind: "covers_ticket", message: error.message, covered: coveredTicketOf(error) });
        }
        if (error.status === 404) {
          setTop({ kind: "not_found", message: error.message });
          void Promise.all([
            queryClient.invalidateQueries({ queryKey: participantAliasKeys.lists() }),
            queryClient.invalidateQueries({ queryKey: productAliasKeys.lists() }),
            queryClient.invalidateQueries({ queryKey: discountAliasKeys.lists() }),
            ...(isManual
              ? [
                  queryClient.invalidateQueries({ queryKey: productKeys.all }),
                  queryClient.invalidateQueries({ queryKey: partnerKeys.all }),
                ]
              : []),
          ]);
          onRefresh();
        }
      }
      throw error;
    }
    if (situationOf(corrected) === "esperando_aprovacao") {
      notify.success(`Ticket corrigido. ${settledText("esperando_aprovacao")}`);
    } else if (relaunch.current) {
      try {
        const sent = await repost.mutateAsync({ id: ticket.id, body: {} });
        const situation = situationOf(sent);
        notify.success(
          situation === "conferir_duplicado" || situation === "esperando_aprovacao"
            ? `Ticket corrigido. ${settledText(situation)}`
            : "Ticket corrigido e enviado ao estoque.",
        );
      } catch (error) {
        notify.error(`Ticket corrigido, mas o estoque não recebeu: ${errorMessage(error)}. Relance pelo ticket.`);
      }
    } else {
      notify.success("Ticket corrigido.");
    }
    router.push(ticketHref(ticket.id));
  };

  const submitWithRelaunch = () => {
    relaunch.current = true;
    setRelaunching(true);
    const element = document.getElementById(formId);
    if (element instanceof HTMLFormElement) element.requestSubmit();
  };

  const resetIntent = (event: MouseEvent<HTMLDivElement>) => {
    if (event.target instanceof Element && event.target.closest('button[type="submit"]')) {
      relaunch.current = false;
      setRelaunching(false);
    }
  };

  const stockLocked = (label: string) => (locked ? [label] : []);
  const ticketLocked = stockLocked("Sentido");
  const weighingLocked = locked ? ["Peso bruto", "Tara", ...(isManual ? ["Descontos"] : []), "2ª pesagem"] : [];
  const codesLocked = locked ? ["Produto", "Produtor", "Cliente"] : [];
  const avulsaLocked = stockLocked("Pesagem avulsa");

  return (
    <div className="flex flex-col gap-6" onClickCapture={resetIntent}>
      {relaunchable ? (
        <Button
          type="button"
          variant="outline"
          className="w-full md:hidden"
          onClick={submitWithRelaunch}
        >
          Salvar e relançar
        </Button>
      ) : null}
      <SituationNotice
        ticket={ticket}
        timedOut={timedOut}
        refreshing={refreshing}
        onRefresh={onRefresh}
        onRevert={() => setReverting(true)}
      />
      {top ? (
        <Alert variant={top.kind === "in_stock" ? "warning" : "destructive"} role="alert">
          {top.kind === "in_stock" ? <TriangleAlert aria-hidden="true" /> : <CircleAlert aria-hidden="true" />}
          <AlertDescription className="flex flex-col items-start gap-3 [&_p:not(:last-child)]:mb-0">
            <p>{top.message}</p>
            {top.covered ? (
              <TextLink href={ticketHref(top.covered.id)}>{`Ver o ticket ${top.covered.code}`}</TextLink>
            ) : null}
            {top.kind === "not_found" ? <p>{isManual ? MANUAL_NOT_FOUND_HINT : NOT_FOUND_HINT}</p> : null}
            {top.kind !== "not_found" ? (
              <Button type="button" variant="outline" className="text-foreground" onClick={() => void refreshTicket()}>
                {REFRESH_TICKET}
              </Button>
            ) : null}
          </AlertDescription>
        </Alert>
      ) : null}
      <Form id={formId} form={form} onSubmit={onSubmit} apiErrors={API_ERRORS} errorSummary className="gap-8">
        <section aria-labelledby="secao-ticket" className="flex flex-col gap-4">
          <SectionTitle id="secao-ticket">Ticket</SectionTitle>
          {ticketLocked.length > 0 ? <LockedNote fields={ticketLocked} /> : null}
          {isManual ? (
            <>
              <dl className="flex flex-col gap-1.5">
                <dt className="text-sm font-medium">Número</dt>
                <dd>{ticket.scale_code}</dd>
                <dd className="text-sm text-muted-foreground">{MANUAL_NUMBER_HELP}</dd>
              </dl>
              <dl className="flex flex-col gap-1.5">
                <dt className="text-sm font-medium">Motivo do lançamento manual</dt>
                <dd>{manual ? manualReasonLine(ticket, manual) : ""}</dd>
              </dl>
              <FormField
                control={form.control}
                name="source_document"
                label="Nº do documento de origem"
                optional
                render={({ field, controlProps }) => (
                  <Input
                    {...controlProps}
                    {...field}
                    aria-required={undefined}
                    autoComplete="off"
                    className="max-md:h-11 max-md:text-base md:max-w-80"
                    onChange={(event) => field.onChange(event.target.value.replace(/\r\n|\r|\n/g, " "))}
                  />
                )}
              />
            </>
          ) : (
            <FormField
              control={form.control}
              name="scale_code"
              label="Código do ticket"
              render={({ field, controlProps }) => (
                <Input {...controlProps} {...field} autoComplete="off" className="max-md:h-11 max-md:text-base md:max-w-48" />
              )}
            />
          )}
          {locked ? (
            <LockedValue label="Sentido" value={DIRECTION_LABELS[ticket.direction]} />
          ) : (
            <DirectionField control={form.control} />
          )}
        </section>
        <section aria-labelledby="secao-pesagens" className="flex flex-col gap-4">
          <SectionTitle id="secao-pesagens">Pesagens</SectionTitle>
          {weighingLocked.length > 0 ? <LockedNote fields={weighingLocked} /> : null}
          <div className="grid gap-4 md:grid-cols-2">
            {locked ? (
              <>
                <LockedValue label="Peso bruto" value={formatQuantity(ticket.gross_weight_kg, "kg", { base: "kg" })} />
                <LockedValue label="Tara" value={formatQuantity(ticket.tare_weight_kg, "kg", { base: "kg" })} />
              </>
            ) : (
              <>
                {(["gross_weight_kg", "tare_weight_kg"] as const).map((name) => (
                  <FormField
                    key={name}
                    control={form.control}
                    name={name}
                    label={name === "gross_weight_kg" ? "Peso bruto" : "Tara"}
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
                        className="max-md:h-11 max-md:text-base"
                      />
                    )}
                  />
                ))}
              </>
            )}
          </div>
          <WeightsLine ticket={ticket} form={form} />
          {isManual ? <ManualDiscounts form={form} locked={locked} /> : null}
          <div className="grid gap-4 md:grid-cols-2">
            <DateTimeField form={form} which="first" locked={false} ticket={ticket} />
            <DateTimeField form={form} which="second" locked={locked} ticket={ticket} />
          </div>
        </section>
        <section aria-labelledby="secao-placas" className="flex flex-col gap-4">
          <SectionTitle id="secao-placas">Placas</SectionTitle>
          <FormField
            control={form.control}
            name="tractor_plate"
            label="Placa do cavalo"
            optional={!isManual || !ticket.tractor_plate}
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
          <TrailerPlates
            fields={plates.fields}
            max={isManual ? MANUAL_MAX_TRAILER_PLATES : undefined}
            onAdd={() => {
              focusPlate.current = plates.fields.length;
              plates.append({ value: "" });
            }}
            onRemove={(index) => {
              focusPlate.current = index - 1;
              plates.remove(index);
            }}
          />
        </section>
        <FieldSet className="min-w-0 gap-4">
          <FieldLegend className="mb-0">
            <SectionTitle>Produto e participantes</SectionTitle>
          </FieldLegend>
          {codesLocked.length > 0 ? <LockedNote fields={codesLocked} /> : null}
          {isManual ? (
            <>
              <ManualRecordField form={form} name="product" label="Produto" placeholder="Escolha o produto" locked={locked} />
              {ROLE_FIELDS.map((role) => (
                <ManualRecordField
                  key={role}
                  form={form}
                  name={role}
                  label={PARTNER_TYPE_LABELS[role]}
                  placeholder={ROLE_PLACEHOLDERS[role]}
                  locked={locked && (role === "producer" || role === "customer")}
                />
              ))}
            </>
          ) : scaleId === null ? null : (
            <>
          <CodeField
            form={form}
            name="product"
            label="Produto"
            kind="product"
            scaleId={scaleId}
            placeholder="Escolha o produto"
            locked={locked}
          />
          {ROLE_FIELDS.map((role) => (
            <CodeField
              key={role}
              form={form}
              name={role}
              label={PARTNER_TYPE_LABELS[role]}
              kind="participant"
              partnerType={role}
              scaleId={scaleId}
              placeholder={ROLE_PLACEHOLDERS[role]}
              locked={locked && (role === "producer" || role === "customer")}
            />
          ))}
            </>
          )}
        </FieldSet>
        {isManual ? null : (
          <>
            {scaleId === null ? null : <DiscountRows form={form} scaleId={scaleId} />}
            <section aria-labelledby="secao-avulsa" className="flex flex-col gap-4">
              <SectionTitle id="secao-avulsa">Pesagem avulsa</SectionTitle>
              {avulsaLocked.length > 0 ? <LockedNote fields={avulsaLocked} /> : null}
              <ThirdPartyField form={form} ticket={ticket} locked={locked} />
            </section>
          </>
        )}
        <section aria-labelledby="secao-confirmar" className="flex flex-col gap-4">
          <SectionTitle id="secao-confirmar">Confirmar a correção</SectionTitle>
          <Summary ticket={ticket} form={form} locked={locked} notice={notice} />
          <ReasonField form={form} />
        </section>
        <CorrectionActions
          relaunchable={relaunchable}
          relaunching={relaunching}
          blocked={top?.kind === "covers_ticket"}
          onCancel={() => router.push(ticketHref(ticket.id))}
          onRelaunch={submitWithRelaunch}
        />
      </Form>
      {weight.dialog}
      <RevertTicketDialog
        ticket={ticket}
        open={reverting}
        onOpenChange={setReverting}
        onRefresh={onRefresh}
      />
    </div>
  );
}

function CorrectionSkeleton() {
  return (
    <div role="status" aria-busy="true" className="flex flex-col gap-6">
      <span className="sr-only">Carregando…</span>
      <Skeleton className="h-24" />
      {Array.from({ length: 4 }, (_, index) => (
        <div key={index} className="flex flex-col gap-2">
          <Skeleton className="h-6 w-40" />
          <Skeleton className="h-10" />
        </div>
      ))}
    </div>
  );
}

function CorrectionDetail({ id }: { id: string }) {
  const canCorrect = useCan("ticket:update");
  const { ticket, timedOut, restart } = useWaitedTicket(id);
  const [seen, setSeen] = useState<{ situation: Situation; locked: boolean } | null>(null);
  const [announcement, setAnnouncement] = useState("");
  const data = ticket.data;

  const situation = data ? situationOf(data) : null;

  if (data && situation !== null && situation !== seen?.situation) {
    const nowLocked = isInStock(data.stock_status);
    if (seen !== null) {
      setAnnouncement(seen.locked && !nowLocked ? UNLOCKED_TEXT : settledText(situation));
    }
    setSeen({ situation, locked: nowLocked });
  }

  const refresh = () => {
    restart();
    void ticket.refetch();
  };

  const status = (
    <p role="status" className="sr-only">
      {announcement}
    </p>
  );

  if (ticket.isPending) {
    return (
      <div className="mx-auto w-full max-w-3xl">
        {status}
        <PageHeader
          title="Corrigir ticket"
          breadcrumb={<PageBreadcrumb trail={[{ label: "Tickets", href: TICKETS_PATH }]} current="Corrigir" />}
        />
        <CorrectionSkeleton />
      </div>
    );
  }
  if (ticket.isLoadingError && isForbidden(ticket.error)) return <ForbiddenState />;
  if (ticket.isLoadingError && isNotFound(ticket.error)) return <NotFoundState listName="tickets" listHref={TICKETS_PATH} />;
  if (!data) {
    return (
      <div className="mx-auto w-full max-w-3xl">
        <PageHeader
          title="Corrigir ticket"
          breadcrumb={<PageBreadcrumb trail={[{ label: "Tickets", href: TICKETS_PATH }]} current="Corrigir" />}
        />
        <ErrorAlert message={errorMessage(ticket.error)} onRetry={() => void ticket.refetch()} />
      </div>
    );
  }

  const title = `Corrigir ticket ${data.scale_code}`;
  const trail = [
    { label: "Tickets", href: TICKETS_PATH },
    { label: `Ticket ${data.scale_code}`, href: ticketHref(data.id) },
  ] as const;

  return (
    <div className="mx-auto flex w-full max-w-3xl flex-col">
      {status}
      <DocumentTitle title={title} />
      <PageHeader
        title={title}
        breadcrumb={<PageBreadcrumb trail={trail} current="Corrigir" />}
        badges={
          <>
            <DirectionBadge direction={data.direction} />
            <SituationBadge ticket={data} />
          </>
        }
      />
      {canCorrect ? (
        <CorrectionForm
          ticket={data}
          timedOut={timedOut && isWaiting(data.stock_status)}
          refreshing={ticket.isFetching}
          onRefresh={refresh}
        />
      ) : (
        <Alert variant="info" role="status">
          <Info aria-hidden="true" />
          <AlertDescription className="flex flex-col items-start gap-3">
            <p>{READ_ONLY_TEXT}</p>
            <Button asChild variant="outline" className="text-foreground">
              <Link href={ticketHref(data.id)}>Voltar ao ticket</Link>
            </Button>
          </AlertDescription>
        </Alert>
      )}
    </div>
  );
}

export function TicketCorrectionPage({ id }: { id: string }) {
  const canRead = useCan("ticket:read");
  return canRead ? <CorrectionDetail id={id} /> : <ForbiddenState />;
}
