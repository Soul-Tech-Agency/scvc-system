"use client";

import { REFUND_SETTLEMENT } from "../shared-accounts/intercompany";
import { zodResolver } from "@hookform/resolvers/zod";
import { useQueryClient } from "@tanstack/react-query";
import { ChevronRight, CircleAlert } from "lucide-react";
import { useEffect, useMemo, useRef, useState, type FormEvent } from "react";
import { useForm, useFormState, useWatch } from "react-hook-form";

import { CANCEL_LABEL } from "@/components/shared/confirm-dialog";
import { DateInput } from "@/components/shared/date-input";
import { Form } from "@/components/shared/form";
import { FieldLabelText, FormField } from "@/components/shared/form-field";
import { MoneyInput } from "@/components/shared/money-input";
import { Money } from "@/components/shared/formatted-values";
import { LabeledValue, LabeledValueList } from "@/components/shared/labeled-value";
import { SubmitButton } from "@/components/shared/submit-button";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Collapsible, CollapsibleContent, CollapsibleTrigger } from "@/components/ui/collapsible";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { useCan } from "@/lib/account/active-company-context";
import { isApiError } from "@/lib/api/api-error";
import { formatCalendarDate, formatMoney } from "@/lib/formatters";
import type { ApiErrorOptions } from "@/lib/form-errors";
import { notify } from "@/lib/notify";
import { useInitialFocus } from "@/lib/use-initial-focus";
import { useReturnFocus } from "@/lib/use-return-focus";

import { useSavedAccountState, type SavedAccountState } from "../api/accounts";
import { useCards, type Card } from "../api/cards";
import type { UpdateSettlementBody } from "../api/correction-contract";
import { cardKeys } from "../api/keys";
import { titleQueryOptions } from "../api/titles";
import { useUpdateSettlement } from "../api/settlements";
import type { TitleDetail } from "../api/titles";
import { ACCOUNTS_NO_PERMISSION, REMOVED_ACCOUNT_LABEL, TITLE_KIND_TEXTS, payeeLabel } from "../lib/labels";
import { isNotFound } from "../lib/page-errors";
import {
  settlementFormSchema,
  settlementNet,
  type SettlementFormInput,
  type SettlementFormValues,
} from "../schemas/settlement-schema";
import { BlocksSkeleton, InfoNotice, RefreshAlert } from "./detail-parts";
import { AccountSelect } from "./account-select";
import { DIRECTION_TEXTS, NetLine, SETTLEMENT_TEXTS, kindOf } from "./settlement-dialog";

export type EditableSettlement = TitleDetail["settlements"][number];

export const SETTLEMENT_EDIT_TEXTS = {
  edit: "Editar",
  submit: "Salvar",
  pending: "Salvando…",
  done: "Baixa corrigida.",
  gone: SETTLEMENT_TEXTS.gone,
  notHere: "Essa baixa não está nesta conta.",
  conflict: SETTLEMENT_TEXTS.conflict,
  receiptsStay: "Os comprovantes continuam ligados a esta baixa.",
  close: "Fechar",
  limit: (limit: number) => `Esta baixa pode ir até ${formatMoney(limit)}.`,
  missing: (missing: number) => `Falta ${formatMoney(missing)} nesta parcela depois da correção.`,
};

const API_ERRORS: ApiErrorOptions<SettlementFormInput> = {
  codes: {
    settlement_exceeds_installment: "amount",
    settlement_is_offset: "none",
    installment_marked_for_reimbursement: "alert",
    card_account_changed: "account",
    conflict: "none",
    not_found: "none",
    forbidden: "alert",
    network: "alert",
  },
  fields: {
    amount: "amount",
    settled_on: "date",
    interest: "interest",
    discount: "discount",
    account_id: "account",
    card_id: "account",
  },
};

const REMOVED_API_ERRORS: ApiErrorOptions<SettlementFormInput> = {
  codes: API_ERRORS.codes,
  fields: { settled_on: "date", interest: "interest", discount: "discount" },
};

export function settlementEditTitle(settlement: Pick<EditableSettlement, "settled_on">): string {
  return `Editar a baixa de ${formatCalendarDate(settlement.settled_on)}`;
}

export function settlementActionName(
  verb: string,
  settlement: Pick<EditableSettlement, "id" | "settled_on" | "installment_number">,
  all: readonly Pick<EditableSettlement, "id" | "settled_on">[],
): string {
  const base = `${verb} de ${formatCalendarDate(settlement.settled_on)}`;
  const sameDate = all.some((other) => other.id !== settlement.id && other.settled_on === settlement.settled_on);
  return sameDate ? `${base}, parcela ${settlement.installment_number}` : base;
}

