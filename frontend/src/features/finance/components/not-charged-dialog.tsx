"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useQueryClient } from "@tanstack/react-query";
import { Building2, CircleAlert, Info, TriangleAlert } from "lucide-react";
import { useEffect, useId, useRef, useState, type ReactNode, type RefObject } from "react";
import { useForm, useFormState, useWatch, type UseFormReturn } from "react-hook-form";

import { CANCEL_LABEL } from "@/components/shared/confirm-dialog";
import { DateInput } from "@/components/shared/date-input";
import { ErrorAlert } from "@/components/shared/error-state";
import { FormField } from "@/components/shared/form-field";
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
import { RadioGroup, RadioGroupItem } from "@/components/ui/radio-group";
import { Skeleton } from "@/components/ui/skeleton";
import { useCompanyWhileOpen } from "@/lib/active-company";
import { errorMessage, isApiError, isHandledByTheShell, NETWORK_ERROR_CODE } from "@/lib/api/api-error";
import {
  LOST_ANSWER_MESSAGE,
  REGISTER_AS_NEW_LABEL,
  isEarlierRecordError,
  isFirstAnswerLost,
  isLostAnswer,
  useRegisterKeys,
} from "@/lib/api/register-key";
import { formatCalendarDate, formatMoney } from "@/lib/formatters";
import { notify } from "@/lib/notify";
import { todayInBrasilia } from "@/lib/period";
import { useRegisterOutcome } from "@/lib/use-register-outcome";
import { useReturnFocus } from "@/lib/use-return-focus";

import {
  REGISTER_NOT_CHARGED_PATH,
  REGISTER_PAIR_PATH,
  isPairTitle,
  refreshAfterNotCharged,
  refreshAfterPair,
  usePreviewNotCharged,
  useRegisterNotCharged,
  type NotChargedBody,
  type NotChargedPreview,
  type NotChargedTitle,
  type PairPreview,
  type RegisterNotChargedBody,
} from "../api/not-charged";
import { useTitle, type TitleDetail } from "../api/titles";
import { isTitleKind, type TitleKind } from "../lib/labels";
import { shortText } from "../lib/text-limits";
import {
  NOT_CHARGED_KIND_TEXTS,
  NOT_CHARGED_PAIR_TEXTS,
  NOT_CHARGED_TEXTS,
  PAIR_TEXTS,
} from "../lib/not-charged-texts";
import {
  NOT_CHARGED_MESSAGES,
  notChargedSchema,
  type NotChargedFormInput,
  type NotChargedFormValues,
} from "../schemas/not-charged-schema";
import { TitleKindBadge } from "./finance-badges";
import { NotChargedReasonField } from "./not-charged-reason-field";

type Problem = {
  tone: "destructive" | "warning";
  message: string;
  action: "close" | "refresh" | "recheck" | "resend" | "another" | null;
};

const CLOSING_CODES = [
  "not_charged_origin_excluded",
  "not_charged_receivable_only",
  "not_charged_commission_pending",
  "title_reversed",
  "category_name_in_use",
  "intercompany_payment_side_purged",
  "intercompany_settlement_side_purged",
];

const FIELD_OF: Readonly<Record<string, keyof NotChargedFormInput>> = {
  amount: "amount",
  settled_on: "date",
  reason: "reason",
};

export function notChargedDescription(title: Pick<TitleDetail, "description" | "partner_name" | "open_amount">) {
  return [shortText(title.description), title.partner_name, `em aberto ${formatMoney(title.open_amount)}`]
    .filter((part): part is string => Boolean(part))
    .join(" · ");
}

