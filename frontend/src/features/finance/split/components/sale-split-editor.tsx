"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { Lock, Plus, RotateCcw, Trash2 } from "lucide-react";
import { useRouter } from "next/navigation";
import { useEffect, useId, useRef, useState, type FormEvent, type KeyboardEvent } from "react";
import { FormProvider, useFieldArray, useForm, useWatch } from "react-hook-form";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { FormActions } from "@/components/shared/form-actions";
import { FormField } from "@/components/shared/form-field";
import { Money } from "@/components/shared/formatted-values";
import { MoneyInput } from "@/components/shared/money-input";
import { TextLink } from "@/components/shared/text-link";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Textarea } from "@/components/ui/textarea";
import { useCan } from "@/lib/account/active-company-context";
import { isApiError } from "@/lib/api/api-error";
import { formatCalendarDate, formatMoney } from "@/lib/formatters";
import { notify } from "@/lib/notify";
import { cn } from "@/lib/utils";

import { titleHref } from "../../lib/paths";
import { valueOf } from "../../lib/grain-value";
import { useSetAllocations } from "../api/split-api";
import type { AllocationSuggestion, SetAllocationsBody, SplitSale } from "../api/types";
import {
  lineDueText,
  lineInfo,
  lineValue,
  linesChanged,
  lockOf,
  saleChanges,
  savedLines,
  ticketNoteOf,
  type SaleLineInfo,
} from "../lib/sale-split";
import {
  MAX_SPLIT_LINES,
  excessTarget,
  fillRest,
  gramsOfValue,
  gramsToKgText,
  kgScText,
  lineRooms,
  moveExcess,
  summaryState,
  type LineQuantity,
} from "../lib/split-lines";
import {
  SPLIT_TEXTS,
  movedStatus,
  nothingToSuggest,
  overContractSentence,
  overContractSentencesOf,
  removedStatus,
} from "../lib/texts";
import { CORRECTION_NOTE_MAX, saleSplitSchema, type SaleSplitInput } from "../schemas/split-schemas";
import { LineFlags, QuantityField } from "./line-parts";
import { NoteCover } from "./note-cover";
import { ToBeFixedBadge } from "../../components/finance-badges";
import { SplitContractSelect } from "./split-contract-select";
import { CompleteContractBadge } from "./split-badges";
import { OverContractDialog } from "./over-contract-dialog";
import { SplitSummary } from "./split-summary";
import { SuggestionBar, type SuggestionState } from "./suggestion-bar";

export const SALE_SPLIT_TEXTS = {
  save: "Salvar divisão",
  saving: "Salvando…",
  saved: "Divisão salva.",
  priced: "Venda precificada.",
  unchanged: "Alterações salvas.",
  nothingChanged: "Nada mudou.",
  changesTitle: "O que muda ao salvar",
  suggestRest: "Sugerir o resto",
  completesOnSave: "Contrato completo ao salvar",
  remainderLabel: "Preço por saca da parte sem contrato (opcional)",
  remainderEmpty: "Sem preço, esta parte não gera conta a receber.",
  remainderWarning: "Parte do ticket está sem contrato e sem preço: a nota só sai com todo o peso precificado.",
  remainderSacas: "Na nota «por sacas», as partes com preço saem sozinhas.",
  reasonTitle: "Motivo da correção",
  reasonHelp: "Fica no histórico da venda, com a divisão de antes e a de depois.",
  overTitle: "Lançar acima do contrato?",
  overConfirm: "Lançar acima do contrato",
  conflict: "Esta venda mudou desde que a página abriu.",
  lockedSettlement: "Esta venda já tem recebimento. Estorne as baixas para mudar a divisão.",
  lockedNote: "Esta parte tem nota fiscal: ela não muda.",
  seeTitle: "Ver a conta",
  lockedHidden: "Linha travada",
  priceByFixations: "Preço pelas fixações do contrato",
  caption: "Contratos desta venda",
};

export function missingText(grams: number): string {
  return `Faltam ${kgScText(grams)}. «Refazer a sugestão» reparte o ticket inteiro de novo.`;
}

export function avulsaText(value: string, date: string): string {
  return `Venda avulsa: ${value}. A conta a receber vence em ${date}.`;
}

type Origin = { contractId: string | null; back: string };

