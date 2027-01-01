"use client";

import { useQuery } from "@tanstack/react-query";
import { useId, useRef, useState } from "react";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { DateInput } from "@/components/shared/date-input";
import { ErrorAlert } from "@/components/shared/error-state";
import { FieldErrorMessage } from "@/components/shared/form-field";
import { MoneyInput } from "@/components/shared/money-input";
import { RefusedNoteLinks, SALE_INVOICED } from "@/components/shared/settled-title-notice";
import { Checkbox } from "@/components/ui/checkbox";
import { Field, FieldContent, FieldDescription, FieldError, FieldLabel } from "@/components/ui/field";
import { useCan, useIsOwner } from "@/lib/account/active-company-context";
import { isApiError } from "@/lib/api/api-error";
import { DATE_MESSAGES, type NumberFieldValue } from "@/lib/form-schemas";
import { formatMoney } from "@/lib/formatters";
import { notify } from "@/lib/notify";
import { todayInBrasilia } from "@/lib/period";
import { GRAMS_PER_SACA } from "@/lib/units";
import { isCalendarDate } from "@/lib/validators";

import { useBoardPricesInEffectNow } from "../api/board-prices";
import { useRemoveContractLink } from "../api/contract-links";
import {
  contractQueryOptions,
  useCloseContract,
  useRemoveContract,
  useReopenContract,
  useUpdateContract,
  type Contract,
} from "../api/contracts";
import { useRemoveFixation, type Fixation } from "../api/fixations";
import { ADVANCE_TEXTS, CONTRACT_ADVANCES_OFFERED, leftOverText } from "../lib/contract-advances";
import { contractRemovalSteps } from "../lib/contract-removal";
import { contractInSentence, kindOfContract, shortfallSuggestion } from "../lib/contracts";
import { REMOVED_PARTNER_LABEL } from "../lib/labels";
import { isNotFound } from "../lib/page-errors";
import { titleHref } from "../lib/paths";
import { useSettlementAdvice } from "../lib/settlement-advice";
import { PERIOD_CLOSED } from "../period-close/lib/errors";
import { contractChargeSchema } from "../schemas/contract-charge-schema";
import { SackAbbr, sacks } from "./contract-parts";
import { ContractRemovalStepsDialog, type RemovalSection } from "./contract-removal-steps-dialog";
import { TextLink } from "@/components/shared/text-link";

export const CONTRACT_DIALOG_TEXTS = {
  closeText:
    "Ele não recebe mais entregas, fixações nem ligações. O que já foi feito e as ligações continuam no histórico. O dono pode reabrir o contrato depois, com motivo.",
  closeConfirm: "Encerrar contrato",
  closePending: "Encerrando…",
  closed: "Contrato encerrado.",
  brokerDate: "Data de pagamento ao corretor (opcional)",
  brokerDateHint: "A comissão percentual ainda não tem data. Pode deixar em branco e definir depois.",
  removeText:
    "Ele sai da lista de contratos e dos totais. Os dados e as vias assinadas ficam guardados. Dá para trazer de volta em “Situação: Removidos”. As ligações com outros contratos e a troca saem e não voltam. Quem removeu e o motivo aparecem nos avisos.",
  removeReason: "Motivo",
  removeReasonRequired: "Informe o motivo, com pelo menos 10 caracteres.",
  removed: "Contrato removido.",
  removeBroker: "O corretor, as comissões e a conta a pagar dele também saem e não voltam.",
  brokerHistory: "Este contrato não pode ser removido: a comissão é histórico do corretor.",
  ownerReopensMonth: "Reabra o mês em “Fechamento” e tente de novo.",
  askToReopenMonth: "Peça ao dono para reabrir o mês e tente de novo.",
  brokerPaid: "A conta a pagar do corretor já tem pagamento. Estorne a baixa dela antes de remover o contrato.",
  seePayable: "Ver a conta a pagar",
  fixationReason: "Motivo da remoção",
  fixationReasonRequired: "Informe o motivo, com pelo menos 10 caracteres.",
  fixationText: "Ela sai do contrato, e a conta a receber dela também. Esta ação não pode ser desfeita.",
  fixationUsedText:
    "As cargas que ela precificou voltam a aguardar preço, e o que a conta a receber dela tem em aberto é estornado. Com algum valor já recebido, estorne a baixa antes. Se a comissão percentual do corretor já foi paga, o pagamento continua registrado e o sistema não desconta sozinho: se a carga ganhar preço de novo, a comissão pode ser lançada inteira. Acerte a diferença com o corretor. Esta ação não pode ser desfeita.",
  fixationRemoved: "Fixação removida.",
  linkText:
    "Os dois contratos deixam de contar essa quantidade como coberta. Estoque, compras, vendas e contas não mudam. Esta ação não pode ser desfeita.",
  linkRemoved: "Ligação removida.",
};