function ProblemAlert({
  problem,
  pending,
  actionRef,
  onRefresh,
  onRecheck,
  onResend,
  onRegisterAsNew,
}: {
  problem: Problem;
  pending: boolean;
  actionRef: RefObject<HTMLButtonElement | null>;
  onRefresh: () => void;
  onRecheck: () => void;
  onResend: () => void;
  onRegisterAsNew: () => void;
}) {
  const Icon = problem.tone === "warning" ? TriangleAlert : CircleAlert;
  return (
    <Alert variant={problem.tone} role="alert">
      <Icon aria-hidden="true" />
      <AlertDescription className="flex flex-col items-start gap-2">
        <p>{problem.message}</p>
        {problem.action === "refresh" ? (
          <Button ref={actionRef} type="button" variant="outline" size="sm" className="max-sm:h-11" onClick={onRefresh}>
            {NOT_CHARGED_TEXTS.refresh}
          </Button>
        ) : null}
        {problem.action === "resend" ? (
          <Button ref={actionRef} type="button" variant="outline" size="sm" className="max-sm:h-11" onClick={onResend}>
            {NOT_CHARGED_TEXTS.resend}
          </Button>
        ) : null}
        {problem.action === "another" ? (
          <Button
            type="button"
            variant="outline"
            size="sm"
            className="max-sm:h-11"
            onClick={onRegisterAsNew}
          >
            {REGISTER_AS_NEW_LABEL}
          </Button>
        ) : null}
        {problem.action === "recheck" ? (
          <PendingButton
            ref={actionRef}
            type="button"
            variant="outline"
            size="sm"
            className="max-sm:h-11"
            pending={pending}
            pendingLabel={NOT_CHARGED_TEXTS.checking}
            onClick={onRecheck}
          >
            {NOT_CHARGED_TEXTS.recheck}
          </PendingButton>
        ) : null}
      </AlertDescription>
    </Alert>
  );
}

function row(label: string, value: ReactNode) {
  return (
    <div className="flex flex-col gap-0.5 sm:grid sm:grid-cols-[10rem_1fr] sm:gap-x-4">
      <dt className="text-muted-foreground">{label}</dt>
      <dd className="wrap-anywhere">{value}</dd>
    </div>
  );
}

function PairSide({ place, name, kind, children }: { place: string; name: string; kind: string; children: ReactNode }) {
  const headingId = useId();
  return (
    <section aria-labelledby={headingId} className="flex min-w-0 flex-col items-start gap-2 rounded-lg border p-3 text-sm">
      <h3 id={headingId} className="wrap-anywhere">
        <span className="text-muted-foreground">{place}</span>
        <span className="sr-only">, </span>
        <span className="block font-medium">{name}</span>
      </h3>
      {isTitleKind(kind) ? <TitleKindBadge kind={kind} /> : null}
      {children}
    </section>
  );
}

function PairPreviewView({ preview, id }: { preview: PairPreview; id: string }) {
  const { this_company: here, other_company: there } = preview;
  return (
    <div id={id} data-pair-review className="flex flex-col gap-4">
      <p className="text-sm">{PAIR_TEXTS.both}</p>
      <div className="flex flex-col">
        <span className="text-sm text-muted-foreground">{NOT_CHARGED_PAIR_TEXTS.state}</span>
        <span className="text-2xl font-semibold whitespace-nowrap tabular-nums">{formatMoney(preview.amount)}</span>
      </div>
      <div className="grid gap-4 md:grid-cols-2">
        <PairSide place={PAIR_TEXTS.here} name={here.company_name} kind={here.title_kind}>
          <p className="wrap-anywhere">{shortText(here.description)}</p>
          <dl className="grid w-full grid-cols-[1fr_auto] gap-x-4 gap-y-1 tabular-nums">
            <dt className="text-muted-foreground">{NOT_CHARGED_TEXTS.rowTitleAmount}</dt>
            <dd className="text-right">{formatMoney(here.amount)}</dd>
            <dt className="text-muted-foreground">{NOT_CHARGED_TEXTS.rowOpenNow}</dt>
            <dd className="text-right">{formatMoney(here.open_amount)}</dd>
            <dt className="text-muted-foreground">{NOT_CHARGED_TEXTS.rowOpenAfter}</dt>
            <dd className="text-right">{formatMoney(here.open_after)}</dd>
          </dl>
        </PairSide>
        <PairSide place={PAIR_TEXTS.there} name={there.company_name} kind={there.title_kind}>
          <p>{there.fits ? PAIR_TEXTS.thereEffect(preview.amount) : PAIR_TEXTS.thereExceeds}</p>
        </PairSide>
      </div>
      <dl className="flex flex-col gap-2 text-sm">
        {row(NOT_CHARGED_TEXTS.rowDate, formatCalendarDate(preview.settled_on))}
        {row(NOT_CHARGED_TEXTS.rowReason, preview.reason)}
      </dl>
      <p className="text-sm text-muted-foreground">{PAIR_TEXTS.consequence}</p>
    </div>
  );
}