export function canEditSettlement(
  settlement: Pick<EditableSettlement, "kind" | "offset" | "card"> & { offset_purpose?: string | null },
): boolean {
  return settlement.offset_purpose !== REFUND_SETTLEMENT && settlement.card?.kind !== "credit" && settlement.kind !== "offset" && settlement.kind !== "intercompany" && settlement.offset === null;
}


function removedSubject(name: string | null): string {
  return name ? `A conta ${name}` : "A conta";
}

export function removedAccountMessage(name: string | null): string {
  return `${removedSubject(name)} foi removida. Para mudar o valor ou a conta, restaure a conta antes.`;
}

export function removedAccountNotice(name: string | null): string {
  return `${removedSubject(name)} foi removida. Você pode corrigir a data, e juros e desconto sem mudar o total. Para mudar o valor ou a conta, restaure a conta antes.`;
}

export function removedAccountLabel(name: string | null): string {
  return name ? `${name} (removida)` : REMOVED_ACCOUNT_LABEL;
}

const SAVED_CARD = "__saved-card__";

function savedLine(settlement: EditableSettlement): string {
  const where = settlement.account_name ? `, na conta ${settlement.account_name}` : `, na ${REMOVED_ACCOUNT_LABEL.toLocaleLowerCase("pt-BR")}`;
  return `Hoje: ${formatMoney(settlement.amount)} em ${formatCalendarDate(settlement.settled_on)}${where}`;
}

function savedChoice(settlement: Pick<EditableSettlement, "account_id" | "card">): string | null {
  return settlement.card?.id ?? settlement.account_id;
}

function accountChanges(
  settlement: EditableSettlement,
  choice: string,
  card: Card | null,
  picked: boolean,
): Pick<UpdateSettlementBody, "account_id" | "card_id"> {
  const moves = picked && card !== null && card.bank_account_id !== settlement.account_id;
  if (choice === savedChoice(settlement) && !moves) return {};
  const account = card?.bank_account_id ?? choice;
  const moved = account !== settlement.account_id ? { account_id: account } : {};
  if (card) return { ...moved, card_id: card.id };
  return settlement.card && account === settlement.account_id ? { card_id: null } : moved;
}

export function settlementChanges(
  settlement: EditableSettlement,
  values: SettlementFormValues,
  removed: boolean,
  card: Card | null = null,
  picked = false,
): Omit<UpdateSettlementBody, "version"> {
  const changes: Omit<UpdateSettlementBody, "version"> =
    removed ? {} : accountChanges(settlement, values.account, card, picked);
  if (!removed && values.amount !== settlement.amount) changes.amount = values.amount;
  if (values.interest !== settlement.interest) changes.interest = values.interest;
  if (values.discount !== settlement.discount) changes.discount = values.discount;
  if (values.date !== settlement.settled_on) changes.settled_on = values.date;
  return changes;
}

function defaultsOf(settlement: EditableSettlement): SettlementFormInput {
  return {
    installment: String(settlement.installment_number),
    account: savedChoice(settlement) ?? "",
    amount: settlement.amount,
    date: settlement.settled_on,
    interest: settlement.interest,
    discount: settlement.discount,
  };
}

function stopOuterSubmit(event: FormEvent) {
  event.stopPropagation();
}