export function missingValueText(cents: number): string {
  return `Faltam ${formatMoney(cents)}. O contrato fecha sem cobrar essa diferença.`;
}

type ContractTarget = Pick<Contract, "id" | "kind" | "number" | "partner_name"> &
  Partial<
    Pick<
      Contract,
      | "advance_balance"
      | "advances"
      | "brokerage"
      | "missing"
      | "missing_value"
      | "price_per_sack"
      | "product_id"
      | "tolerated"
      | "within_tolerance"
      | "unpriced_delivered"
    >
  >;

export function closeContractTitle(contract: ContractTarget): string {
  return `Encerrar ${contractInSentence(contract)}?`;
}

export function removeContractTitle(contract: ContractTarget): string {
  return `Remover ${contractInSentence(contract)}?`;
}

function RemoveBrokerageHint({ titleId }: { titleId: string | null }) {
  const canSeeTitles = useCan("title:read");
  const advice = useSettlementAdvice();
  return (
    <>
      <span className="block">{advice(CONTRACT_DIALOG_TEXTS.brokerPaid)}</span>
      {canSeeTitles && titleId ? (
        <TextLink href={titleHref(titleId, "payable")} className="mt-1 inline-block">
          {CONTRACT_DIALOG_TEXTS.seePayable}
        </TextLink>
      ) : null}
    </>
  );
}

export function removeFixationTitle(fixation: Pick<Fixation, "quantity" | "price_per_sack">): string {
  return `Remover a fixação de ${sacks(fixation.quantity)} a ${formatMoney(fixation.price_per_sack)} / sc?`;
}

export function removeLinkTitle(partnerName: string | null): string {
  return `Remover a ligação com ${partnerName ?? REMOVED_PARTNER_LABEL}?`;
}

type DialogBase = {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onDone: () => void;
  onGone: () => void;
  onCloseAutoFocus?: (event: Event) => void;
};

export const REOPEN_TEXTS = {
  menu: "Reabrir contrato",
  title: "Reabrir o contrato?",
  text: "O contrato volta a receber entregas, fixações e ligações. A cobrança da diferença feita no encerramento, se ainda não foi paga, fica no histórico como Estornada.",
  confirm: "Reabrir contrato",
  pending: "Reabrindo…",
  reason: "Motivo da reabertura",
  reasonRequired: "Informe o motivo da reabertura, com pelo menos 10 caracteres.",
  done: "Contrato reaberto.",
};

export function ReopenContractDialog({
  target,
  open,
  onOpenChange,
  onCloseAutoFocus,
}: {
  target: Pick<ContractTarget, "id"> | null;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onCloseAutoFocus?: (event: Event) => void;
}) {
  const reopen = useReopenContract();
  return (
    <ConfirmDialog
      open={open && target !== null}
      onOpenChange={onOpenChange}
      title={REOPEN_TEXTS.title}
      description={REOPEN_TEXTS.text}
      confirmLabel={REOPEN_TEXTS.confirm}
      pendingLabel={REOPEN_TEXTS.pending}
      variant="default"
      reason={{ label: REOPEN_TEXTS.reason, required: REOPEN_TEXTS.reasonRequired }}
      codes={["contract_shortfall_paid", "conflict"]}
      onConfirm={async (reason) => {
        if (!target) return;
        await reopen.mutateAsync({ id: target.id, reason });
        notify.success(REOPEN_TEXTS.done);
      }}
      onCloseAutoFocus={onCloseAutoFocus}
    />
  );
}