function PreviewView({
  preview,
  kind,
  id,
  reversesCommission,
}: {
  preview: NotChargedPreview;
  kind: TitleKind;
  id: string;
  reversesCommission: boolean;
}) {
  const { title, commission } = preview;
  const openAfter = formatMoney(preview.open_after);
  return (
    <div id={id} className="flex flex-col gap-4">
      <div className="flex flex-col">
        <span className="text-sm text-muted-foreground">{NOT_CHARGED_KIND_TEXTS[kind].state}</span>
        <span className="text-2xl font-semibold whitespace-nowrap tabular-nums">{formatMoney(preview.amount)}</span>
      </div>
      <dl className="flex flex-col gap-2 text-sm">
        {row(
          NOT_CHARGED_TEXTS.rowTitle,
          [shortText(title.description), title.partner_name, formatCalendarDate(title.issued_on)]
            .filter((part): part is string => Boolean(part))
            .join(" · "),
        )}
        {row(NOT_CHARGED_TEXTS.rowTitleAmount, <span className="tabular-nums">{formatMoney(title.amount)}</span>)}
        {row(NOT_CHARGED_TEXTS.rowOpenNow, <span className="tabular-nums">{formatMoney(title.open_amount)}</span>)}
        {row(
          NOT_CHARGED_TEXTS.rowOpenAfter,
          <span className="tabular-nums">
            {preview.open_after === 0 ? NOT_CHARGED_TEXTS.closedAfter(openAfter) : openAfter}
          </span>,
        )}
        {row(
          NOT_CHARGED_TEXTS.rowInstallments,
          <ul className="flex flex-col gap-0.5">
            {preview.installments.map((installment) => (
              <li key={installment.number} className="tabular-nums">
                {NOT_CHARGED_TEXTS.installmentLine(installment.number, installment.due_on, installment.closes)}
              </li>
            ))}
          </ul>,
        )}
        {row(NOT_CHARGED_TEXTS.rowDate, formatCalendarDate(preview.settled_on))}
        {row(NOT_CHARGED_TEXTS.rowReason, preview.reason)}
        {reversesCommission
          ? row(
              NOT_CHARGED_TEXTS.rowCommission,
              <ul className="flex flex-col gap-0.5 tabular-nums">
                {commission.commissions.map((entry) => (
                  <li key={entry.commission_id}>
                    {NOT_CHARGED_TEXTS.commissionReversed(entry.value, entry.broker_name)}
                  </li>
                ))}
                {commission.payable ? (
                  <li>
                    {NOT_CHARGED_TEXTS.brokerBill(commission.payable.amount_before, commission.payable.amount_after)}
                  </li>
                ) : null}
              </ul>,
            )
          : null}
      </dl>
      {commission.broker_debit_proposed ? (
        <Alert variant="warning" role="status">
          <TriangleAlert aria-hidden="true" />
          <AlertDescription>
            {NOT_CHARGED_TEXTS.brokerDebit(
              commission.broker_debit_proposed,
              commission.broker_debit_confirms === true,
            )}
          </AlertDescription>
        </Alert>
      ) : null}
      <p className="text-sm text-muted-foreground">{NOT_CHARGED_TEXTS.noBank}</p>
    </div>
  );
}

