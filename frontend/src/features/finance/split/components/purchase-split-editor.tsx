"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { Plus, Trash2 } from "lucide-react";
import { useRouter } from "next/navigation";
import { useEffect, useId, useRef, useState, type FormEvent, type KeyboardEvent } from "react";
import { FormProvider, useFieldArray, useForm, useWatch } from "react-hook-form";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { DateInput } from "@/components/shared/date-input";
import { FormActions } from "@/components/shared/form-actions";
import { FormField } from "@/components/shared/form-field";
import { Money } from "@/components/shared/formatted-values";
import { MoneyInput } from "@/components/shared/money-input";
import { useNegativeBalanceConfirm } from "@/components/shared/negative-balance-confirm";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { useCan } from "@/lib/account/active-company-context";
import { isApiError } from "@/lib/api/api-error";
import { notify } from "@/lib/notify";
import { todayInBrasilia } from "@/lib/period";
import { cn } from "@/lib/utils";

import { BoardPriceSelect } from "../../components/board-price-select";
import { productBoardPricesPath } from "../../lib/paths";
import { useRegisterPurchaseSplit } from "../api/split-api";
import type { PurchaseSplitBody, PurchaseSplitLineBody, PurchaseSplitView, SplitCandidate } from "../api/types";
import { purchaseChanges, purchaseLineValue, type PurchaseLine } from "../lib/purchase-split";
import { contractNumberOf } from "../lib/sale-split";
import {
  MAX_SPLIT_LINES,
  excessTarget,
  gramsOfValue,
  gramsToKgText,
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
import { purchaseSplitSchema, type PurchaseSplitInput } from "../schemas/split-schemas";
import { LineFlags, QuantityField } from "./line-parts";
import { OverContractDialog } from "./over-contract-dialog";
import { AwaitingFixationBadge, CompleteContractBadge } from "./split-badges";
import { SPOT_VALUE, SplitContractSelect } from "./split-contract-select";
import { SplitSummary } from "./split-summary";
import { SuggestionBar, type SuggestionState } from "./suggestion-bar";

export const PURCHASE_SPLIT_TEXTS = {
  date: "Data da compra",
  confirm: "Confirmar compras",
  pending: "Registrando…",
  done: "Compras registradas.",
  changesTitle: "O que muda ao confirmar",
  completesOnConfirm: "Contrato completo ao confirmar",
  toFixLine: "Esta parte entra a fixar: o preço vem na fixação.",
  toFixLots: "O produtor fixa a parte inteira de uma vez. Para fixar em lotes, use o mesmo contrato em mais de uma linha.",
  contractPrice: "Preço do contrato",
  boardPrice: "Lousa usada",
  premium: "Adicional",
  perSack: "por saca",
  overTitle: "Registrar acima do contrato?",
  overConfirm: "Registrar acima do contrato",
  conflict: "Este ticket mudou desde que a página abriu: outra compra foi registrada.",
  nothingSaved: "Nenhuma compra foi registrada.",
  addOne: "Adicione ao menos uma linha com quantidade.",
  caption: "Linhas da divisão da entrega",
};

type TopError = { message: string; refresh?: boolean };

const LINE_FIELD = /^lines\[(\d+)\]\.(contract_id|quantity|spot_price(?:\.board_price_id|\.premium)?)$/;

function toForm(lines: readonly LineQuantity[]): PurchaseSplitInput["lines"] {
  return lines.map((line) => ({
    source: line.contractId,
    quantity: gramsToKgText(line.grams),
    board_price_id: null,
    board_price_price: null,
    premium: null,
  }));
}

function linesOf(values: PurchaseSplitInput["lines"] | undefined): PurchaseLine[] {
  return (values ?? []).map((line) => ({
    contractId: line.source === SPOT_VALUE ? null : line.source,
    spot: line.source === SPOT_VALUE,
    grams: gramsOfValue(line.quantity),
    boardPrice: line.board_price_price,
    premium: typeof line.premium === "number" ? line.premium : null,
  }));
}

function fieldPath(match: RegExpExecArray): `lines.${number}.${"source" | "quantity" | "board_price_id" | "premium"}` {
  const index = Number(match[1]);
  const field = match[2];
  if (field === "quantity") return `lines.${index}.quantity`;
  if (field === "spot_price.premium") return `lines.${index}.premium`;
  if (field.startsWith("spot_price")) return `lines.${index}.board_price_id`;
  return `lines.${index}.source`;
}

export function PurchaseSplitEditor({
  view,
  back,
  onReload,
  onRedo,
}: {
  view: PurchaseSplitView;
  back: string;
  onReload: () => void;
  onRedo: () => Promise<PurchaseSplitView | null>;
}) {
  const router = useRouter();
  const canReadBoard = useCan("board_price:read");
  const register = useRegisterPurchaseSplit();
  const summaryId = useId();
  const addRef = useRef<HTMLButtonElement | null>(null);
  const pendingFocus = useRef<string | null>(null);
  const overField = useRef<string | null>(null);
  const [today] = useState(() => todayInBrasilia());
  const candidates = view.candidates;
  const free = view.in_deposit_quantity;
  const blocked = view.ticket.ticket_alert !== null || free <= 0;
  const suggested = view.suggestion.lines.map((line) => ({ contractId: line.contract_id, grams: line.quantity }));
  const [barState, setBarState] = useState<SuggestionState>(suggested.length > 0 ? "ready" : "empty");
  const [topError, setTopError] = useState<TopError | null>(null);
  const [overSentences, setOverSentences] = useState<string[] | null>(null);
  const [confirmRedo, setConfirmRedo] = useState(false);
  const [status, setStatus] = useState("");
  const negativeBalance = useNegativeBalanceConfirm({
    onBack: () => {
      pendingFocus.current = "lines.0.quantity";
    },
  });

  const form = useForm<PurchaseSplitInput>({
    resolver: zodResolver(purchaseSplitSchema({ today: () => today, spotValue: SPOT_VALUE })),
    mode: "onTouched",
    defaultValues: { purchased_on: today, lines: toForm(suggested) },
  });
  const { fields, append, remove, replace } = useFieldArray({ control: form.control, name: "lines" });
  const watched = useWatch({ control: form.control, name: "lines" });
  const purchasedOn = useWatch({ control: form.control, name: "purchased_on" });
  const lines = linesOf(watched);
  const quantities: LineQuantity[] = lines.map((line) => ({ contractId: line.contractId, grams: line.grams }));
  const total = lines.reduce((sum, line) => sum + line.grams, 0);
  const state = summaryState(free, total);
  const rooms = lineRooms(quantities, candidates);
  const changes = purchaseChanges({ lines, candidates, scaleCode: view.ticket.scale_code, free });

  useEffect(() => {
    const target = pendingFocus.current;
    if (!target) return;
    pendingFocus.current = null;
    if (target === "add") addRef.current?.focus();
    else form.setFocus(target as `lines.${number}.quantity`);
  });

  const markEdited = () => {
    if (barState === "ready") setBarState("changed");
  };

  const redo = async () => {
    const fresh = await onRedo();
    if (!fresh) {
      setBarState("failed");
      return;
    }
    const next = fresh.suggestion.lines.map((line) => ({ contractId: line.contract_id, grams: line.quantity }));
    replace(toForm(next));
    setBarState(next.length > 0 ? "ready" : "empty");
  };

  const candidateOf = (contractId: string | null): SplitCandidate | null =>
    candidates.find((candidate) => candidate.contract_id === contractId) ?? null;

  const body = (confirmOver: boolean, confirmNegative: boolean): PurchaseSplitBody => {
    const values = form.getValues();
    return {
      ticket_id: view.ticket.id,
      purchased_on: values.purchased_on,
      expected_in_deposit: free,
      ...(confirmOver ? { confirm_over_contract: true } : {}),
      ...(confirmNegative ? { confirm_negative_balance: true } : {}),
      lines: values.lines.map((line): PurchaseSplitLineBody => {
        const quantity = gramsOfValue(line.quantity);
        if (line.source === SPOT_VALUE) {
          return {
            spot_price: { board_price_id: line.board_price_id, premium: typeof line.premium === "number" ? line.premium : 0 },
            quantity,
          };
        }
        return { contract_id: line.source ?? "", quantity };
      }),
    };
  };

  const handleError = (error: unknown) => {
    if (!isApiError(error)) {
      notify.error(error instanceof Error ? error.message : String(error));
      return;
    }
    const match = error.field ? LINE_FIELD.exec(error.field) : null;
    if (error.code === "purchase_over_contract") {
      overField.current = match ? fieldPath(match) : null;
      setOverSentences(overContractSentencesOf(error.details, error.message));
      return;
    }
    if (match) {
      form.setError(fieldPath(match), { type: error.code, message: error.message }, { shouldFocus: true });
      if (error.code !== "invalid") setTopError({ message: PURCHASE_SPLIT_TEXTS.nothingSaved });
      return;
    }
    if (error.code === "conflict") {
      setTopError({ message: PURCHASE_SPLIT_TEXTS.conflict, refresh: true });
      return;
    }
    if (error.code === "purchase_split_exceeds_ticket") {
      setTopError({ message: error.message, refresh: true });
      return;
    }
    if (error.status === 422 || error.status === 403 || error.status === 404) setTopError({ message: error.message });
    else notify.error(error.message);
  };

  const send = async (confirmOver: boolean, confirmNegative = false): Promise<void> => {
    setTopError(null);
    try {
      await register.mutateAsync(body(confirmOver, confirmNegative));
    } catch (error) {
      if (isApiError(error) && error.code === "negative_balance_unconfirmed" && !confirmNegative) {
        try {
          await negativeBalance.ask(error, () => register.mutateAsync(body(confirmOver, true)));
        } catch (refusal) {
          if (!(isApiError(refusal) && refusal.code === "negative_balance_unconfirmed")) handleError(refusal);
          return;
        }
      } else {
        handleError(error);
        return;
      }
    }
    form.reset(form.getValues());
    notify.success(PURCHASE_SPLIT_TEXTS.done);
    router.push(back);
  };

  const runSubmit = async () => {
    const over = quantities
      .map((line, index) => ({ line, room: rooms[index] }))
      .filter(({ room }) => room.excess > 0)
      .map(({ line, room }) => {
        const candidate = candidateOf(line.contractId);
        return overContractSentence(candidate ? contractNumberOf(candidate) : "", room.excess);
      });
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

  const submitDisabled = blocked || total === 0 || state === "over" || register.isPending;

  const onKeyDown = (event: KeyboardEvent<HTMLFormElement>) => {
    if (event.key === "Enter" && (event.ctrlKey || event.metaKey)) {
      event.preventDefault();
      if (!submitDisabled) event.currentTarget.requestSubmit();
    }
  };

  const removeLine = (index: number) => {
    remove(index);
    setStatus(removedStatus(index + 1));
    pendingFocus.current = index < fields.length - 1 ? `lines.${index}.source` : "add";
    markEdited();
  };

  const onMove = (index: number) => {
    const moved = moveExcess(quantities, index, candidates);
    if (!moved) return;
    const current = form.getValues("lines");
    const inserted = moved.lines.length > current.length;
    const next = moved.lines.map((line, position) => {
      const row = !inserted
        ? current[position]
        : position < moved.targetIndex
          ? current[position]
          : position === moved.targetIndex
            ? null
            : current[position - 1];
      return {
        source: row?.source ?? line.contractId,
        quantity: gramsToKgText(line.grams),
        board_price_id: row?.board_price_id ?? null,
        board_price_price: row?.board_price_price ?? null,
        premium: row?.premium ?? null,
      };
    });
    replace(next);
    pendingFocus.current = `lines.${moved.targetIndex}.quantity`;
    const target = candidateOf(moved.lines[moved.targetIndex].contractId);
    setStatus(movedStatus(moved.moved, target ? contractNumberOf(target) : ""));
    markEdited();
  };

  return (
    <FormProvider {...form}>
      <form noValidate onSubmit={onFormSubmit} onKeyDown={onKeyDown} className="flex flex-col gap-6">
        {topError ? (
          <Alert variant="destructive" role="alert">
            <AlertDescription className="flex flex-col items-start gap-2">
              <p>{topError.message}</p>
              {topError.refresh ? (
                <Button type="button" variant="outline" className="text-foreground" onClick={onReload}>
                  {SPLIT_TEXTS.refresh}
                </Button>
              ) : null}
            </AlertDescription>
          </Alert>
        ) : null}
        <fieldset disabled={blocked || register.isPending} className="flex min-w-0 flex-col gap-6">
          <FormField
            control={form.control}
            name="purchased_on"
            label={PURCHASE_SPLIT_TEXTS.date}
            className="max-w-56"
            render={({ field, controlProps }) => (
              <DateInput {...controlProps} ref={field.ref} name={field.name} value={field.value} onChange={field.onChange} onBlur={field.onBlur} />
            )}
          />
          <SuggestionBar
            state={barState}
            emptyText={nothingToSuggest("em depósito", true)}
            disabled={blocked}
            onRedo={() => (form.formState.isDirty ? setConfirmRedo(true) : void redo())}
            onRetry={() => void redo()}
          />
          <table className="w-full text-sm max-md:block">
            <caption className="sr-only">{PURCHASE_SPLIT_TEXTS.caption}</caption>
            <thead className="max-md:sr-only">
              <tr className="border-b text-left text-muted-foreground">
                <th scope="col" className="w-8 py-2 font-medium">#</th>
                <th scope="col" className="py-2 font-medium">Contrato</th>
                <th scope="col" className="w-44 py-2 font-medium">Quantidade</th>
                <th scope="col" className="py-2 text-right font-medium">Preço</th>
                <th scope="col" className="py-2 text-right font-medium">Valor</th>
                <th scope="col" className="w-10 py-2">
                  <span className="sr-only">Remover</span>
                </th>
              </tr>
            </thead>
            <tbody className="max-md:flex max-md:flex-col max-md:gap-3">
              {fields.map((item, index) => {
                const line = lines[index] ?? { contractId: null, spot: false, grams: 0, boardPrice: null, premium: null };
                const candidate = candidateOf(line.contractId);
                const value = purchaseLineValue(line, candidate);
                const number = index + 1;
                const toFix = candidate?.pricing === "to_be_fixed";
                const cell = "py-2 align-top max-md:py-0";
                return (
                  <tr key={item.id} className="border-b max-md:grid max-md:gap-2 max-md:rounded-md max-md:border max-md:p-3">
                    <td className={cn(cell, "tabular-nums max-md:font-medium")}>
                      <span className="md:hidden">Linha </span>
                      {number}
                    </td>
                    <td className={cn(cell, "min-w-0 md:pr-3")}>
                      <div className="flex flex-col gap-2">
                        <FormField
                          control={form.control}
                          name={`lines.${index}.source`}
                          label={`Contrato da linha ${number}`}
                          hideLabel
                          render={({ field, fieldState, controlProps }) => (
                            <SplitContractSelect
                              id={controlProps.id}
                              ref={field.ref}
                              kind="purchase"
                              label={`Contrato da linha ${number}`}
                              value={field.value}
                              onChange={(next) => {
                                field.onChange(next);
                                markEdited();
                              }}
                              candidates={candidates}
                              spot={{ allowed: canReadBoard }}
                              invalid={Boolean(fieldState.error)}
                              describedBy={controlProps["aria-describedby"]}
                            />
                          )}
                        />
                        {candidate?.complete ? (
                          <span className="flex">
                            <CompleteContractBadge />
                          </span>
                        ) : null}
                        {candidate ? (
                          <LineFlags
                            room={rooms[index]}
                            number={contractNumberOf(candidate)}
                            line={number}
                            target={excessTarget(quantities, index, candidates)}
                            completesLabel={PURCHASE_SPLIT_TEXTS.completesOnConfirm}
                            onMove={() => onMove(index)}
                          />
                        ) : null}
                        {toFix ? (
                          <div className="flex flex-col gap-1 text-sm">
                            <p>{PURCHASE_SPLIT_TEXTS.toFixLine}</p>
                            <p className="text-muted-foreground">{PURCHASE_SPLIT_TEXTS.toFixLots}</p>
                          </div>
                        ) : null}
                        {line.spot ? (
                          <div className="flex flex-col gap-2 md:flex-row md:items-start">
                            <FormField
                              control={form.control}
                              name={`lines.${index}.board_price_id`}
                              label={PURCHASE_SPLIT_TEXTS.boardPrice}
                              render={({ field, controlProps }) => (
                                <BoardPriceSelect
                                  {...controlProps}
                                  ref={field.ref}
                                  productId={view.ticket.product_id}
                                  productName={view.ticket.product_name}
                                  date={purchasedOn || null}
                                  value={field.value}
                                  postHref={productBoardPricesPath(view.ticket.product_id)}
                                  onChange={(next, entry) => {
                                    field.onChange(next);
                                    form.setValue(`lines.${index}.board_price_price`, entry?.price_per_sack ?? null);
                                  }}
                                  onBlur={field.onBlur}
                                />
                              )}
                            />
                            <FormField
                              control={form.control}
                              name={`lines.${index}.premium`}
                              label={PURCHASE_SPLIT_TEXTS.premium}
                              render={({ field, controlProps }) => (
                                <MoneyInput
                                  {...controlProps}
                                  ref={field.ref}
                                  name={field.name}
                                  value={field.value}
                                  onChange={field.onChange}
                                  onBlur={field.onBlur}
                                  suffix={PURCHASE_SPLIT_TEXTS.perSack}
                                  className="max-w-48"
                                />
                              )}
                            />
                          </div>
                        ) : null}
                      </div>
                    </td>
                    <td className={cn(cell, "md:pr-3")} onInput={markEdited}>
                      <QuantityField control={form.control} name={`lines.${index}.quantity`} line={number} value={watched?.[index]?.quantity} />
                    </td>
                    <td className={cn(cell, "tabular-nums md:text-right")}>
                      {toFix ? (
                        <AwaitingFixationBadge />
                      ) : candidate?.price_per_sack != null ? (
                        <span className="flex flex-col md:items-end">
                          <Money value={candidate.price_per_sack} per="sc" />
                          <span className="text-xs text-muted-foreground">{PURCHASE_SPLIT_TEXTS.contractPrice}</span>
                        </span>
                      ) : line.spot && line.boardPrice !== null && line.premium !== null ? (
                        <Money value={line.boardPrice + line.premium} per="sc" />
                      ) : null}
                    </td>
                    <td className={cn(cell, "tabular-nums md:text-right")}>
                      {value !== null ? <Money value={value} /> : <span aria-hidden="true">—</span>}
                    </td>
                    <td className={cn(cell, "md:text-right")}>
                      <Button
                        type="button"
                        variant="ghost"
                        size="icon"
                        className="max-md:size-11"
                        aria-label={`Remover a linha ${number}${candidate ? ` (${contractNumberOf(candidate)})` : ""}`}
                        onClick={() => removeLine(index)}
                      >
                        <Trash2 aria-hidden="true" />
                      </Button>
                    </td>
                  </tr>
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
                append({ source: null, quantity: null, board_price_id: null, board_price_price: null, premium: null });
                pendingFocus.current = `lines.${fields.length}.source`;
                markEdited();
              }}
              className="max-md:h-11 max-md:w-full"
            >
              <Plus aria-hidden="true" />
              {SPLIT_TEXTS.addPurchaseLine}
            </Button>
            {fields.length >= MAX_SPLIT_LINES ? (
              <p className="text-sm text-muted-foreground">{SPLIT_TEXTS.maxPurchaseLines}</p>
            ) : null}
          </div>
        </fieldset>
        <SplitSummary id={summaryId} ticketGrams={Math.max(free, 0)} lineGrams={lines.map((line) => line.grams)} side="purchase" />
        {total === 0 && !blocked ? <p className="text-sm text-muted-foreground">{PURCHASE_SPLIT_TEXTS.addOne}</p> : null}
        <section aria-labelledby={`${summaryId}-changes`} className="flex flex-col gap-2">
          <h2 id={`${summaryId}-changes`} className="text-base font-semibold">
            {PURCHASE_SPLIT_TEXTS.changesTitle}
          </h2>
          <ul className="list-disc pl-5 text-sm">
            {changes.map((change) => (
              <li key={change}>{change}</li>
            ))}
          </ul>
        </section>
        <div title={SPLIT_TEXTS.shortcutHint}>
          <FormActions
            submitLabel={PURCHASE_SPLIT_TEXTS.confirm}
            pendingLabel={PURCHASE_SPLIT_TEXTS.pending}
            onCancel={() => router.push(back)}
            submitDisabled={submitDisabled}
            submitDescribedBy={summaryId}
          />
        </div>
        <p role="status" aria-live="polite" className="sr-only">
          {status}
        </p>
      </form>
      <OverContractDialog
        sentences={overSentences}
        title={PURCHASE_SPLIT_TEXTS.overTitle}
        confirmLabel={PURCHASE_SPLIT_TEXTS.overConfirm}
        pending={register.isPending}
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
      {negativeBalance.dialog}
    </FormProvider>
  );
}
