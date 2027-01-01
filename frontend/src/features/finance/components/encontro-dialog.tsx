"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useQueryClient } from "@tanstack/react-query";
import { CircleAlert } from "lucide-react";
import { useId, useState } from "react";
import { Controller, useForm, useWatch } from "react-hook-form";

import { CANCEL_LABEL } from "@/components/shared/confirm-dialog";
import { DateInput } from "@/components/shared/date-input";
import { ErrorAlert } from "@/components/shared/error-state";
import { FieldErrorMessage, FormField } from "@/components/shared/form-field";
import { MoneyInput } from "@/components/shared/money-input";
import { PendingButton } from "@/components/shared/pending-button";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { FieldLegend, FieldSet } from "@/components/ui/field";
import { RadioGroup, RadioGroupItem } from "@/components/ui/radio-group";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { Skeleton } from "@/components/ui/skeleton";
import { useIsOwner } from "@/lib/account/active-company-context";
import { errorMessage, isApiError, isHandledByTheShell } from "@/lib/api/api-error";
import {
  LOST_ANSWER_CODE,
  REGISTER_AS_NEW_LABEL,
  isEarlierRecordError,
  isFirstAnswerLost,
} from "@/lib/api/register-key";
import { formatCalendarDate, formatMoney } from "@/lib/formatters";
import { notify } from "@/lib/notify";
import { todayInBrasilia } from "@/lib/period";
import { useReturnFocus } from "@/lib/use-return-focus";

import {
  useEncontroCandidates,
  useRegisterEncontro,
  type EncontroCandidate,
  type RegisterEncontroBody,
} from "../api/encontros";
import { refreshTitleQueries, type TitleDetail } from "../api/titles";
import {
  ENCONTRO_DIALOG_TEXTS as TEXTS,
  ENCONTRO_LABEL,
  ENCONTRO_MESSAGES,
  ENCONTRO_OWNER_REASONS,
} from "../lib/encontro-texts";
import { REMOVED_PARTNER_LABEL, type TitleKind } from "../lib/labels";
import { sameCreditorAs } from "../lib/paid-by-other";
import { shortText } from "../lib/text-limits";
import {
  encontroSchema,
  type EncontroFormInput,
  type EncontroFormValues,
  type EncontroLimits,
} from "../schemas/encontro-schema";
import { NotChargedReasonField } from "./not-charged-reason-field";

const FIELD_OF: Readonly<Record<string, keyof EncontroFormInput>> = {
  amount: "amount",
  settled_on: "date",
  reason: "reason",
  settlement_exceeds_installment: "amount",
  period_closed: "date",
};

type Problem = { message: string; action: "close" | "refresh" | "lost" | "another" | null };

type ReviewSide = { side: TitleKind; description: string; installment: number; open: number };

type Sent = { body: RegisterEncontroBody; sides: readonly ReviewSide[] };

const keyOf = (candidate: EncontroCandidate) => `${candidate.title_id}:${candidate.installment_number}`;