function CommissionQuestion({
  reverses,
  pending,
  onChange,
}: {
  reverses: boolean;
  pending: boolean;
  onChange: (reverses: boolean) => void;
}) {
  const legendId = useId();
  const helperId = useId();
  return (
    <div className="flex flex-col gap-1">
      <span id={legendId} className="text-sm font-medium">
        {NOT_CHARGED_TEXTS.commissionQuestion}
      </span>
      <RadioGroup
        aria-labelledby={legendId}
        aria-describedby={helperId}
        aria-busy={pending}
        className="flex gap-6"
        value={reverses ? "yes" : "no"}
        onValueChange={(value) => {
          if (!pending) onChange(value === "yes");
        }}
      >
        {[
          ["no", NOT_CHARGED_TEXTS.commissionNo] as const,
          ["yes", NOT_CHARGED_TEXTS.commissionYes] as const,
        ].map(([value, label]) => (
          <label key={value} className="flex min-h-11 items-center gap-2 text-sm">
            <RadioGroupItem value={value} />
            {label}
          </label>
        ))}
      </RadioGroup>
      <p id={helperId} className="text-sm text-muted-foreground">
        {NOT_CHARGED_TEXTS.commissionHelper}
      </p>
    </div>
  );
}

function FillFields({
  form,
  amountLabel,
  openHelper,
  openAmount,
  formId,
  onSubmit,
}: {
  form: UseFormReturn<NotChargedFormInput, unknown, NotChargedFormValues>;
  amountLabel: string;
  openHelper: string;
  openAmount: number;
  formId: string;
  onSubmit: (values: NotChargedFormValues) => void;
}) {
  const reason = useWatch({ control: form.control, name: "reason" });
  const { touchedFields } = useFormState({ control: form.control, name: "reason" });
  const fill = (name: "amount" | "date", value: number | string) =>
    form.setValue(name, value, { shouldDirty: true, shouldValidate: form.formState.isSubmitted });
  return (
    <form
      id={formId}
      noValidate
      className="flex flex-col gap-4"
      onSubmit={(event) => {
        event.stopPropagation();
        void form.handleSubmit(onSubmit)(event);
      }}
    >
      <div className="flex flex-col gap-1 sm:flex-row sm:items-start sm:gap-2">
        <FormField
          control={form.control}
          name="amount"
          label={amountLabel}
          description={openHelper}
          className="flex-1"
          render={({ field, controlProps }) => (
            <MoneyInput
              {...controlProps}
              ref={field.ref}
              name={field.name}
              value={field.value}
              onChange={field.onChange}
              onBlur={() => {
                field.onBlur();
                void form.trigger(field.name);
              }}
            />
          )}
        />
        <Button
          type="button"
          variant="link"
          className="self-start max-sm:h-11 sm:mt-6"
          onClick={() => fill("amount", openAmount)}
        >
          {NOT_CHARGED_TEXTS.all}
        </Button>
      </div>
      <div className="flex flex-col gap-1 sm:flex-row sm:items-start sm:gap-2">
        <FormField
          control={form.control}
          name="date"
          label={NOT_CHARGED_TEXTS.date}
          className="flex-1"
          render={({ field, controlProps }) => (
            <DateInput
              {...controlProps}
              ref={field.ref}
              name={field.name}
              value={field.value}
              onChange={field.onChange}
              onBlur={() => {
                field.onBlur();
                void form.trigger(field.name);
              }}
            />
          )}
        />
        <Button
          type="button"
          variant="link"
          className="self-start max-sm:h-11 sm:mt-6"
          onClick={() => fill("date", todayInBrasilia())}
        >
          {NOT_CHARGED_TEXTS.today}
        </Button>
      </div>
      <NotChargedReasonField
        control={form.control}
        name="reason"
        label={NOT_CHARGED_TEXTS.reason}
        helper={NOT_CHARGED_TEXTS.reasonHelper}
        value={reason}
        touched={Boolean(touchedFields.reason)}
      />
    </form>
  );
}