function toForm(lines: readonly LineQuantity[], locked: ReadonlySet<string>): SaleSplitInput["lines"] {
  return lines.map((line) => ({
    contract_id: line.contractId,
    quantity: gramsToKgText(line.grams),
    locked: line.contractId !== null && locked.has(line.contractId),
  }));
}

function quantitiesOf(lines: SaleSplitInput["lines"] | undefined): LineQuantity[] {
  return (lines ?? []).map((line) => ({ contractId: line.contract_id, grams: gramsOfValue(line.quantity) }));
}

const LINE_FIELD = /^(?:allocations|lines)\[(\d+)\]\.(contract_id|quantity)$/;

type TopError = { message: string; refresh?: boolean; footer?: boolean; link?: string | null };

export function SaleSplitEditor({
  sale,
  suggestion,
  suggestionFailed,
  origin,
  onReload,
  onRetrySuggestion,
}: {
  sale: SplitSale;
  suggestion: AllocationSuggestion | null;
  suggestionFailed: boolean;
  origin: Origin;
  onReload: () => void;
  onRetrySuggestion: () => Promise<AllocationSuggestion | null>;
}) {
  const router = useRouter();
  const canSeeTitles = useCan("title:read");
  const save = useSetAllocations(sale.id);
  const summaryId = useId();
  const reasonRef = useRef<HTMLTextAreaElement | null>(null);
  const addRef = useRef<HTMLButtonElement | null>(null);
  const pendingFocus = useRef<string | null>(null);
  const overField = useRef<string | null>(null);
  const focusedOnce = useRef(false);
  const candidates = suggestion?.candidates ?? [];
  const lockedContracts = new Set(
    sale.allocations.filter((allocation) => lockOf(allocation) !== null).map((allocation) => allocation.contract_id),
  );
  const saved = savedLines(sale);
  const fromContract = origin.contractId;
  const ticketNote = ticketNoteOf(sale);

  const initial = (): { lines: LineQuantity[]; state: SuggestionState } => {
    if (fromContract) {
      const lines = [...saved];
      if (!lines.some((line) => line.contractId === fromContract)) {
        const candidate = candidates.find((item) => item.contract_id === fromContract) ?? null;
        const left = Math.max(sale.quantity - lines.reduce((sum, line) => sum + line.grams, 0), 0);
        lines.push({ contractId: fromContract, grams: candidate ? Math.min(left, candidate.remaining) : left });
      }
      return { lines, state: "hidden" };
    }
    if (saved.length > 0) return { lines: saved, state: "hidden" };
    if (suggestionFailed || !suggestion) return { lines: [{ contractId: null, grams: 0 }], state: "failed" };
    if (suggestion.lines.length === 0) return { lines: [{ contractId: null, grams: 0 }], state: "empty" };
    return { lines: suggestion.lines.map((line) => ({ contractId: line.contract_id, grams: line.quantity })), state: "ready" };
  };
  const [start] = useState(initial);
  const [barState, setBarState] = useState<SuggestionState>(start.state);
  const [forceReason, setForceReason] = useState(false);
  const [topError, setTopError] = useState<TopError | null>(null);
  const [overSentences, setOverSentences] = useState<string[] | null>(null);
  const [confirmRedo, setConfirmRedo] = useState(false);
  const fromIndex = fromContract ? start.lines.findIndex((line) => line.contractId === fromContract) : -1;
  const fromNumber = fromIndex >= 0 ? (lineInfo(fromContract, candidates, sale.allocations)?.number ?? "") : "";
  const [status, setStatus] = useState(fromIndex >= 0 ? `Linha do contrato ${fromNumber} pronta.` : "");
  const hasTicketNote = ticketNote !== null;
  const form = useForm<SaleSplitInput>({
    resolver: (values, context, options) =>
      zodResolver(
        saleSplitSchema({
          reasonRequired: () =>
            values.reason_required ||
            (hasTicketNote &&
              (linesChanged(quantitiesOf(values.lines), saved) ||
                (typeof values.remainder_price === "number" ? values.remainder_price : null) !== sale.price_per_sack)),
        }),
      )(values, context, options),
    mode: "onTouched",
    defaultValues: {
      lines: toForm(start.lines, lockedContracts),
      remainder_price: sale.price_per_sack ?? null,
      correction_note: "",
      reason_required: false,
    },
  });
  const { fields, append, remove, replace } = useFieldArray({ control: form.control, name: "lines" });
  const watched = useWatch({ control: form.control, name: "lines" });
  const remainderPrice = useWatch({ control: form.control, name: "remainder_price" });
  const lines = quantitiesOf(watched);
  const allocated = lines.reduce((sum, line) => sum + line.grams, 0);
  const state = summaryState(sale.quantity, allocated);
  const rooms = lineRooms(lines, candidates);
  const priceChanged = (typeof remainderPrice === "number" ? remainderPrice : null) !== sale.price_per_sack;
  const changed = linesChanged(lines, saved) || (state === "under" && priceChanged);
  const reasonShown = forceReason || (ticketNote !== null && changed);
  const changes = saleChanges({ lines, sale, candidates, priceChanged: state === "under" && priceChanged });
  const takenBy = new Map<string, number>();
  lines.forEach((line, index) => {
    if (line.contractId && !takenBy.has(line.contractId)) takenBy.set(line.contractId, index + 1);
  });
  const lockedByEditor = lines.some((line) => line.contractId !== null && lockedContracts.has(line.contractId));

  useEffect(() => {
    if (!focusedOnce.current && fromIndex >= 0) {
      focusedOnce.current = true;
      form.setFocus(`lines.${fromIndex}.quantity`);
      return;
    }
    const target = pendingFocus.current;
    if (!target) return;
    pendingFocus.current = null;
    if (target === "add") addRef.current?.focus();
    else if (target === "reason") reasonRef.current?.focus();
    else form.setFocus(target as `lines.${number}.quantity`);
  });

  const markEdited = () => {
    if (barState === "ready") setBarState("changed");
  };

  const setLines = (next: readonly LineQuantity[], focus: string | null) => {
    replace(toForm(next, lockedContracts));
    pendingFocus.current = focus;
    markEdited();
  };

  const redo = async () => {
    const fresh = await onRetrySuggestion();
    if (!fresh) {
      setBarState("failed");
      return;
    }
    const next = fresh.lines.map((line) => ({ contractId: line.contract_id, grams: line.quantity }));
    replace(toForm(next.length ? next : [{ contractId: null, grams: 0 }], lockedContracts));
    setBarState(next.length ? "ready" : "empty");
  };

  const askRedo = () => {
    if (form.formState.isDirty) setConfirmRedo(true);
    else void redo();
  };

  const body = (confirm: boolean, values: SaleSplitInput): SetAllocationsBody => {
    const note = values.correction_note.trim();
    return {
      version: sale.version,
      allocations: quantitiesOf(values.lines)
        .filter((line): line is { contractId: string; grams: number } => line.contractId !== null)
        .map((line) => ({ contract_id: line.contractId, quantity: line.grams })),
      ...(state === "under" && typeof values.remainder_price === "number"
        ? { remainder_price_per_sack: values.remainder_price }
        : {}),
      ...(confirm ? { confirm_over_contract: true } : {}),
      ...(reasonShown && note ? { correction: { note } } : {}),
    };
  };

  const handleError = (error: unknown) => {
    if (!isApiError(error)) {
      notify.error(error instanceof Error ? error.message : String(error));
      return;
    }
    const match = error.field ? LINE_FIELD.exec(error.field) : null;
    const path = match ? (`lines.${Number(match[1])}.${match[2]}` as `lines.${number}.quantity`) : null;
    switch (error.code) {
      case "allocation_over_contract":
        overField.current = path;
        setOverSentences(overContractSentencesOf(error.details, error.message));
        return;
      case "sale_allocation_locked":
        setTopError({ message: error.message });
        setForceReason(true);
        form.setValue("reason_required", true);
        pendingFocus.current = "reason";
        return;
      case "conflict":
        setTopError({ message: SALE_SPLIT_TEXTS.conflict, refresh: true });
        return;
      case "allocation_exceeds_sale":
        setTopError({ message: error.message, refresh: true });
        return;
      case "sale_invoiced_value_change": {
        const contractId = typeof error.details.contract_id === "string" ? error.details.contract_id : null;
        const part = contractId ? lineInfo(contractId, candidates, sale.allocations) : null;
        setTopError({
          message: part
            ? `A nota da parte do contrato ${part.number} já foi autorizada: essa parte não pode mudar de valor.`
            : error.message,
          footer: true,
        });
        return;
      }
      case "sale_invoiced_terms_change":
        setTopError({ message: error.message, footer: true });
        return;
      case "title_has_settlements": {
        const titleId = typeof error.details.title_id === "string" ? error.details.title_id : null;
        setTopError({ message: error.message, link: titleId });
        if (path) form.setError(path, { type: error.code, message: error.message }, { shouldFocus: true });
        return;
      }
      default:
        if (path) {
          form.setError(path, { type: error.code, message: error.message }, { shouldFocus: true });
          return;
        }
        if (error.status === 422 || error.status === 404 || error.status === 403) setTopError({ message: error.message });
        else notify.error(error.message);
    }
  };

  const send = async (confirm: boolean) => {
    const values = form.getValues();
    setTopError(null);
    try {
      const answer = await save.mutateAsync(body(confirm, values));
      form.reset(values);
      notify.success(answer.status === "priced" && sale.status !== "priced" ? SALE_SPLIT_TEXTS.priced : SALE_SPLIT_TEXTS.saved);
      router.push(origin.back);
    } catch (error) {
      handleError(error);
    }
  };

  const runSubmit = async () => {
    if (!changed) {
      notify.success(SALE_SPLIT_TEXTS.unchanged);
      router.push(origin.back);
      return;
    }
    const over = lines
      .map((line, index) => ({ line, room: rooms[index] }))
      .filter(({ room }) => room.excess > 0)
      .map(({ line, room }) => overContractSentence(lineInfo(line.contractId, candidates, sale.allocations)?.number ?? "", room.excess));
    if (over.length > 0) {
      overField.current = null;
      setOverSentences(over);
      return;
    }
    await send(false);
  };

  const onFormSubmit = (event: FormEvent<HTMLFormElement>) => {
    void form.handleSubmit(runSubmit)(event);
  };

  const onKeyDown = (event: KeyboardEvent<HTMLFormElement>) => {
    if (event.key === "Enter" && (event.ctrlKey || event.metaKey)) {
      event.preventDefault();
      if (state !== "over") event.currentTarget.requestSubmit();
    }
  };

  const removeLine = (index: number) => {
    remove(index);
    setStatus(removedStatus(index + 1));
    pendingFocus.current = index < fields.length - 1 ? `lines.${index}.contract_id` : "add";
    markEdited();
  };

  const onMove = (index: number) => {
    const moved = moveExcess(lines, index, candidates);
    if (!moved) return;
    const target = lineInfo(moved.lines[moved.targetIndex].contractId, candidates, sale.allocations);
    setLines(moved.lines, `lines.${moved.targetIndex}.quantity`);
    setStatus(movedStatus(moved.moved, target?.number ?? ""));
  };

  const suggestRest = () => {
    const next = fillRest(lines.filter((line) => line.contractId !== null || line.grams > 0), candidates, sale.quantity);
    setLines(next, null);
  };

  const disabled = save.isPending || sale.buyer_id === null;
  const unallocated = sale.quantity - allocated;
  const submitDisabled = state === "over";

  return (
    <FormProvider {...form}>
      <form noValidate onSubmit={onFormSubmit} onKeyDown={onKeyDown} className="flex flex-col gap-6">
        {topError && !topError.footer ? (
          <Alert variant="destructive" role="alert">
            <AlertDescription className="flex flex-col items-start gap-2">
              <p>{topError.message}</p>
              {topError.refresh ? (
                <Button type="button" variant="outline" className="text-foreground" onClick={onReload}>
                  {SPLIT_TEXTS.refresh}
                </Button>
              ) : null}
              {topError.link && canSeeTitles ? (
                <TextLink href={titleHref(topError.link, "receivable")}>{SALE_SPLIT_TEXTS.seeTitle}</TextLink>
              ) : null}
            </AlertDescription>
          </Alert>
        ) : null}
        {fromContract ? (
          unallocated > 0 ? (
            <div>
              <Button type="button" variant="outline" size="sm" onClick={suggestRest} disabled={disabled}>
                {SALE_SPLIT_TEXTS.suggestRest}
              </Button>
            </div>
          ) : null
        ) : (
          <SuggestionBar
            state={barState}
            emptyText={nothingToSuggest("sem contrato")}
            lockedReason={lockedByEditor ? SPLIT_TEXTS.redoLocked : null}
            disabled={disabled}
            onRedo={askRedo}
            onRetry={() => void redo()}
          />
        )}
        <fieldset disabled={disabled} className="flex min-w-0 flex-col gap-3">
          <legend className="sr-only">{SALE_SPLIT_TEXTS.caption}</legend>
          <table className="w-full text-sm max-md:block">
            <caption className="sr-only">{SALE_SPLIT_TEXTS.caption}</caption>
            <thead className="max-md:sr-only">
              <tr className="border-b text-left text-muted-foreground">
                <th scope="col" className="w-8 py-2 font-medium">#</th>
                <th scope="col" className="py-2 font-medium">Contrato</th>
                <th scope="col" className="w-44 py-2 font-medium">Quantidade</th>
                <th scope="col" className="py-2 text-right font-medium">Preço</th>
                <th scope="col" className="py-2 text-right font-medium">Valor</th>
                <th scope="col" className="py-2 font-medium">Nota</th>
                <th scope="col" className="w-10 py-2">
                  <span className="sr-only">Remover</span>
                </th>
              </tr>
            </thead>
            <tbody className="max-md:flex max-md:flex-col max-md:gap-3">
              {fields.map((item, index) => {
                const line = lines[index] ?? { contractId: null, grams: 0 };
                const info = lineInfo(line.contractId, candidates, sale.allocations);
                const lock = lockOf(info?.allocation ?? null);
                return (
                  <SaleLineRow
                    key={item.id}
                    index={index}
                    form={form}
                    info={info}
                    lock={lock}
                    soldOn={sale.sold_on}
                    candidates={candidates}
                    takenBy={takenBy}
                    room={rooms[index]}
                    target={excessTarget(lines, index, candidates)}
                    grams={line.grams}
                    canSeeTitles={canSeeTitles}
                    onEdited={markEdited}
                    onRemove={() => removeLine(index)}
                    onMove={() => onMove(index)}
                  />
                );
              })}
            </tbody>
          </table>
          <div className="flex flex-col items-start gap-1">
            <Button
              ref={addRef}
              type="button"
              variant="outline"
              disabled={fields.length >= MAX_SPLIT_LINES}
              onClick={() => {
                append({ contract_id: null, quantity: null, locked: false });
                pendingFocus.current = `lines.${fields.length}.contract_id`;
                markEdited();
              }}
              className="max-md:h-11 max-md:w-full"
            >
              <Plus aria-hidden="true" />
              {SPLIT_TEXTS.addContract}
            </Button>
            {fields.length >= MAX_SPLIT_LINES ? (
              <p className="text-sm text-muted-foreground">{SPLIT_TEXTS.maxSaleLines}</p>
            ) : null}
          </div>
        </fieldset>
        <SplitSummary id={summaryId} ticketGrams={sale.quantity} lineGrams={lines.map((line) => line.grams)} side="sale" />
        {barState === "hidden" && !fromContract ? (
          <div className="flex flex-col items-start gap-2 md:flex-row md:items-center md:justify-between">
            {state === "under" && allocated > 0 ? (
              <p className="text-sm text-muted-foreground">{missingText(unallocated)}</p>
            ) : (
              <span />
            )}
            <div className="flex flex-col items-start gap-1">
              <Button
                type="button"
                variant="outline"
                size="sm"
                disabled={disabled || lockedByEditor}
                aria-describedby={lockedByEditor ? `${summaryId}-redo` : undefined}
                onClick={() => setConfirmRedo(true)}
              >
                <RotateCcw aria-hidden="true" />
                {SPLIT_TEXTS.redo}
              </Button>
              {lockedByEditor ? (
                <p id={`${summaryId}-redo`} className="text-xs text-muted-foreground">
                  {SPLIT_TEXTS.redoLocked}
                </p>
              ) : null}
            </div>
          </div>
        ) : null}
        {state === "under" ? (
          <section aria-labelledby={`${summaryId}-rest`} className="flex flex-col gap-2">
            <h2 id={`${summaryId}-rest`} className="text-base font-semibold">
              {SPLIT_TEXTS.leftOutTitle}
            </h2>
            <FormField
              control={form.control}
              name="remainder_price"
              label={SALE_SPLIT_TEXTS.remainderLabel}
              render={({ field, controlProps }) => (
                <MoneyInput
                  {...controlProps}
                  ref={field.ref}
                  name={field.name}
                  value={field.value}
                  onChange={field.onChange}
                  onBlur={field.onBlur}
                  suffix="por saca"
                  disabled={disabled}
                  className="max-w-56"
                />
              )}
            />
            {typeof remainderPrice === "number" && remainderPrice > 0 ? (
              <>
                <p className="text-sm">
                  {avulsaText(formatMoney(valueOf(unallocated, remainderPrice)), formatCalendarDate(sale.sold_on))}
                </p>
                <NoteCover note={sale.remainder_note} className="text-sm" />
              </>
            ) : (
              <>
                <p className="text-sm text-muted-foreground">{SALE_SPLIT_TEXTS.remainderEmpty}</p>
                <Alert variant="warning">
                  <AlertDescription>
                    {allocated > 0
                      ? `${SALE_SPLIT_TEXTS.remainderWarning} ${SALE_SPLIT_TEXTS.remainderSacas}`
                      : SALE_SPLIT_TEXTS.remainderWarning}
                  </AlertDescription>
                </Alert>
              </>
            )}
          </section>
        ) : null}
        <section aria-labelledby={`${summaryId}-changes`} className="flex flex-col gap-2">
          <h2 id={`${summaryId}-changes`} className="text-base font-semibold">
            {SALE_SPLIT_TEXTS.changesTitle}
          </h2>
          <ul className="list-disc pl-5 text-sm">
            {(changes.length > 0 ? changes : changed ? [] : [SALE_SPLIT_TEXTS.nothingChanged]).map((change) => (
              <li key={change}>{change}</li>
            ))}
          </ul>
        </section>
        {reasonShown ? (
          <section aria-labelledby={`${summaryId}-reason`} className="flex flex-col gap-2">
            <h2 id={`${summaryId}-reason`} className="text-base font-semibold">
              {SALE_SPLIT_TEXTS.reasonTitle}
            </h2>
            <FormField
              control={form.control}
              name="correction_note"
              label={SALE_SPLIT_TEXTS.reasonTitle}
              hideLabel
              description={SALE_SPLIT_TEXTS.reasonHelp}
              render={({ field, controlProps }) => (
                <>
                  <Textarea
                    {...controlProps}
                    {...field}
                    ref={(element) => {
                      field.ref(element);
                      reasonRef.current = element;
                    }}
                    rows={3}
                    maxLength={CORRECTION_NOTE_MAX}
                    disabled={save.isPending}
                  />
                  <p className="text-right text-xs text-muted-foreground tabular-nums">{`${field.value.length}/${CORRECTION_NOTE_MAX}`}</p>
                </>
              )}
            />
          </section>
        ) : null}
        {topError?.footer ? (
          <Alert variant="destructive" role="alert">
            <AlertDescription>{topError.message}</AlertDescription>
          </Alert>
        ) : null}
        <div title={SPLIT_TEXTS.shortcutHint}>
          <FormActions
            submitLabel={SALE_SPLIT_TEXTS.save}
            pendingLabel={SALE_SPLIT_TEXTS.saving}
            onCancel={() => router.push(origin.back)}
            submitDisabled={submitDisabled || sale.buyer_id === null}
            submitDescribedBy={summaryId}
          />
        </div>
        <p role="status" aria-live="polite" className="sr-only">
          {status}
        </p>
      </form>
      <OverContractDialog
        sentences={overSentences}
        title={SALE_SPLIT_TEXTS.overTitle}
        confirmLabel={SALE_SPLIT_TEXTS.overConfirm}
        pending={save.isPending}
        onBack={() => {
          setOverSentences(null);
          const first = rooms.findIndex((room) => room.excess > 0);
          pendingFocus.current = first >= 0 ? `lines.${first}.quantity` : overField.current;
          overField.current = null;
        }}
        onConfirm={async () => {
          setOverSentences(null);
          await send(true);
        }}
      />
      <ConfirmDialog
        open={confirmRedo}
        onOpenChange={setConfirmRedo}
        title={SPLIT_TEXTS.redoTitle}
        description={SPLIT_TEXTS.redoText}
        confirmLabel={SPLIT_TEXTS.redoConfirm}
        variant="default"
        onConfirm={redo}
      />
    </FormProvider>
  );
}