export const CHARGE_TEXTS = {
  option: "Cobrar a diferença",
  amount: "Valor da diferença",
  dueOn: "Vencimento",
  advances: "Adiantamentos já pagos não são descontados aqui.",
  notCreated: "O contrato já estava encerrado e a cobrança não foi criada. Para cobrar, registre uma conta a receber.",
  boardLoading: "Carregando a lousa…",
  boardFailed: "Não foi possível ler a lousa. Digite o valor.",
};

export function chargeCreatedText(amount: number): string {
  return `Contrato encerrado. Cobrança de ${formatMoney(amount)} criada.`;
}

export function chargeExistsText(amount: number): string {
  return `Contrato encerrado. Já há uma cobrança de ${formatMoney(amount)}.`;
}

type TypedCharge = { on: boolean; amount?: NumberFieldValue; dueOn: string };

function newCharge(): TypedCharge {
  return { on: false, dueOn: todayInBrasilia() };
}

function ShortfallCharge({
  producer,
  account,
  amount,
  amountProblem,
  dueProblem,
  typed,
  onChange,
}: {
  producer: string;
  account: string | null;
  amount: NumberFieldValue;
  amountProblem: string | undefined;
  dueProblem: string | undefined;
  typed: TypedCharge;
  onChange: (typed: TypedCharge) => void;
}) {
  const id = useId();
  const amountInvalid = Boolean(amountProblem) && typed.amount !== undefined;
  const dueInvalid = Boolean(dueProblem) && (typed.dueOn === "" || typed.dueOn.length >= 10);
  return (
    <div className="flex flex-col gap-4">
      <Field orientation="horizontal" className="min-h-11">
        <Checkbox
          id={`${id}-on`}
          checked={typed.on}
          aria-describedby={`${id}-creates`}
          onCheckedChange={(next) => onChange({ ...typed, on: next === true })}
        />
        <FieldContent>
          <FieldLabel htmlFor={`${id}-on`}>{CHARGE_TEXTS.option}</FieldLabel>
          <FieldDescription id={`${id}-creates`} className="wrap-anywhere">
            {`Cria uma conta a receber de ${producer}.`}
          </FieldDescription>
        </FieldContent>
      </Field>
      {typed.on ? (
        <>
          <Field data-invalid={amountInvalid || undefined}>
            <FieldLabel htmlFor={`${id}-amount`}>{CHARGE_TEXTS.amount}</FieldLabel>
            <MoneyInput
              id={`${id}-amount`}
              value={amount}
              aria-required
              aria-invalid={amountInvalid || undefined}
              aria-describedby={
                [account ? `${id}-account` : null, amountProblem ? `${id}-amount-problem` : null].filter(Boolean).join(" ") ||
                undefined
              }
              onChange={(next) => onChange({ ...typed, amount: next })}
            />
            {account ? (
              <FieldDescription id={`${id}-account`} className="tabular-nums">
                <SackAbbr text={account} />
              </FieldDescription>
            ) : null}
            {amountProblem && !amountInvalid ? (
              <FieldDescription id={`${id}-amount-problem`}>{amountProblem}</FieldDescription>
            ) : null}
            {amountProblem && amountInvalid ? (
              <FieldErrorMessage id={`${id}-amount-problem`} message={amountProblem} />
            ) : null}
          </Field>
          <Field data-invalid={dueInvalid || undefined}>
            <FieldLabel htmlFor={`${id}-due`}>{CHARGE_TEXTS.dueOn}</FieldLabel>
            <DateInput
              id={`${id}-due`}
              value={typed.dueOn}
              aria-required
              aria-invalid={dueInvalid || undefined}
              aria-describedby={dueInvalid ? `${id}-due-problem` : undefined}
              onChange={(next) => onChange({ ...typed, dueOn: next })}
              className="sm:max-w-60"
            />
            {dueInvalid ? <FieldErrorMessage id={`${id}-due-problem`} message={dueProblem} /> : null}
          </Field>
          <p className="text-sm text-muted-foreground">{CHARGE_TEXTS.advances}</p>
        </>
      ) : null}
    </div>
  );
}

