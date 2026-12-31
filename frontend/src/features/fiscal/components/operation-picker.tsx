"use client";

import { useId, useState } from "react";
import { Controller, useFormContext, useFormState, useWatch } from "react-hook-form";

import { FieldErrorMessage } from "@/components/shared/form-field";
import { OptionCombobox } from "@/components/shared/option-combobox";
import { WarningNote } from "@/components/shared/warning-note";
import { Button } from "@/components/ui/button";
import { FieldLegend, FieldSet } from "@/components/ui/field";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";
import { Skeleton } from "@/components/ui/skeleton";
import { useActiveCompany, useCan } from "@/lib/account/active-company-context";
import { formatCount } from "@/lib/formatters";
import { hasPermission } from "@/lib/permissions";
import type { InvoiceOperation, InvoicePage } from "@/lib/records/invoices";

import { usePurchaseNotes } from "../api/invoices";
import { RECENT_OPERATIONS, useOperation, useRecentOperations } from "../api/operations";
import {
  OPERATION_LABELS,
  OPERATION_LIST_NAMES,
  OPERATION_READ_PERMISSIONS,
  asInvoiceOperation,
} from "../lib/labels";
import { isNotFound } from "../lib/page-errors";
import type { InvoiceNoteInput } from "../schemas/invoice-attach-schema";

export const PICKER_TEXTS = {
  legend: "A que a nota se refere",
  none: "Sem vínculo",
  recent: `Mostrando as ${RECENT_OPERATIONS} mais recentes. Digite para filtrar.`,
  empty: `Nenhum registro encontrado nas ${RECENT_OPERATIONS} mais recentes.`,
  change: "Trocar",
  searchLabel: "Buscar registro",
} as const;

const PICKER_ORDER: readonly InvoiceOperation[] = ["purchase", "input_purchase", "freight", "sale"];

const PLACEHOLDERS: Readonly<Record<InvoiceOperation, string>> = {
  purchase: "Escolha a compra",
  input_purchase: "Escolha a compra de insumos",
  freight: "Escolha o frete",
  sale: "Escolha a venda",
};

const ATTACH_THERE: Readonly<Record<InvoiceOperation, string>> = {
  purchase: " Abra a compra e anexe a nota por lá.",
  input_purchase: " Abra a compra e anexe a nota por lá.",
  freight: " Abra o frete e anexe a nota por lá.",
  sale: " Abra a venda e anexe a nota por lá.",
};

const NOT_FOUND: Readonly<Record<InvoiceOperation, string>> = {
  purchase: "Não encontramos esta compra nesta companhia.",
  input_purchase: "Não encontramos esta compra nesta companhia.",
  freight: "Não encontramos este frete nesta companhia.",
  sale: "Não encontramos esta venda nesta companhia.",
};

const NONE_VALUE = "__sem_vinculo__";
const LISTED_NOTES = 3;

export function noPermissionText(operation: InvoiceOperation): string {
  return `Você não tem permissão para ver ${OPERATION_LIST_NAMES[operation]}.`;
}

function recordCount(count: number): string {
  return count === 1 ? "1 registro" : `${count} registros`;
}

function purchaseNotesText({ data, meta }: InvoicePage): string | null {
  if (meta.total === 0) return null;
  const numbers = new Intl.ListFormat("pt-BR", { type: "conjunction" }).format(data.map((note) => note.number));
  const notes =
    meta.total === 1
      ? `a nota ${numbers}`
      : meta.total > LISTED_NOTES
        ? `${formatCount(meta.total)} notas`
        : `as notas ${numbers}`;
  return `Esta compra já tem ${notes}. Se esta é de outra carga, pode ligar também.`;
}

function PurchaseNotes({ purchaseId }: { purchaseId: string | null }) {
  const { isSubmitting, isSubmitSuccessful } = useFormState<InvoiceNoteInput>();
  const { data } = usePurchaseNotes(purchaseId, { enabled: !isSubmitting && !isSubmitSuccessful });
  const text = data ? purchaseNotesText(data) : null;
  return (
    <div role="status" className={text ? undefined : "sr-only"}>
      {text ? <WarningNote>{text}</WarningNote> : null}
    </div>
  );
}