function EncontroForm({
  title,
  kind,
  installmentNumber,
  onInstallment,
  candidates,
  loading,
  emptyText,
  more,
  register,
  onRefresh,
  onClose,
  onDone,
}: {
  title: TitleDetail;
  kind: TitleKind;
  installmentNumber: number;
  onInstallment: (number: number) => void;
  candidates: readonly EncontroCandidate[];
  loading: boolean;
  emptyText: string;
  more: { available: boolean; pending: boolean; load: () => void };
  register: ReturnType<typeof useRegisterEncontro>;
  onRefresh: () => Promise<unknown>;
  onClose: () => void;
  onDone: () => void;
}) {
  const isOwner = useIsOwner();
  const formId = useId();
  const [today] = useState(() => todayInBrasilia());
  const [sent, setSent] = useState<Sent | null>(null);
  const [problem, setProblem] = useState<Problem | null>(null);
  const [answerLost, setAnswerLost] = useState(false);
  const installments = title.installments.filter((installment) => installment.open > 0);
  const locked = (candidate: EncontroCandidate) => candidate.owner_reason !== null && !isOwner;
  const selectable = candidates.filter((candidate) => !locked(candidate));
  const onlyOne = !more.available && selectable.length === 1 ? selectable[0] : null;
  const first = installments.find((each) => each.number === installmentNumber) ?? installments[0];
  const installmentOf = (number: string) => installments.find((each) => String(each.number) === number) ?? first;
  const candidateOf = (key: string) => candidates.find((each) => keyOf(each) === key) ?? null;
  const limitsOf = ({ installment, candidate }: Pick<EncontroFormInput, "installment" | "candidate">): EncontroLimits => {
    const mine = installmentOf(installment);
    const other = candidateOf(candidate);
    return {
      today,
      maxAmount: mine && other ? Math.min(mine.open, other.open_amount) : null,
      floor: other?.earliest_on ?? null,
    };
  };
  const form = useForm<EncontroFormInput, unknown, EncontroFormValues>({
    resolver: zodResolver(encontroSchema(limitsOf)),
    mode: "onTouched",
    defaultValues: {
      installment: first ? String(first.number) : "",
      candidate: onlyOne ? keyOf(onlyOne) : "",
      amount: onlyOne && first ? Math.min(first.open, onlyOne.open_amount) : null,
      date: "",
      reason: "",
    },
  });
  const [installmentValue, candidateValue, reason] = useWatch({
    control: form.control,
    name: ["installment", "candidate", "reason"],
  });
  const { maxAmount, floor } = limitsOf({ installment: installmentValue, candidate: candidateValue });
  const busy = register.isPending;

  const suggestAmount = (installment: string, candidate: string) => {
    const limit = limitsOf({ installment, candidate }).maxAmount;
    if (limit !== null) form.setValue("amount", limit, { shouldDirty: true });
  };

  const fail = (error: unknown) => {
    if (!isApiError(error)) {
      notify.error(errorMessage(error));
      return;
    }
    if (isHandledByTheShell(error)) return;
    const field = FIELD_OF[error.code === "invalid" ? (error.field ?? "") : error.code];
    if (field) {
      setSent(null);
      const message = error.code === "period_closed" ? `${error.message} ${TEXTS.periodClosedHint}` : error.message;
      window.setTimeout(() => form.setError(field, { type: "api", message }, { shouldFocus: true }), 0);
      return;
    }
    if (error.code === LOST_ANSWER_CODE) {
      if (isFirstAnswerLost(error)) setAnswerLost(true);
      setProblem({ message: error.message, action: "lost" });
      return;
    }
    if (isEarlierRecordError(error.code)) {
      setProblem({ message: error.message, action: "another" });
      return;
    }
    if (error.code === "conflict") {
      setProblem({ message: TEXTS.conflict, action: "refresh" });
      return;
    }
    if (error.status === 404) {
      setProblem({ message: TEXTS.gone, action: "close" });
      return;
    }
    setProblem({ message: error.message, action: "close" });
  };

  const otherKind: TitleKind = kind === "payable" ? "receivable" : "payable";

  const check = (values: EncontroFormValues) => {
    const installment = installmentOf(String(values.installment));
    const candidate = candidateOf(values.candidate);
    if (!installment || !candidate) return;
    const own = { title_id: title.id, installment_number: installment.number, version: title.version };
    const theirs = {
      title_id: candidate.title_id,
      installment_number: candidate.installment_number,
      version: candidate.version,
    };
    setProblem(null);
    setSent({
      body: {
        purpose: "encontro",
        payable: kind === "payable" ? own : theirs,
        receivable: kind === "payable" ? theirs : own,
        amount: values.amount,
        settled_on: values.settled_on,
        reason: values.reason,
      },
      sides: [
        { side: kind, description: shortText(title.description), installment: installment.number, open: installment.open },
        {
          side: otherKind,
          description: shortText(candidate.description),
          installment: candidate.installment_number,
          open: candidate.open_amount,
        },
      ],
    });
  };

  const confirm = async () => {
    if (!sent) return;
    setProblem(null);
    try {
      await register.mutateAsync({ ...sent.body, answerLost });
    } catch (error) {
      fail(error);
      return;
    }
    notify.success(TEXTS.registered);
    onDone();
    onClose();
  };

  const refresh = async () => {
    await onRefresh();
    setProblem(null);
    setSent(null);
    form.setValue("candidate", "");
    form.setValue("amount", null);
  };

  const registerAnother = () => {
    register.renew();
    setAnswerLost(false);
    void refresh();
  };

  return (
    <>
      {problem ? (
        <Alert variant="destructive" role="alert">
          <CircleAlert aria-hidden="true" />
          <AlertDescription className="flex flex-col items-start gap-2">
            <p>{problem.message}</p>
            {problem.action === "refresh" ? (
              <Button type="button" variant="outline" size="sm" className="max-sm:h-11" onClick={() => void refresh()}>
                {TEXTS.refresh}
              </Button>
            ) : null}
            {problem.action === "lost" || problem.action === "another" ? (
              <Button type="button" variant="outline" size="sm" className="max-sm:h-11" onClick={registerAnother}>
                {REGISTER_AS_NEW_LABEL}
              </Button>
            ) : null}
          </AlertDescription>
        </Alert>
      ) : null}
      {sent ? (
        <div className="flex flex-col gap-4 text-sm wrap-anywhere">
          <h3 className="font-medium">{TEXTS.reviewTitle}</h3>
          <span className="text-2xl font-semibold tabular-nums">{formatMoney(sent.body.amount)}</span>
          {sent.sides.map((side) => (
            <dl key={side.side} className="grid grid-cols-[auto_1fr] gap-x-4 gap-y-1">
              <dt className="text-muted-foreground">{TEXTS.sideLabel[side.side]}</dt>
              <dd className="text-right">{TEXTS.sideLine(side.description, side.installment)}</dd>
              <dt className="text-muted-foreground">{TEXTS.openNow}</dt>
              <dd className="text-right tabular-nums">{formatMoney(side.open)}</dd>
              <dt className="text-muted-foreground">{TEXTS.openAfter}</dt>
              <dd className="text-right tabular-nums">{formatMoney(side.open - sent.body.amount)}</dd>
            </dl>
          ))}
          <dl className="grid grid-cols-[auto_1fr] gap-x-4 gap-y-1">
            <dt className="text-muted-foreground">{TEXTS.date}</dt>
            <dd className="text-right">{formatCalendarDate(sent.body.settled_on)}</dd>
            <dt className="text-muted-foreground">{TEXTS.reason}</dt>
            <dd className="text-right">{sent.body.reason}</dd>
          </dl>
          <p className="text-muted-foreground">{TEXTS.confirmation(sent.body.amount)}</p>
        </div>
      ) : null}
      <form
        id={formId}
        noValidate
        hidden={sent !== null}
        onSubmit={(event) => {
          event.stopPropagation();
          void form.handleSubmit(check)(event);
        }}
      >
        <div className="flex flex-col gap-4">
          {installments.length > 1 ? (
            <FormField
              control={form.control}
              name="installment"
              label={TEXTS.installment}
              render={({ field, controlProps }) => (
                <Select
                  value={field.value}
                  onValueChange={(value) => {
                    field.onChange(value);
                    onInstallment(Number(value));
                    if (sameCreditorAs(title, Number(value)) === sameCreditorAs(title, Number(installmentValue))) {
                      suggestAmount(value, candidateValue);
                      return;
                    }
                    form.setValue("candidate", "");
                    form.setValue("amount", null);
                  }}
                >
                  <SelectTrigger {...controlProps} ref={field.ref} className="w-full max-md:h-11">
                    <SelectValue />
                  </SelectTrigger>
                  <SelectContent position="popper" align="start">
                    {installments.map((each) => (
                      <SelectItem key={each.number} value={String(each.number)}>
                        {TEXTS.installmentOption(each.number, each.due_on, each.open)}
                      </SelectItem>
                    ))}
                  </SelectContent>
                </Select>
              )}
            />
          ) : null}
          <Controller
            control={form.control}
            name="candidate"
            render={({ field, fieldState }) => (
              <FieldSet className="min-w-0 gap-2">
                <FieldLegend variant="label">{TEXTS.candidates[kind]}</FieldLegend>
                <RadioGroup
                  ref={field.ref}
                  name={field.name}
                  value={field.value}
                  aria-invalid={fieldState.error ? true : undefined}
                  onValueChange={(value) => {
                    field.onChange(value);
                    suggestAmount(installmentValue, value);
                  }}
                  className="max-h-72 gap-2 overflow-y-auto"
                >
                  {candidates.map((candidate) => (
                    <label
                      key={keyOf(candidate)}
                      className="flex min-h-14 items-start gap-3 rounded-lg border border-input px-3 py-2 text-sm has-data-checked:border-primary has-data-checked:bg-accent"
                    >
                      <RadioGroupItem value={keyOf(candidate)} disabled={locked(candidate)} className="mt-0.5" />
                      <span className="flex min-w-0 flex-col gap-0.5 wrap-anywhere">
                        <span className="font-medium">{shortText(candidate.description)}</span>
                        <span className="text-muted-foreground tabular-nums">
                          {TEXTS.candidate(candidate.installment_number, candidate.due_on, candidate.open_amount)}
                        </span>
                        {locked(candidate) ? (
                          <span className="text-muted-foreground">
                            {ENCONTRO_OWNER_REASONS[candidate.owner_reason ?? ""]}
                          </span>
                        ) : null}
                      </span>
                    </label>
                  ))}
                </RadioGroup>
                <p role="status" className="text-sm text-muted-foreground empty:sr-only">
                  {loading ? TEXTS.loading : candidates.length === 0 ? emptyText : null}
                </p>
                {more.available ? (
                  <PendingButton
                    type="button"
                    variant="outline"
                    size="sm"
                    className="self-start max-sm:h-11 max-sm:w-full"
                    pending={more.pending}
                    pendingLabel={TEXTS.loading}
                    onClick={more.load}
                  >
                    {TEXTS.loadMore}
                  </PendingButton>
                ) : null}
                {fieldState.error ? (
                  <FieldErrorMessage
                    id={`${formId}-candidate`}
                    message={fieldState.error.message ?? ENCONTRO_MESSAGES.candidate}
                  />
                ) : null}
              </FieldSet>
            )}
          />
          <FormField
            control={form.control}
            name="amount"
            label={TEXTS.amount}
            description={maxAmount !== null ? TEXTS.amountHelper(maxAmount) : undefined}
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
          <FormField
            control={form.control}
            name="date"
            label={TEXTS.date}
            description={floor ? TEXTS.dateFloor(floor) : undefined}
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
          <NotChargedReasonField
            control={form.control}
            name="reason"
            label={TEXTS.reason}
            helper={TEXTS.reasonHelper}
            value={reason}
            touched={false}
          />
        </div>
      </form>
      <DialogFooter className="max-sm:flex-col-reverse max-sm:gap-2">
        {problem?.action === "close" || problem?.action === "another" ? (
          <Button type="button" variant="outline" className="max-sm:h-11 max-sm:w-full" onClick={onClose}>
            {TEXTS.close}
          </Button>
        ) : sent ? (
          <>
            <Button
              type="button"
              variant="outline"
              disabled={busy}
              className="max-sm:h-11 max-sm:w-full"
              onClick={() => {
                if (problem?.action === "lost") {
                  onClose();
                  return;
                }
                setProblem(null);
                setSent(null);
              }}
            >
              {problem?.action === "lost" ? TEXTS.close : TEXTS.back}
            </Button>
            <PendingButton
              type="button"
              pending={busy}
              pendingLabel={TEXTS.registering}
              className="max-sm:h-11 max-sm:w-full"
              onClick={() => void confirm()}
            >
              {TEXTS.register}
            </PendingButton>
          </>
        ) : (
          <>
            <Button type="button" variant="outline" className="max-sm:h-11 max-sm:w-full" onClick={onClose}>
              {CANCEL_LABEL}
            </Button>
            <Button key="check" type="submit" form={formId} className="max-sm:h-11 max-sm:w-full">
              {TEXTS.check}
            </Button>
          </>
        )}
      </DialogFooter>
    </>
  );
}