export function CloseContractDialog({
  target,
  open,
  onOpenChange,
  onDone,
  onGone,
  onCloseAutoFocus,
}: DialogBase & { target: ContractTarget | null }) {
  const close = useCloseContract();
  const latest = useQuery({
    ...contractQueryOptions(target?.id ?? ""),
    enabled: open && target !== null,
    staleTime: 0,
    retry: false,
  });
  const now = latest.data ?? target;
  const tolerated = Boolean(now?.tolerated || now?.within_tolerance);
  const missing = sacks(tolerated ? 0 : ((latest.data ?? target)?.missing ?? 0));
  const missingValue = tolerated ? 0 : ((latest.data ?? target)?.missing_value ?? 0);
  const canReadTitles = useCan("title:read");
  const leftOver = now?.advances?.balance ?? now?.advance_balance ?? 0;
  const advanceNotRead =
    canReadTitles && (CONTRACT_ADVANCES_OFFERED || leftOver > 0) && latest.isError && !isNotFound(latest.error);
  const brokerage = (latest.data ?? target)?.brokerage;
  const asksDate = brokerage?.rate.kind === "percentage" && !brokerage.due_on;
  const update = useUpdateContract(target?.id ?? "");
  const dateId = useId();
  const [typedDate, setTypedDate] = useState({ contract: "", value: "" });
  const dueOn = open && typedDate.contract === target?.id ? typedDate.value.trim() : "";
  const invalidDate = asksDate && dueOn !== "" && !isCalendarDate(dueOn);
  const unpriced = now?.unpriced_delivered ?? 0;
  const canCharge = useCan("title:create");
  const canSeeBoardPrice = useCan("board_price:read");
  const offersCharge = canCharge && now !== null && kindOfContract(now.kind) === "purchase" && missing !== sacks(0);
  const board = useBoardPricesInEffectNow({ enabled: open && offersCharge && canSeeBoardPrice });
  const boardPrice = board.data?.data.find((entry) => entry.product_id === now?.product_id)?.price_per_sack;
  const boardProblem = board.isLoading ? CHARGE_TEXTS.boardLoading : board.isError ? CHARGE_TEXTS.boardFailed : null;
  const suggestion = shortfallSuggestion(now?.missing ?? 0, now?.price_per_sack, boardPrice);
  const [typedCharge, setTypedCharge] = useState(newCharge);
  const [wasOpen, setWasOpen] = useState(open);
  if (open !== wasOpen) {
    setWasOpen(open);
    if (open) setTypedCharge(newCharge());
  }
  const amount = typedCharge.amount === undefined ? suggestion : typedCharge.amount;
  const charge = contractChargeSchema.safeParse({ amount, due_on: typedCharge.dueOn });
  const chargeProblem = (field: string) => charge.error?.issues.find((issue) => issue.path[0] === field)?.message;
  const charging = offersCharge && typedCharge.on;
  return (
    <ConfirmDialog
      open={open && target !== null}
      onOpenChange={onOpenChange}
      title={target ? closeContractTitle(target) : ""}
      description={
        <>
          {missing !== sacks(0) ? (
            <span className="mb-2 block font-medium text-foreground tabular-nums">
              <SackAbbr text={`${missing === sacks(GRAMS_PER_SACA) ? "Faltou" : "Faltaram"} ${missing}.`} />
            </span>
          ) : null}
          {missingValue > 0 ? (
            <span className="mb-2 block font-medium text-foreground tabular-nums">{missingValueText(missingValue)}</span>
          ) : null}
          {unpriced > 0 ? (
            <span className="mb-2 block font-medium text-foreground tabular-nums">
              <SackAbbr text={`Ainda há ${sacks(unpriced)} entregues sem preço.`} />
            </span>
          ) : null}
          {leftOver > 0 ? (
            <>
              <span className="mb-2 block font-medium text-foreground tabular-nums">{leftOverText(leftOver)}</span>
              <span className="mb-2 block">{ADVANCE_TEXTS.staysOnContract}</span>
            </>
          ) : null}
          {CONTRACT_DIALOG_TEXTS.closeText}
        </>
      }
      confirmLabel={CONTRACT_DIALOG_TEXTS.closeConfirm}
      pendingLabel={CONTRACT_DIALOG_TEXTS.closePending}
      variant="default"
      confirmDisabled={advanceNotRead || invalidDate || (charging && !charge.success)}
      notice={
        <>
          {advanceNotRead ? (
            <ErrorAlert message={ADVANCE_TEXTS.balanceNotRead} onRetry={() => void latest.refetch()} />
          ) : null}
          {asksDate && target ? (
            <Field data-invalid={(invalidDate && dueOn.length >= 10) || undefined}>
              <FieldLabel htmlFor={dateId}>{CONTRACT_DIALOG_TEXTS.brokerDate}</FieldLabel>
              <DateInput
                id={dateId}
                value={dueOn}
                aria-describedby={`${dateId}-hint`}
                aria-invalid={(invalidDate && dueOn.length >= 10) || undefined}
                onChange={(value) => setTypedDate({ contract: target.id, value })}
                className="sm:max-w-60"
              />
              <FieldDescription id={`${dateId}-hint`}>{CONTRACT_DIALOG_TEXTS.brokerDateHint}</FieldDescription>
              {invalidDate && dueOn.length >= 10 ? <FieldError>{DATE_MESSAGES.invalid}</FieldError> : null}
            </Field>
          ) : null}
          {offersCharge ? (
            <ShortfallCharge
              producer={now.partner_name ?? REMOVED_PARTNER_LABEL}
              account={
                suggestion !== null && boardPrice !== undefined
                  ? `${missing} × (${formatMoney(boardPrice)} da lousa − ${formatMoney(now.price_per_sack ?? 0)} do contrato)`
                  : boardProblem
              }
              amount={amount}
              amountProblem={chargeProblem("amount")}
              dueProblem={chargeProblem("due_on")}
              typed={typedCharge}
              onChange={setTypedCharge}
            />
          ) : null}
        </>
      }
      codes={["conflict", "contract_shortfall_unavailable", "invalid", PERIOD_CLOSED]}
      onConfirm={async () => {
        if (!target) return;
        const sent = charging ? charge.data : undefined;
        let closed: Contract;
        try {
          if (asksDate && dueOn !== "") await update.mutateAsync({ brokerage: { due_on: dueOn } });
          closed = await close.mutateAsync({ id: target.id, charge: sent });
        } catch (error) {
          if (!isNotFound(error)) throw error;
          onGone();
          return;
        }
        const charged = closed.shortfall?.amount;
        if (charged !== undefined) {
          notify.success(charged === sent?.amount ? chargeCreatedText(charged) : chargeExistsText(charged));
        } else if (charging) notify.error(CHARGE_TEXTS.notCreated);
        else notify.success(CONTRACT_DIALOG_TEXTS.closed);
        onDone();
      }}
      onCloseAutoFocus={onCloseAutoFocus}
    />
  );
}