export function OperationPicker({ preset, linkedId }: { preset?: boolean; linkedId?: string | null }) {
  const legendId = useId();
  const errorId = useId();
  const deniedId = useId();
  const comboId = useId();
  const membership = useActiveCompany()?.membership;
  const { control, setValue } = useFormContext<InvoiceNoteInput>();
  const [kindValue, id] = useWatch({ control, name: ["operation", "operation_id"] });
  const { errors } = useFormState({ control, name: "operation_id" });
  const kind = asInvoiceOperation(kindValue);
  const [denied, setDenied] = useState<InvoiceOperation | null>(null);
  const [showPicker, setShowPicker] = useState(!preset);
  const canReadKind = useCan(OPERATION_READ_PERMISSIONS[kind ?? "sale"]);
  const recent = useRecentOperations(kind, { enabled: canReadKind && showPicker });
  const listed = (recent.data ?? []).find((option) => option.id === id);
  const chosen = useOperation(kind, id, { enabled: !showPicker || (recent.isSuccess && !listed) });
  const message = errors.operation_id?.message;
  const otherNotes = kind === "purchase" ? <PurchaseNotes purchaseId={id === linkedId ? null : id} /> : null;

  if (!showPicker && kind && id) {
    const missing = isNotFound(chosen.error);
    return (
      <FieldSet className="gap-2">
        <FieldLegend variant="label">
          {PICKER_TEXTS.legend} <span className="font-normal text-muted-foreground">(opcional)</span>
        </FieldLegend>
        <div className="flex flex-wrap items-center gap-x-3 gap-y-2">
          {chosen.isPending && canReadKind ? (
            <>
              <span className="sr-only">Carregando…</span>
              <Skeleton className="h-5 w-64 max-w-full" />
            </>
          ) : (
            <span>{missing ? NOT_FOUND[kind] : (chosen.data?.summary ?? OPERATION_LABELS[kind])}</span>
          )}
          <Button
            type="button"
            variant="link"
            className="h-auto px-0 max-md:min-h-11"
            onClick={() => {
              if (missing) setValue("operation_id", null, { shouldDirty: true });
              setShowPicker(true);
            }}
          >
            {PICKER_TEXTS.change}
          </Button>
        </div>
        {otherNotes}
      </FieldSet>
    );
  }

  const chooseKind = (value: string) => {
    const next = asInvoiceOperation(value);
    const allowed = next !== null && hasPermission(membership, OPERATION_READ_PERMISSIONS[next]);
    setValue("operation_id", null, { shouldDirty: true });
    setValue("operation", allowed ? next : null, { shouldDirty: true });
    setDenied(next && !allowed ? next : null);
  };

  const options = (recent.data ?? []).map((option) => ({
    value: option.id,
    label: option.label,
    description: option.description,
  }));
  const selectedLabel = listed?.label ?? chosen.data?.label ?? null;

  return (
    <FieldSet className="gap-2" data-invalid={message ? true : undefined}>
      <FieldLegend id={legendId} variant="label">
        {PICKER_TEXTS.legend} <span className="font-normal text-muted-foreground">(opcional)</span>
      </FieldLegend>
      <div className="grid gap-3 md:grid-cols-[14rem_1fr]">
        <Controller
          control={control}
          name="operation"
          render={({ field }) => (
            <Select value={kind ?? NONE_VALUE} onValueChange={chooseKind}>
              <SelectTrigger
                ref={field.ref}
                aria-labelledby={legendId}
                aria-describedby={denied ? deniedId : undefined}
                className="w-full max-md:h-11"
              >
                <SelectValue>{kind ? OPERATION_LABELS[kind] : PICKER_TEXTS.none}</SelectValue>
              </SelectTrigger>
              <SelectContent position="popper" align="start">
                <SelectItem value={NONE_VALUE}>{PICKER_TEXTS.none}</SelectItem>
                {PICKER_ORDER.map((operation) => (
                  <SelectItem key={operation} value={operation}>
                    {OPERATION_LABELS[operation]}
                  </SelectItem>
                ))}
              </SelectContent>
            </Select>
          )}
        />
        {kind ? (
          <div className="flex flex-col gap-1">
            <label htmlFor={comboId} className="sr-only">
              {OPERATION_LABELS[kind]}
            </label>
            <Controller
              control={control}
              name="operation_id"
              render={({ field }) => (
            <OptionCombobox
              id={comboId}
              ref={field.ref}
              value={field.value}
              onChange={(value) => field.onChange(value)}
              onBlur={field.onBlur}
              options={options}
              selectedLabel={selectedLabel}
              selectedLoading={id !== null && !listed && (recent.isPending || chosen.isFetching)}
              placeholder={PLACEHOLDERS[kind]}
              label={OPERATION_LABELS[kind]}
              searchLabel={PICKER_TEXTS.searchLabel}
              emptyText={`${PICKER_TEXTS.empty}${ATTACH_THERE[kind]}`}
              countText={recordCount}
              isLoading={recent.isPending}
              isError={recent.isError}
              onRetry={() => void recent.refetch()}
              aria-invalid={message ? true : undefined}
              footer={PICKER_TEXTS.recent}
              aria-describedby={message ? errorId : undefined}
            />
              )}
            />
          </div>
        ) : null}
      </div>
      {otherNotes}
      {denied ? (
        <p id={deniedId} className="text-sm text-muted-foreground">
          {noPermissionText(denied)}
        </p>
      ) : null}
      {message ? <FieldErrorMessage id={errorId} message={message} /> : null}
    </FieldSet>
  );
}