function NotChargedFlow({
  title,
  kind,
  companyId,
  preview,
  register,
  onSend,
  onClose,
  onDone,
}: {
  title: TitleDetail;
  kind: TitleKind;
  companyId: string | undefined;
  preview: ReturnType<typeof usePreviewNotCharged>;
  register: ReturnType<typeof useRegisterNotCharged>;
  onSend: () => void;
  onClose: () => void;
  onDone?: () => void;
}) {
  const queryClient = useQueryClient();
  const pair = isPairTitle(title);
  const texts = pair ? NOT_CHARGED_PAIR_TEXTS : NOT_CHARGED_KIND_TEXTS[kind];
  const refreshTitles = pair ? refreshAfterPair : refreshAfterNotCharged;
  const formId = useId();
  const previewId = useId();
  const [version] = useState(title.version);
  const [openAmount] = useState(title.open_amount);
  const [today] = useState(() => todayInBrasilia());
  const [step, setStep] = useState<1 | 2>(1);
  const [shown, setShown] = useState<NotChargedPreview | PairPreview | null>(null);
  const [sent, setSent] = useState<NotChargedBody | null>(null);
  const [problem, setProblem] = useState<Problem | null>(null);
  const { renew: renewKey } = useRegisterKeys(pair ? REGISTER_PAIR_PATH : REGISTER_NOT_CHARGED_PATH)(
    title.id,
    companyId,
  );
  const outcome = useRegisterOutcome();
  const answerLost = useRef(false);
  const unanswered = useRef<RegisterNotChargedBody | null>(null);
  const answering = useRef(false);
  const backButton = useRef<HTMLButtonElement>(null);
  const confirmButton = useRef<HTMLButtonElement>(null);
  const problemAction = useRef<HTMLButtonElement>(null);
  const form = useForm<NotChargedFormInput, unknown, NotChargedFormValues>({
    resolver: zodResolver(notChargedSchema({ openAmount, today })),
    mode: "onSubmit",
    reValidateMode: "onChange",
    defaultValues: { amount: openAmount, date: "", reason: "" },
  });
  const pending = preview.isPending || register.isPending;

  useEffect(() => {
    form.setFocus("amount");
  }, [form]);

  useEffect(() => {
    if (answering.current) answering.current = false;
    else if (step === 2 && !problem) backButton.current?.focus();
  }, [step, shown, problem]);

  useEffect(() => {
    if (pending) return;
    if (problem?.action === "refresh" || problem?.action === "recheck" || problem?.action === "resend")
      problemAction.current?.focus();
    else if (problem?.action === "another" || problem?.action === "close") backButton.current?.focus();
    else if (problem?.action === null) confirmButton.current?.focus();
  }, [problem, pending]);

  const toField = (field: keyof NotChargedFormInput, message: string) => {
    setStep(1);
    window.setTimeout(() => {
      form.setError(field, { type: "api", message }, { shouldFocus: true });
    }, 0);
  };

  const fail = (error: unknown) => {
    if (!isApiError(error)) {
      notify.error(errorMessage(error));
      return;
    }
    if (isHandledByTheShell(error)) return;
    if (isEarlierRecordError(error.code)) {
      setProblem({ tone: "destructive", message: error.message, action: "another" });
      return;
    }
    if (error.status === 404) {
      notify.error(NOT_CHARGED_TEXTS.gone);
      void refreshTitles(queryClient);
      onClose();
      return;
    }
    if (error.code === "invalid" && error.field && FIELD_OF[error.field]) {
      toField(FIELD_OF[error.field], error.message);
      return;
    }
    if (error.code === "invalid" && error.field === "reverse_commission") {
      setSent((body) => (body ? { ...body, reverse_commission: undefined } : body));
      setProblem({ tone: "destructive", message: error.message, action: "recheck" });
      return;
    }
    if (error.code === "settlement_exceeds_installment") {
      toField("amount", pair ? error.message : NOT_CHARGED_MESSAGES.exceeds);
      return;
    }
    if (error.code === "period_closed") {
      toField("date", error.message);
      return;
    }
    if (error.code === "intercompany_settlement_titles") {
      setProblem({ tone: "destructive", message: error.message, action: "refresh" });
      return;
    }
    if (error.code === "offset_title_intercompany") {
      setProblem({ tone: "destructive", message: NOT_CHARGED_TEXTS.intercompany, action: "close" });
      return;
    }
    if (CLOSING_CODES.includes(error.code)) {
      setProblem({ tone: "destructive", message: error.message, action: "close" });
      return;
    }
    if (error.code === "conflict") {
      setProblem({ tone: "destructive", message: NOT_CHARGED_TEXTS.conflict, action: "refresh" });
      return;
    }
    if (error.code === "preview_stale") {
      setProblem({ tone: "warning", message: NOT_CHARGED_TEXTS.stale, action: "recheck" });
      return;
    }
    if (error.status === 403) {
      if (pair) void refreshTitles(queryClient);
      setProblem({
        tone: "destructive",
        message: texts.forbidden,
        action: "close",
      });
      return;
    }
    if (error.code === NETWORK_ERROR_CODE) {
      setProblem({ tone: "destructive", message: NOT_CHARGED_TEXTS.network, action: null });
      return;
    }
    notify.error(error.message);
  };

  const send = async (body: RegisterNotChargedBody) => {
    setProblem(null);
    onSend();
    try {
      const { alreadySaved } = await register.mutateAsync({ ...body, answerLost: answerLost.current });
      outcome.saved(alreadySaved, texts.registered);
    } catch (error) {
      if (outcome.refusedAfterLeaving(error)) return;
      if (isFirstAnswerLost(error)) answerLost.current = true;
      if (isLostAnswer(error)) {
        unanswered.current = body;
        setProblem({ tone: "destructive", message: LOST_ANSWER_MESSAGE, action: step === 1 ? "resend" : null });
        return;
      }
      fail(error);
      return;
    }
    if (outcome.hasLeft()) return;
    onDone?.();
    onClose();
  };

  const check = async (body: NotChargedBody) => {
    setProblem(null);
    try {
      const answer = await preview.mutateAsync(body);
      setSent(body);
      setShown(answer);
      setStep(2);
    } catch (error) {
      if (unanswered.current && isApiError(error) && error.code === "conflict") {
        await send(unanswered.current);
        return;
      }
      fail(error);
    }
  };

  const checkFilled = (values: NotChargedFormValues) => void check({ ...values, version });

  const confirm = async () => {
    if (!sent || !shown?.preview_token) return;
    await send({ ...sent, preview_token: shown.preview_token });
  };

  const answerCommission = (reverses: boolean) => {
    if (!sent) return;
    answering.current = true;
    void check({ ...sent, reverse_commission: reverses || undefined });
  };

  const back = () => {
    setProblem(null);
    setStep(1);
    window.setTimeout(() => form.setFocus("amount"), 0);
  };

  const refresh = () => {
    void refreshTitles(queryClient);
    onClose();
  };

  const closing = problem?.action === "close";
  const exceedsThere = shown !== null && "other_company" in shown && !shown.other_company.fits;

  return (
    <>
      <DialogHeader>
        <DialogTitle className="wrap-anywhere">{step === 1 ? texts.fillTitle : NOT_CHARGED_TEXTS.reviewTitle}</DialogTitle>
        <DialogDescription asChild>
          <div className="flex flex-col gap-4 wrap-anywhere">
            <span>
              {notChargedDescription({
                ...title,
                partner_name: title.partner_name ?? (pair ? title.counterpart_company_name : null),
                open_amount: openAmount,
              })}
            </span>
            {step === 1 && pair ? (
              <Alert variant="info" role="status">
                <Building2 aria-hidden="true" />
                <AlertDescription>{PAIR_TEXTS.notice}</AlertDescription>
              </Alert>
            ) : null}
            {step === 2 && shown ? (
              <div className="text-foreground">
                {"this_company" in shown ? (
                  <PairPreviewView preview={shown} id={previewId} />
                ) : (
                  <PreviewView
                    preview={shown}
                    kind={kind}
                    id={previewId}
                    reversesCommission={Boolean(sent?.reverse_commission)}
                  />
                )}
              </div>
            ) : null}
          </div>
        </DialogDescription>
      </DialogHeader>
      <p className="sr-only" aria-live="polite">
        {step === 2 ? NOT_CHARGED_TEXTS.stepTwo : ""}
      </p>
      {problem ? (
        <ProblemAlert
          problem={problem}
          pending={pending}
          actionRef={problemAction}
          onRefresh={refresh}
          onRecheck={() => {
            if (sent) void check(sent);
          }}
          onResend={() => {
            if (unanswered.current) void send(unanswered.current);
          }}
          onRegisterAsNew={() => {
            renewKey();
            answerLost.current = false;
            unanswered.current = null;
            void (step === 1 ? form.handleSubmit(checkFilled)() : confirm());
          }}
        />
      ) : null}
      {step === 2 && shown && "commission" in shown && shown.commission.present && !closing ? (
        <CommissionQuestion
          reverses={Boolean(sent?.reverse_commission)}
          pending={pending}
          onChange={answerCommission}
        />
      ) : null}
      {step === 2 && shown && !shown.preview_token ? (
        <Alert variant="warning" role="status">
          <TriangleAlert aria-hidden="true" />
          <AlertDescription>{NOT_CHARGED_TEXTS.confirmOnScreen}</AlertDescription>
        </Alert>
      ) : null}
      <fieldset disabled={pending} className="flex min-w-0 flex-col gap-4">
        {step === 1 && kind === "payable" && !pair ? (
          <Alert variant="info" role="status">
            <Info aria-hidden="true" />
            <AlertDescription>{NOT_CHARGED_TEXTS.payableNotice}</AlertDescription>
          </Alert>
        ) : null}
        <div hidden={step !== 1}>
          <FillFields
            form={form}
            amountLabel={texts.amountLabel}
            openHelper={pair ? PAIR_TEXTS.openHelper(openAmount) : NOT_CHARGED_TEXTS.openHelper(openAmount)}
            openAmount={openAmount}
            formId={formId}
            onSubmit={checkFilled}
          />
        </div>
      </fieldset>
      <DialogFooter className="max-sm:flex-col-reverse max-sm:gap-2">
        {closing ? (
          <Button ref={backButton} type="button" variant="outline" className="max-sm:w-full" onClick={onClose}>
            {NOT_CHARGED_TEXTS.close}
          </Button>
        ) : step === 1 ? (
          <>
            <Button
              ref={backButton}
              type="button"
              variant="outline"
              disabled={pending}
              className="max-sm:w-full"
              onClick={onClose}
            >
              {CANCEL_LABEL}
            </Button>
            <PendingButton
              type="submit"
              form={formId}
              pending={pending}
              pendingLabel={NOT_CHARGED_TEXTS.checking}
              className="max-sm:w-full"
            >
              {NOT_CHARGED_TEXTS.check}
            </PendingButton>
          </>
        ) : (
          <>
            <Button
              ref={backButton}
              type="button"
              variant="outline"
              disabled={pending}
              className="max-sm:w-full"
              onClick={back}
            >
              {NOT_CHARGED_TEXTS.back}
            </Button>
            <PendingButton
              ref={confirmButton}
              type="button"
              variant="destructive"
              pending={register.isPending}
              disabled={preview.isPending || !shown?.preview_token || exceedsThere || problem?.action === "another"}
              pendingLabel={NOT_CHARGED_TEXTS.confirming}
              className="max-sm:w-full"
              onClick={() => void confirm()}
            >
              {NOT_CHARGED_TEXTS.confirm}
            </PendingButton>
          </>
        )}
      </DialogFooter>
    </>
  );
}