function SaleLineRow({
  index,
  form,
  info,
  lock,
  soldOn,
  candidates,
  takenBy,
  room,
  target,
  grams,
  canSeeTitles,
  onEdited,
  onRemove,
  onMove,
}: {
  index: number;
  form: ReturnType<typeof useForm<SaleSplitInput>>;
  info: SaleLineInfo | null;
  lock: ReturnType<typeof lockOf>;
  soldOn: string;
  candidates: AllocationSuggestion["candidates"];
  takenBy: ReadonlyMap<string, number>;
  room: ReturnType<typeof lineRooms>[number];
  target: ReturnType<typeof excessTarget>;
  grams: number;
  canSeeTitles: boolean;
  onEdited: () => void;
  onRemove: () => void;
  onMove: () => void;
}) {
  const line = index + 1;
  const value = useWatch({ control: form.control, name: `lines.${index}.quantity` });
  const allocation = info?.allocation ?? null;
  const extra =
    info && !info.candidate && allocation
      ? {
          contract_id: info.contractId,
          name: `${allocation.contract_number ?? ""} · ${allocation.contract_partner_name ?? ""}`,
          closed: allocation.contract_status === "closed",
        }
      : null;
  const amount = lineValue(grams, info);
  const due = lineDueText(info, soldOn);
  const cell = "py-2 align-top max-md:py-0";
  return (
    <tr className="border-b max-md:grid max-md:gap-2 max-md:rounded-md max-md:border max-md:p-3">
      <td className={cn(cell, "tabular-nums")}>
        <span className="inline-flex items-center gap-1 max-md:font-medium">
          {lock ? (
            <>
              <Lock aria-hidden="true" className="size-4" />
              <span className="sr-only">{SALE_SPLIT_TEXTS.lockedHidden}</span>
            </>
          ) : null}
          <span className="md:hidden">Contrato </span>
          {line}
        </span>
      </td>
      <td className={cn(cell, "min-w-0 md:pr-3")}>
        <div className="flex flex-col gap-1">
          <FormField
            control={form.control}
            name={`lines.${index}.contract_id`}
            label={`Contrato da linha ${line}`}
            hideLabel
            render={({ field, fieldState, controlProps }) => (
              <SplitContractSelect
                id={controlProps.id}
                ref={field.ref}
                kind="sale"
                label={`Contrato da linha ${line}`}
                value={field.value}
                onChange={(next) => {
                  field.onChange(next);
                  onEdited();
                }}
                candidates={candidates}
                takenBy={takenBy}
                extra={extra}
                disabled={lock !== null}
                invalid={Boolean(fieldState.error)}
                describedBy={controlProps["aria-describedby"]}
              />
            )}
          />
          {info?.candidate?.complete ? (
            <span className="flex">
              <CompleteContractBadge />
            </span>
          ) : null}
          {info ? (
            <LineFlags
              room={room}
              number={info.number}
              line={line}
              target={target}
              completesLabel={SALE_SPLIT_TEXTS.completesOnSave}
              onMove={onMove}
            />
          ) : null}
          {lock === "settlement" ? (
            <p className="text-sm text-muted-foreground">
              {SALE_SPLIT_TEXTS.lockedSettlement}{" "}
              {allocation?.locked?.title_id && canSeeTitles ? (
                <TextLink href={titleHref(allocation.locked.title_id, "receivable")}>{SALE_SPLIT_TEXTS.seeTitle}</TextLink>
              ) : null}
            </p>
          ) : null}
          {lock === "note" ? <p className="text-sm text-muted-foreground">{SALE_SPLIT_TEXTS.lockedNote}</p> : null}
        </div>
      </td>
      <td className={cn(cell, "md:pr-3")} onInput={onEdited}>
        <QuantityField control={form.control} name={`lines.${index}.quantity`} line={line} value={value} readOnly={lock !== null} />
      </td>
      <td className={cn(cell, "tabular-nums md:text-right")}>
        {info?.pricing === "to_be_fixed" ? <ToBeFixedBadge /> : info?.price != null ? <Money value={info.price} per="sc" /> : null}
      </td>
      <td className={cn(cell, "tabular-nums md:text-right")}>
        {info?.pricing === "to_be_fixed" ? (
          <span className="text-muted-foreground">{SALE_SPLIT_TEXTS.priceByFixations}</span>
        ) : amount !== null ? (
          <span className="flex flex-col">
            <Money value={amount} />
            {due ? <span className="text-xs text-muted-foreground">{due}</span> : null}
          </span>
        ) : null}
      </td>
      <td className={cell}>
        <NoteCover note={allocation?.note ?? null} />
      </td>
      <td className={cn(cell, "md:text-right")}>
        {lock ? null : (
          <Button
            type="button"
            variant="ghost"
            size="icon"
            className="max-md:size-11"
            aria-label={`Remover a linha ${line}${info ? ` (${info.number})` : ""}`}
            onClick={onRemove}
          >
            <Trash2 aria-hidden="true" />
          </Button>
        )}
      </td>
    </tr>
  );
}