function EditForm({
  update,
  removed,
  title: givenTitle,
  companyId,
  settlement: givenSettlement,
  onSaved,
  onGone,
  onCancel,
  onOffset,
}: {
  update: ReturnType<typeof useUpdateSettlement>;
  removed: boolean;
  title: TitleDetail;
  companyId: string | undefined;
  settlement: EditableSettlement;
  onSaved: () => void;
  onGone: () => void;
  onCancel: () => void;
  onOffset: (message: string) => void;
}) {
  const queryClient = useQueryClient();
  const [{ title, settlement }, setRead] = useState({ title: givenTitle, settlement: givenSettlement });
  const kind = kindOf(title);
  const texts = DIRECTION_TEXTS[kind];
  const canReadAccounts = useCan("account:read");
  const cards = useCards({ enabled: canReadAccounts && !removed });
  const cardOf = (choice: string | null | undefined) =>
    (cards.data?.data ?? []).find((card) => card.id === choice) ?? null;
  const withCards = (cards.data?.data ?? []).some((card) => card.credit === null);
  const [picked, setPicked] = useState(false);
  const savedCard = settlement.card;
  const currentCard = cardOf(savedCard?.id);
  const keepsOldAccount =
    !picked && currentCard !== null && currentCard.bank_account_id !== settlement.account_id;
  const installment = title.installments.find((each) => each.number === settlement.installment_number) ?? null;
  const limit = (installment?.open ?? 0) + settlement.amount;
  const removedName = settlement.account_name;
  const removedMessage = removedAccountMessage(removedName);
  const schema = useMemo(
    () =>
      settlementFormSchema({
        owedOf: (number) => (number === settlement.installment_number ? limit : null),
        direction: texts.direction,
        fixedNet: removed ? { net: settlement.net, message: removedMessage } : null,
        withCards,
      }),
    [limit, settlement.installment_number, settlement.net, texts.direction, removed, removedMessage, withCards],
  );
  const form = useForm<SettlementFormInput, unknown, SettlementFormValues>({
    resolver: zodResolver(schema),
    mode: "onTouched",
    defaultValues: defaultsOf(settlement),
  });
  const values = useWatch({ control: form.control });
  const { errors, isSubmitting } = useFormState({ control: form.control });
  const [conflict, setConflict] = useState(false);
  const conflictRef = useRef<HTMLDivElement>(null);
  const [extrasOpen, setExtrasOpen] = useState(settlement.interest > 0 || settlement.discount > 0);
  const [accountName, setAccountName] = useState<string | null>(settlement.account_name);
  const amount = typeof values.amount === "number" ? values.amount : null;
  const interest = typeof values.interest === "number" ? values.interest : 0;
  const discount = typeof values.discount === "number" ? values.discount : 0;
  const net = settlementNet(amount ?? 0, interest, discount);
  const showExtras = extrasOpen || Boolean(errors.interest) || Boolean(errors.discount);
  const missing = amount !== null && amount > 0 && amount < limit ? limit - amount : null;
  const hasReceipts = (settlement.documents_count ?? 0) > 0;
  const apiAlert = Boolean(errors.root?.api);

  useInitialFocus(true, () => form.setFocus(removed ? "date" : "amount"));

  useEffect(() => {
    if (conflict) conflictRef.current?.focus();
  }, [conflict]);

  const stillSaved = async (): Promise<boolean> => {
    try {
      const fresh = await queryClient.fetchQuery({ ...titleQueryOptions(title.id, companyId), staleTime: 0 });
      return fresh.settlements.some((each) => each.id === settlement.id);
    } catch {
      return false;
    }
  };

  const refresh = async () => {
    setConflict(false);
    let fresh: TitleDetail;
    try {
      fresh = await queryClient.fetchQuery({ ...titleQueryOptions(title.id, companyId), staleTime: 0 });
    } catch {
      onGone();
      return;
    }
    const saved = fresh.settlements.find((each) => each.id === settlement.id);
    if (!saved) {
      onGone();
      return;
    }
    setRead({ title: fresh, settlement: saved });
    form.reset(defaultsOf(saved), { keepFieldsRef: true });
    setPicked(false);
    setAccountName(saved.account_name);
    setExtrasOpen(saved.interest > 0 || saved.discount > 0);
    form.setFocus(removed ? "date" : "amount");
  };

  const onSubmit = async (valid: SettlementFormValues) => {
    setConflict(false);
    const changes = settlementChanges(settlement, valid, removed, cardOf(valid.account), picked);
    if (Object.keys(changes).length === 0) {
      onCancel();
      return;
    }
    try {
      await update.mutateAsync({ id: settlement.id, body: { ...changes, version: title.version } });
    } catch (error) {
      if (isApiError(error)) {
        if (error.code === "conflict") setConflict(true);
        if (error.code === "settlement_exceeds_installment") {
          void queryClient.invalidateQueries({ queryKey: titleQueryOptions(title.id).queryKey });
        }
        if (error.code === "settlement_is_offset") onOffset(error.message);
        if (error.code === "card_account_changed") {
          form.setValue("account", null);
          void queryClient.invalidateQueries({ queryKey: cardKeys.all });
        }
        if (isNotFound(error)) {
          if ((changes.account_id !== undefined || changes.card_id) && (await stillSaved())) {
            form.setError("account", { type: error.code, message: error.message }, { shouldFocus: true });
          } else {
            onGone();
          }
        }
      }
      throw error;
    }
    notify.success(SETTLEMENT_EDIT_TEXTS.done);
    onSaved();
  };

  return (
    <Form form={form} onSubmit={onSubmit} apiErrors={removed ? REMOVED_API_ERRORS : API_ERRORS} warnOnLeave={false} className="gap-4">
      {conflict ? (
        <RefreshAlert alertRef={conflictRef} message={SETTLEMENT_EDIT_TEXTS.conflict} onRefresh={() => void refresh()} />
      ) : null}
      <InfoNotice messages={canReadAccounts || removed ? [] : [ACCOUNTS_NO_PERMISSION]} />
      <p className="text-sm tabular-nums">{savedLine(settlement)}</p>
      {removed && !apiAlert ? <InfoNotice messages={[removedAccountNotice(removedName)]} /> : null}
      {removed ? (
        <LabeledValueList>
          <LabeledValue label={texts.account} value={removedAccountLabel(removedName)} />
          <LabeledValue label={texts.amount} value={<Money value={settlement.amount} />} />
        </LabeledValueList>
      ) : null}
      {removed ? null : (
      <FormField
        control={form.control}
        name="account"
        label={texts.account}
        render={({ field, controlProps }) => (
          <AccountSelect
            {...controlProps}
            ref={field.ref}
            cards
            savedCard={savedCard && keepsOldAccount ? { ...savedCard, id: SAVED_CARD } : savedCard}
            value={keepsOldAccount && field.value === savedCard?.id ? SAVED_CARD : field.value}
            onChange={(next, account) => {
              setPicked(true);
              setAccountName(
                cardOf(next)?.bank_account_name ??
                  (next === savedChoice(settlement) ? settlement.account_name : (account?.name ?? null)),
              );
              field.onChange(next);
            }}
            onBlur={field.onBlur}
          />
        )}
      />
      )}
      <div className="grid grid-cols-1 gap-4 *:min-w-0 sm:grid-cols-2">
        {removed ? null : (
        <FormField
          control={form.control}
          name="amount"
          label={texts.amount}
          description={
            <>
              <span className="block">{SETTLEMENT_EDIT_TEXTS.limit(limit)}</span>
              {missing !== null ? <span className="block">{SETTLEMENT_EDIT_TEXTS.missing(missing)}</span> : null}
            </>
          }
          render={({ field, controlProps }) => (
            <MoneyInput
              {...controlProps}
              ref={field.ref}
              name={field.name}
              value={field.value}
              onChange={field.onChange}
              onBlur={field.onBlur}
            />
          )}
        />
        )}
        <FormField
          control={form.control}
          name="date"
          label={SETTLEMENT_TEXTS.date}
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
      <Collapsible open={showExtras} onOpenChange={setExtrasOpen} className="flex flex-col gap-1">
        <CollapsibleTrigger asChild>
          <Button
            type="button"
            variant="ghost"
            className="group -ml-2.5 h-auto min-h-11 self-start py-2 text-left whitespace-normal md:min-h-10"
          >
            <ChevronRight
              aria-hidden="true"
              data-icon="inline-start"
              className="transition-transform group-data-[state=open]:rotate-90 motion-reduce:transition-none"
            />
            <span className="min-w-0">
              <FieldLabelText label={SETTLEMENT_TEXTS.extras} optional />
            </span>
          </Button>
        </CollapsibleTrigger>
        <CollapsibleContent className="grid grid-cols-1 gap-4 pt-2 *:min-w-0 sm:grid-cols-2">
          <FormField
            control={form.control}
            name="interest"
            label={SETTLEMENT_TEXTS.interest}
            render={({ field, controlProps }) => (
              <MoneyInput
                {...controlProps}
                aria-required={undefined}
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
            name="discount"
            label={SETTLEMENT_TEXTS.discount}
            render={({ field, controlProps }) => (
              <MoneyInput
                {...controlProps}
                aria-required={undefined}
                ref={field.ref}
                name={field.name}
                value={field.value}
                onChange={field.onChange}
                onBlur={field.onBlur}
              />
            )}
          />
        </CollapsibleContent>
      </Collapsible>
      <NetLine
        label={texts.net}
        accountName={removed ? null : values.account ? accountName : null}
        net={net}
        invalid={removed && net !== settlement.net}
      />
      {hasReceipts ? <p className="text-sm text-muted-foreground">{SETTLEMENT_EDIT_TEXTS.receiptsStay}</p> : null}
      <DialogFooter>
        <Button type="button" variant="outline" onClick={onCancel} disabled={isSubmitting}>
          {CANCEL_LABEL}
        </Button>
        <SubmitButton pendingLabel={SETTLEMENT_EDIT_TEXTS.pending} >
          {SETTLEMENT_EDIT_TEXTS.submit}
        </SubmitButton>
      </DialogFooter>
    </Form>
  );
}

function OffsetRefusal({ message, onClose }: { message: string; onClose: () => void }) {
  return (
    <>
      <Alert variant="destructive" role="alert">
        <CircleAlert aria-hidden="true" />
        <AlertDescription>{message}</AlertDescription>
      </Alert>
      <DialogFooter>
        <Button type="button" onClick={onClose}>
          {SETTLEMENT_EDIT_TEXTS.close}
        </Button>
      </DialogFooter>
    </>
  );
}

export type SettlementEditDialogProps = {
  title: TitleDetail;
  companyId?: string;
  settlement: EditableSettlement | null;
  onOpenChange: (open: boolean) => void;
  onSaved?: () => void;
  onCloseAutoFocus?: (event: Event) => void;
};

export function SettlementEditDialog({
  title,
  companyId,
  settlement,
  onOpenChange,
  onSaved,
  onCloseAutoFocus,
}: SettlementEditDialogProps) {
  const queryClient = useQueryClient();
  const returnFocus = useReturnFocus(onCloseAutoFocus);
  const update = useUpdateSettlement();
  const pending = update.isPending;
  const [offsetMessage, setOffsetMessage] = useState<string | null>(null);
  const [shown, setShown] = useState<EditableSettlement | null>(settlement);
  if (settlement !== null && settlement !== shown) {
    setShown(settlement);
    if (shown === null || shown.id !== settlement.id) setOffsetMessage(null);
  }
  const canReadAccounts = useCan("account:read");
  const readState = useSavedAccountState(shown?.account_id ?? null, { enabled: canReadAccounts });
  const [known, setKnown] = useState<{ id: string; state: SavedAccountState } | null>(null);
  if (settlement === null) {
    if (known !== null) setKnown(null);
  } else if (shown !== null && readState !== "pending" && (known?.id !== shown.id || known.state !== readState)) {
    setKnown({ id: shown.id, state: readState });
  }
  const accountState = readState === "pending" && known !== null && known.id === shown?.id ? known.state : readState;
  const removed = shown !== null && (shown.account_id === null || accountState === "removed");
  const kind = kindOf(title);
  const installment = shown
    ? (title.installments.find((each) => each.number === shown.installment_number) ?? null)
    : null;

  const close = () => onOpenChange(false);

  const gone = () => {
    notify.info(SETTLEMENT_EDIT_TEXTS.gone);
    void queryClient.invalidateQueries({ queryKey: titleQueryOptions(title.id).queryKey });
    close();
  };

  return (
    <Dialog
      open={settlement !== null}
      onOpenChange={(next) => {
        if (pending && !next) return;
        onOpenChange(next);
      }}
    >
      <DialogContent
        className="grid-cols-[minmax(0,1fr)] sm:max-w-lg max-sm:max-h-[calc(100dvh-2rem)] max-sm:overflow-y-auto"
        onOpenAutoFocus={returnFocus.onOpenAutoFocus}
        onCloseAutoFocus={returnFocus.onCloseAutoFocus}
        onSubmit={stopOuterSubmit}
      >
        {shown ? (
          <>
            <DialogHeader>
              <DialogTitle className="wrap-anywhere">{settlementEditTitle(shown)}</DialogTitle>
              <DialogDescription className="flex flex-col wrap-anywhere">
                <span>{`${payeeLabel(title)} · ${title.description} · ${TITLE_KIND_TEXTS[kind].single}`}</span>
                {installment ? (
                  <span>{`Parcela ${installment.number} de ${title.installments.length} · vence ${formatCalendarDate(installment.due_on)}`}</span>
                ) : null}
              </DialogDescription>
            </DialogHeader>
            {offsetMessage ? (
              <OffsetRefusal message={offsetMessage} onClose={close} />
            ) : accountState === "pending" ? (
              <BlocksSkeleton blocks={3} />
            ) : (
              <EditForm
                key={shown.id}
                update={update}
                removed={removed}
                title={title}
                companyId={companyId}
                settlement={shown}
                onSaved={() => {
                  onSaved?.();
                  close();
                }}
                onGone={gone}
                onCancel={close}
                onOffset={setOffsetMessage}
              />
            )}
          </>
        ) : null}
      </DialogContent>
    </Dialog>
  );
}