export function NotChargedDialog({
  titleId,
  companyId: pageCompanyId,
  onOpenChange,
  onDone,
  onCloseAutoFocus,
}: {
  titleId: string | null;
  companyId?: string;
  onOpenChange: (open: boolean) => void;
  onDone?: () => void;
  onCloseAutoFocus?: (event: Event) => void;
}) {
  const open = titleId !== null;
  const openCompanyId = useCompanyWhileOpen(open);
  const companyId = pageCompanyId ?? openCompanyId ?? undefined;
  const title = useTitle(titleId ?? "", { enabled: open, companyId });
  const data = title.data && title.data.id === titleId ? title.data : null;
  const pair = data !== null && isPairTitle(data);
  const preview = usePreviewNotCharged(titleId ?? "", pair, companyId);
  const register = useRegisterNotCharged(titleId ?? "", pair, companyId);
  const busy = preview.isPending || register.isPending;
  const returnFocus = useReturnFocus(onCloseAutoFocus);
  const [session, setSession] = useState(0);
  const [sentIn, setSentIn] = useState<number | null>(null);
  const [wasOpen, setWasOpen] = useState(open);
  if (open !== wasOpen) {
    setWasOpen(open);
    if (open) setSession((count) => count + 1);
  }
  const kind = data && isTitleKind(data.kind) ? data.kind : null;
  const checked: NotChargedTitle | null = data;
  const refused = !pair && checked?.can_not_charge === false && sentIn !== session;

  return (
    <Dialog
      open={open}
      onOpenChange={(next) => {
        if (busy && !next) return;
        onOpenChange(next);
      }}
    >
      <DialogContent
        className="sm:max-w-md sm:has-[[data-pair-review]]:max-w-2xl"
        onOpenAutoFocus={(event) => {
          returnFocus.onOpenAutoFocus();
          const amount = (event.currentTarget as HTMLElement | null)?.querySelector<HTMLInputElement>(
            "input[name='amount']",
          );
          if (!amount) return;
          event.preventDefault();
          amount.focus();
        }}
        onCloseAutoFocus={returnFocus.onCloseAutoFocus}
        onEscapeKeyDown={(event) => {
          if (busy) event.preventDefault();
        }}
        onInteractOutside={(event) => {
          if (busy) event.preventDefault();
        }}
      >
        {data && kind && refused ? (
          <>
            <DialogHeader>
              <DialogTitle className="wrap-anywhere">{NOT_CHARGED_KIND_TEXTS[kind].fillTitle}</DialogTitle>
              <DialogDescription className="sr-only">{NOT_CHARGED_TEXTS.cannotNotCharge}</DialogDescription>
            </DialogHeader>
            <Alert variant="warning" role="alert">
              <TriangleAlert aria-hidden="true" />
              <AlertDescription>{NOT_CHARGED_TEXTS.cannotNotCharge}</AlertDescription>
            </Alert>
            <DialogFooter>
              <Button type="button" variant="outline" onClick={() => onOpenChange(false)}>
                {NOT_CHARGED_TEXTS.close}
              </Button>
            </DialogFooter>
          </>
        ) : data && kind ? (
          <NotChargedFlow
            key={session}
            title={data}
            kind={kind}
            companyId={companyId}
            preview={preview}
            register={register}
            onSend={() => setSentIn(session)}
            onClose={() => onOpenChange(false)}
            onDone={onDone}
          />
        ) : title.isError ? (
          <>
            <DialogHeader>
              <DialogTitle>{NOT_CHARGED_KIND_TEXTS.receivable.fillTitle}</DialogTitle>
              <DialogDescription className="sr-only">{errorMessage(title.error)}</DialogDescription>
            </DialogHeader>
            <ErrorAlert message={errorMessage(title.error)} onRetry={() => void title.refetch()} />
          </>
        ) : (
          <>
            <DialogHeader>
              <DialogTitle>{NOT_CHARGED_KIND_TEXTS.receivable.fillTitle}</DialogTitle>
              <DialogDescription className="sr-only">{NOT_CHARGED_TEXTS.checking}</DialogDescription>
            </DialogHeader>
            <div className="flex flex-col gap-3" aria-busy="true">
              <Skeleton className="h-9" />
              <Skeleton className="h-9" />
              <Skeleton className="h-20" />
            </div>
          </>
        )}
      </DialogContent>
    </Dialog>
  );
}