export function RemoveContractDialog({
  target,
  open,
  onOpenChange,
  onDone,
  onGone,
  onGoTo,
  onCloseAutoFocus,
}: DialogBase & { target: Contract | null; onGoTo?: (section: RemovalSection) => void }) {
  const remove = useRemoveContract();
  const isOwner = useIsOwner();
  const refused = useRef<string | null>(null);
  const [refusal, setRefusal] = useState<string | null>(null);
  const [stepsOpen, setStepsOpen] = useState(false);
  const [wasOpen, setWasOpen] = useState(false);
  if (open !== wasOpen) {
    setWasOpen(open);
    if (open) {
      setRefusal(null);
      setStepsOpen(target !== null && contractRemovalSteps(target).length > 0);
    }
  }
  return (
    <>
      <ConfirmDialog
        open={open && target !== null && !stepsOpen}
        onOpenChange={onOpenChange}
        title={target ? removeContractTitle(target) : ""}
        description={
          target?.brokerage
            ? `${CONTRACT_DIALOG_TEXTS.removeText} ${CONTRACT_DIALOG_TEXTS.removeBroker}`
            : CONTRACT_DIALOG_TEXTS.removeText
        }
        confirmLabel="Remover"
        pendingLabel="Removendo…"
        reason={{ label: CONTRACT_DIALOG_TEXTS.removeReason, required: CONTRACT_DIALOG_TEXTS.removeReasonRequired }}
        codes={["title_has_settlements", "conflict", PERIOD_CLOSED]}
        codeHints={{
          title_has_settlements: <RemoveBrokerageHint titleId={target?.brokerage?.title_id ?? null} />,
          [PERIOD_CLOSED]: isOwner ? CONTRACT_DIALOG_TEXTS.ownerReopensMonth : CONTRACT_DIALOG_TEXTS.askToReopenMonth,
        }}
        blockingCodes={{ contract_has_commission_history: CONTRACT_DIALOG_TEXTS.brokerHistory }}
        onConfirm={async (reason) => {
          if (!target) return;
          try {
            await remove.mutateAsync({ id: target.id, reason });
          } catch (error) {
            if (isApiError(error) && error.code === "contract_in_use") {
              refused.current = error.message;
              return;
            }
            if (!isNotFound(error)) throw error;
            onGone();
            return;
          }
          notify.success(CONTRACT_DIALOG_TEXTS.removed);
          onDone();
        }}
        onCloseAutoFocus={(event) => {
          if (refused.current === null) {
            onCloseAutoFocus?.(event);
            return;
          }
          setRefusal(refused.current);
          refused.current = null;
          setStepsOpen(true);
        }}
      />
      {target ? (
        <ContractRemovalStepsDialog
          contract={target}
          refusal={refusal}
          open={stepsOpen}
          onClose={() => {
            setStepsOpen(false);
            onOpenChange(false);
          }}
          onGoTo={onGoTo}
          onCloseAutoFocus={onCloseAutoFocus}
        />
      ) : null}
    </>
  );
}