function EncontroContent({
  title,
  kind,
  register,
  onClose,
  onDone,
}: {
  title: TitleDetail;
  kind: TitleKind;
  register: ReturnType<typeof useRegisterEncontro>;
  onClose: () => void;
  onDone: () => void;
}) {
  const queryClient = useQueryClient();
  const [number, setNumber] = useState(
    () => (title.installments.find((installment) => installment.open > 0) ?? title.installments[0])?.number ?? 1,
  );
  const [filled, setFilled] = useState(false);
  const candidates = useEncontroCandidates(title.id, sameCreditorAs(title, number));
  const list = candidates.data?.pages.flatMap((page) => page.data);
  const failed = candidates.isError && !list;
  const chosen = title.installments.find((installment) => installment.number === number);
  const reimbursement = chosen?.reimbursement;
  const partner = reimbursement
    ? (reimbursement.partner_name ?? REMOVED_PARTNER_LABEL)
    : (title.partner_name ?? "");
  const severalCreditors = title.installments.some(
    (installment) => installment.open > 0 && sameCreditorAs(title, installment.number) !== sameCreditorAs(title, number),
  );
  return (
    <>
      <DialogHeader>
        <DialogTitle className="wrap-anywhere">{partner ? TEXTS.title(partner) : ENCONTRO_LABEL}</DialogTitle>
        <DialogDescription className="wrap-anywhere">
          {chosen && chosen.open > 0 ? TEXTS.thisTitle(shortText(title.description), chosen.number, chosen.open) : shortText(title.description)}
        </DialogDescription>
      </DialogHeader>
      {failed ? <ErrorAlert message={errorMessage(candidates.error)} onRetry={() => void candidates.refetch()} /> : null}
      {failed && !filled ? null : !list && !filled ? (
        <div className="flex flex-col gap-2" aria-busy="true">
          <span className="sr-only">{TEXTS.loading}</span>
          <Skeleton className="h-16" />
          <Skeleton className="h-16" />
        </div>
      ) : list?.length === 0 && !severalCreditors && register.isIdle ? (
        <>
          <p className="font-medium">{TEXTS.emptyTitle}</p>
          <p className="text-sm text-muted-foreground">{TEXTS.emptyText[kind](partner)}</p>
          <DialogFooter>
            <Button type="button" variant="outline" className="max-sm:h-11 max-sm:w-full" onClick={onClose}>
              {TEXTS.close}
            </Button>
          </DialogFooter>
        </>
      ) : (
        <EncontroForm
          title={title}
          kind={kind}
          installmentNumber={number}
          onInstallment={(next) => {
            setFilled(true);
            setNumber(next);
          }}
          candidates={list ?? []}
          loading={!list && !failed}
          emptyText={failed ? "" : TEXTS.emptyText[kind](partner)}
          more={{
            available: candidates.hasNextPage,
            pending: candidates.isFetchingNextPage,
            load: () => void candidates.fetchNextPage(),
          }}
          register={register}
          onRefresh={() => refreshTitleQueries(queryClient)}
          onClose={onClose}
          onDone={onDone}
        />
      )}
    </>
  );
}

export function EncontroDialog({
  title,
  kind,
  open,
  onOpenChange,
  onDone,
  onCloseAutoFocus,
}: {
  title: TitleDetail;
  kind: TitleKind;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onDone: () => void;
  onCloseAutoFocus?: (event: Event) => void;
}) {
  const register = useRegisterEncontro(title.id);
  const returnFocus = useReturnFocus(onCloseAutoFocus);
  const close = () => {
    register.reset();
    onOpenChange(false);
  };
  return (
    <Dialog
      open={open}
      onOpenChange={(next) => {
        if (next) onOpenChange(true);
        else if (!register.isPending) close();
      }}
    >
      <DialogContent
        className="max-h-[calc(100dvh-2rem)] overflow-y-auto sm:max-w-lg"
        onOpenAutoFocus={returnFocus.onOpenAutoFocus}
        onCloseAutoFocus={returnFocus.onCloseAutoFocus}
      >
        <EncontroContent title={title} kind={kind} register={register} onClose={close} onDone={onDone} />
      </DialogContent>
    </Dialog>
  );
}