export function RemoveFixationDialog({
  target,
  open,
  onOpenChange,
  onDone,
  onGone,
  onCloseAutoFocus,
}: DialogBase & { target: Fixation | null }) {
  const remove = useRemoveFixation();
  const advice = useSettlementAdvice();
  return (
    <ConfirmDialog
      open={open && target !== null}
      onOpenChange={onOpenChange}
      title={target ? removeFixationTitle(target) : ""}
      description={
        target && target.used_quantity > 0 ? advice(CONTRACT_DIALOG_TEXTS.fixationUsedText) : CONTRACT_DIALOG_TEXTS.fixationText
      }
      confirmLabel="Remover"
      pendingLabel="Removendo…"
      reason={{ label: CONTRACT_DIALOG_TEXTS.fixationReason, required: CONTRACT_DIALOG_TEXTS.fixationReasonRequired }}
      codes={["title_has_settlements", "title_has_offset_history", SALE_INVOICED]}
      codeHints={{ [SALE_INVOICED]: (error) => RefusedNoteLinks({ error }) }}
      onConfirm={async (reason) => {
        if (!target) return;
        try {
          await remove.mutateAsync({ id: target.id, reason });
        } catch (error) {
          if (!isNotFound(error)) throw error;
          onGone();
          return;
        }
        notify.success(CONTRACT_DIALOG_TEXTS.fixationRemoved);
        onDone();
      }}
      onCloseAutoFocus={onCloseAutoFocus}
    />
  );
}

export function RemoveLinkDialog({
  target,
  partnerName,
  open,
  onOpenChange,
  onDone,
  onGone,
  onCloseAutoFocus,
}: DialogBase & { target: { id: string } | null; partnerName: string | null }) {
  const remove = useRemoveContractLink();
  return (
    <ConfirmDialog
      open={open && target !== null}
      onOpenChange={onOpenChange}
      title={target ? removeLinkTitle(partnerName) : ""}
      description={CONTRACT_DIALOG_TEXTS.linkText}
      confirmLabel="Remover"
      pendingLabel="Removendo…"
      onConfirm={async () => {
        if (!target) return;
        try {
          await remove.mutateAsync(target.id);
        } catch (error) {
          if (!isNotFound(error)) throw error;
          onGone();
          return;
        }
        notify.success(CONTRACT_DIALOG_TEXTS.linkRemoved);
        onDone();
      }}
      onCloseAutoFocus={onCloseAutoFocus}
    />
  );
}
