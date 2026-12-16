"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useQueryClient } from "@tanstack/react-query";
import { ArrowLeftRight, CircleAlert, TriangleAlert } from "lucide-react";
import Link from "next/link";
import { useEffect, useId, useRef, useState, type ReactNode, type RefObject } from "react";
import { Controller, useForm, useWatch, type UseFormReturn } from "react-hook-form";

import { CANCEL_LABEL } from "@/components/shared/confirm-dialog";
import { DateInput } from "@/components/shared/date-input";
import { EmptyState } from "@/components/shared/empty-state";
import { ErrorAlert } from "@/components/shared/error-state";
import { FileInput } from "@/components/shared/file-input";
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
import { useCan, useIsOwner } from "@/lib/account/active-company-context";
import { errorMessage, isApiError, isHandledByTheShell, NETWORK_ERROR_CODE } from "@/lib/api/api-error";
import type { FileFieldValue } from "@/lib/form-schemas";
import { formatFileSize } from "@/lib/files";
import { formatCalendarDate, formatMoney } from "@/lib/formatters";
import { notify } from "@/lib/notify";
import { todayInBrasilia } from "@/lib/period";
import { useReturnFocus } from "@/lib/use-return-focus";
import { cn } from "@/lib/utils";

import {
  refreshAfterEncontro,
  uploadAgreement,
  useEncontroCandidates,
  useRegisterEncontro,
  type Encontro,
  type EncontroCandidate,
  type EncontroCreate,
  type EncontroTitle,
} from "../api/encontros";
import { encontroKeys, titleKeys } from "../api/keys";
import { useTitle, type Installment } from "../api/titles";
import { classifyAttachError } from "../documents/lib/attach-errors";
import { useKeyRing } from "../documents/lib/idempotency";
import { ACCEPT_NO_XML, FILE_MESSAGES, FILE_MESSAGES_NO_XML, MAX_BYTES } from "../documents/lib/labels";
import { DocumentPhotoError, namedLikeAPhoto, prepareUpload } from "../documents/lib/photo";
import { FieldBox } from "../documents/components/field-box";
import {
  ENCONTRO_DIALOG_TEXTS as TEXTS,
  ENCONTRO_LABEL,
  ENCONTRO_MESSAGES,
  OWNER_REASON_GENERIC,
  OWNER_REASON_TEXTS,
} from "../lib/encontro-texts";
import { SHAREHOLDER_POSITIONS_PATH } from "../lib/shareholder-texts";
import { isTitleKind, titleOriginLabel, type TitleKind } from "../lib/labels";
import { encontroSchema, type EncontroFormInput, type EncontroFormValues, type EncontroLimits } from "../schemas/encontro-schema";
import { NotChargedReasonField } from "./not-charged-reason-field";

const PHOTO_MAX_BYTES = 10 * 1024 * 1024;

const ALERT_CODES = ["encontro_title_kinds", "encontro_title_excluded", "encontro_partner_mismatch", "offset_title_intercompany"];

const FIELD_OF: Readonly<Record<string, keyof EncontroFormInput>> = {
  amount: "amount",
  settled_on: "date",
  reason: "reason",
};

type Problem = { message: string; action: "close" | "refresh" | null; shareholderOf?: string | null };

type Stage = "fill" | "review" | "sending" | "failed";

type Agreement = { file: File | null; capturedAt: string | null; error: string | null; preparing: boolean };

const NO_AGREEMENT: Agreement = { file: null, capturedAt: null, error: null, preparing: false };

export function candidateKey(candidate: Pick<EncontroCandidate, "title_id" | "installment_number">): string {
  return `${candidate.title_id}:${candidate.installment_number}`;
}

export function issuedOnOf(title: Pick<EncontroTitle, "issued_on" | "created_at">): string {
  return title.issued_on ?? todayInBrasilia(new Date(title.created_at));
}

function openInstallmentsOf(title: EncontroTitle): Installment[] {
  return title.installments
    .filter((installment) => installment.open > 0)
    .toSorted((a, b) => (a.due_on === b.due_on ? a.number - b.number : a.due_on < b.due_on ? -1 : 1));
}

function isOwnerRefusal(message: string): boolean {
  return message.endsWith("precisa ser feito por um dono da empresa.");
}

function sideOf(field: string | null | undefined): "payable" | "receivable" | null {
  if (!field) return null;
  if (field.startsWith("payable")) return "payable";
  if (field.startsWith("receivable")) return "receivable";
  return null;
}

function ownerText(candidate: EncontroCandidate): string {
  return candidate.owner_reason ? OWNER_REASON_TEXTS[candidate.owner_reason] : OWNER_REASON_GENERIC;
}

function CandidateRow({ candidate, locked }: { candidate: EncontroCandidate; locked: boolean }) {
  const id = useId();
  const reasonId = `${id}-reason`;
  const lines = `${id}-lines`;
  return (
    <label
      htmlFor={id}
      className={cn(
        "flex min-h-14 cursor-pointer items-start gap-3 rounded-lg border border-input px-3 py-2 transition-colors has-data-checked:border-primary has-data-checked:bg-accent has-[:focus-visible]:ring-2 has-[:focus-visible]:ring-ring has-[:focus-visible]:ring-offset-2 has-[:focus-visible]:ring-offset-background",
        locked && "cursor-not-allowed",
      )}
    >
      <RadioGroupItem
        id={id}
        value={candidateKey(candidate)}
        disabled={locked}
        aria-disabled={locked || undefined}
        aria-describedby={locked ? `${lines} ${reasonId}` : lines}
        className="mt-0.5"
      />
      <span className="flex min-w-0 flex-1 flex-col gap-0.5 text-sm">
        <span className={cn("flex flex-wrap items-start justify-between gap-x-2 gap-y-1", locked && "opacity-70")}>
          <span className="min-w-0 font-medium max-sm:line-clamp-2 sm:truncate" title={candidate.description}>
            {candidate.description}
          </span>
          {candidate.origin !== "manual" ? (
            <span className="shrink-0 rounded-md border px-1.5 py-0.5 text-xs">{titleOriginLabel(candidate.origin)}</span>
          ) : null}
        </span>
        <span id={lines} className={cn("flex flex-col gap-0.5", locked && "opacity-70")}>
          <span className="text-muted-foreground">
            {TEXTS.candidateDates(candidate.installment_number, candidate.issued_on, candidate.due_on)}
          </span>
          <span className="flex flex-wrap justify-between gap-x-2 tabular-nums">
            <span>{TEXTS.openAmount}</span>
            <span className="text-right">{formatMoney(candidate.open_amount)}</span>
          </span>
        </span>
        {locked ? (
          <span id={reasonId} className="text-muted-foreground">
            {ownerText(candidate)}
          </span>
        ) : null}
      </span>
    </label>
  );
}

function CandidatesField({
  id: groupId,
  form,
  kind,
  candidates,
  isOwner,
  onChoose,
}: {
  id: string;
  form: UseFormReturn<EncontroFormInput, unknown, EncontroFormValues>;
  kind: TitleKind;
  candidates: readonly EncontroCandidate[];
  isOwner: boolean;
  onChoose: (key: string) => void;
}) {
  const id = useId();
  const errorId = `${id}-error`;
  return (
    <Controller
      control={form.control}
      name="candidate"
      render={({ field, fieldState }) => (
        <FieldSet data-invalid={fieldState.error ? true : undefined} className="min-w-0 gap-2">
          <FieldLegend variant="label">{TEXTS.candidates[kind === "payable" ? "receivable" : "payable"]}</FieldLegend>
          <div
            tabIndex={0}
            role="group"
            aria-label={TEXTS.candidatesArea}
            className="max-h-72 overflow-y-auto rounded-md focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
          >
            <RadioGroup
              id={groupId}
              ref={field.ref}
              name={field.name}
              value={field.value}
              aria-invalid={fieldState.error ? true : undefined}
              aria-describedby={fieldState.error ? errorId : undefined}
              onValueChange={(value) => {
                field.onChange(value);
                onChoose(value);
              }}
              className="gap-2"
            >
              {candidates.map((candidate) => (
                <CandidateRow
                  key={candidateKey(candidate)}
                  candidate={candidate}
                  locked={candidate.requires_owner && !isOwner}
                />
              ))}
            </RadioGroup>
          </div>
          {fieldState.error?.message ? <FieldErrorMessage id={errorId} message={fieldState.error.message} /> : null}
        </FieldSet>
      )}
    />
  );
}

function AgreementField({
  agreement,
  disabled,
  onChoose,
}: {
  agreement: Agreement;
  disabled: boolean;
  onChoose: (value: FileFieldValue) => void;
}) {
  return (
    <FieldBox label="Acordo" optional error={agreement.error} helper={TEXTS.agreementHelper}>
      {(props) => (
        <FileInput
          {...props}
          value={agreement.error && !agreement.file ? { invalid: agreement.error } : agreement.file}
          onChange={onChoose}
          accept={ACCEPT_NO_XML}
          maxBytes={MAX_BYTES}
          messages={{ type: FILE_MESSAGES_NO_XML.type, tooLarge: FILE_MESSAGES.tooLarge, empty: FILE_MESSAGES.empty }}
          disabled={disabled || agreement.preparing}
        />
      )}
    </FieldBox>
  );
}

type Sides = {
  payable: { description: string; installment: number; open: number };
  receivable: { description: string; installment: number; open: number };
};

function ReviewView({ sides, values, agreement }: { sides: Sides; values: EncontroFormValues; agreement: File | null }) {
  const row = (label: string, value: ReactNode) => (
    <div className="flex flex-col gap-0.5 sm:grid sm:grid-cols-[9rem_1fr] sm:gap-x-4">
      <dt className="text-muted-foreground">{label}</dt>
      <dd className="wrap-anywhere">{value}</dd>
    </div>
  );
  const side = (kind: "payable" | "receivable") => {
    const data = sides[kind];
    const after = data.open - values.amount;
    const afterText = formatMoney(after);
    return (
      <>
        {row(TEXTS.sideLabel[kind], TEXTS.sideLine(data.description, data.installment))}
        {row(TEXTS.openNow, <span className="tabular-nums">{formatMoney(data.open)}</span>)}
        {row(
          TEXTS.openAfter,
          <span className="tabular-nums">{after === 0 ? TEXTS.closedAfter[kind](afterText) : afterText}</span>,
        )}
      </>
    );
  };
  return (
    <div className="flex flex-col gap-4">
      <div className="flex flex-col">
        <span className="text-sm text-muted-foreground">{ENCONTRO_LABEL}</span>
        <span className="text-2xl font-semibold whitespace-nowrap tabular-nums">{formatMoney(values.amount)}</span>
      </div>
      <dl className="flex flex-col gap-2 text-sm">
        {side("payable")}
        {side("receivable")}
        {row(TEXTS.rowDate, formatCalendarDate(values.settled_on))}
        {row(TEXTS.rowReason, values.reason)}
        {row(TEXTS.rowAgreement, agreement ? `${agreement.name} (${formatFileSize(agreement.size)})` : TEXTS.noFile)}
      </dl>
      <p className="text-sm text-muted-foreground">{TEXTS.confirmation(values.amount)}</p>
    </div>
  );
}

function ProblemAlert({
  problem,
  actionRef,
  onRefresh,
}: {
  problem: Problem;
  actionRef: RefObject<HTMLButtonElement | null>;
  onRefresh: () => void;
}) {
  const canSeeShareholder = useCan("shareholder_account:read");
  return (
    <Alert variant="destructive" role="alert">
      <CircleAlert aria-hidden="true" />
      <AlertDescription className="flex flex-col items-start gap-2">
        <p>{problem.message}</p>
        {problem.shareholderOf && canSeeShareholder ? (
          <Link href={`${SHAREHOLDER_POSITIONS_PATH}/${problem.shareholderOf}`} className="font-medium">
            {TEXTS.seeShareholder}
          </Link>
        ) : null}
        {problem.action === "refresh" ? (
          <Button ref={actionRef} type="button" variant="outline" size="sm" className="max-sm:h-11" onClick={onRefresh}>
            {TEXTS.refresh}
          </Button>
        ) : null}
      </AlertDescription>
    </Alert>
  );
}

function EncontroFlow({
  title,
  kind,
  candidates,
  register,
  onBusy,
  onClose,
  onDone,
}: {
  title: EncontroTitle;
  kind: TitleKind;
  candidates: readonly EncontroCandidate[];
  register: ReturnType<typeof useRegisterEncontro>;
  onBusy: (busy: boolean) => void;
  onClose: () => void;
  onDone?: () => void;
}) {
  const queryClient = useQueryClient();
  const isOwner = useIsOwner();
  const formId = useId();
  const groupId = useId();
  const ring = useKeyRing();
  const [today] = useState(() => todayInBrasilia());
  const [stage, setStage] = useState<Stage>("fill");
  const [sent, setSent] = useState<EncontroFormValues | null>(null);
  const [saved, setSaved] = useState<Encontro | null>(null);
  const [uploadError, setUploadError] = useState<string | null>(null);
  const [problem, setProblem] = useState<Problem | null>(null);
  const [agreement, setAgreement] = useState<Agreement>(NO_AGREEMENT);
  const backButton = useRef<HTMLButtonElement>(null);
  const retryButton = useRef<HTMLButtonElement>(null);
  const problemAction = useRef<HTMLButtonElement>(null);
  const installments = openInstallmentsOf(title);
  const selectable = candidates.filter((candidate) => !(candidate.requires_owner && !isOwner));
  const onlyOne = candidates.length === 1 && selectable.length === 1 ? selectable[0] : null;
  const firstInstallment = installments[0];
  const thisIssuedOn = issuedOnOf(title);
  const limitsOf = ({ installment: number, candidate: key }: Pick<EncontroFormInput, "installment" | "candidate">): EncontroLimits => {
    const chosenInstallment = installments.find((each) => String(each.number) === number) ?? firstInstallment;
    const chosen = candidates.find((each) => candidateKey(each) === key) ?? null;
    return {
      today,
      maxAmount: chosen && chosenInstallment ? Math.min(chosenInstallment.open, chosen.open_amount) : null,
      floor: chosen ? (chosen.issued_on > thisIssuedOn ? chosen.issued_on : thisIssuedOn) : null,
    };
  };

  const form = useForm<EncontroFormInput, unknown, EncontroFormValues>({
    resolver: zodResolver(encontroSchema(limitsOf)),
    mode: "onTouched",
    reValidateMode: "onChange",
    defaultValues: {
      installment: firstInstallment ? String(firstInstallment.number) : "",
      candidate: onlyOne ? candidateKey(onlyOne) : "",
      amount: onlyOne && firstInstallment ? Math.min(firstInstallment.open, onlyOne.open_amount) : null,
      date: "",
      reason: "",
    },
  });
  const [installmentValue, candidateValue, reason] = useWatch({
    control: form.control,
    name: ["installment", "candidate", "reason"],
  });
  const installment = installments.find((each) => String(each.number) === installmentValue) ?? firstInstallment;
  const candidate = candidates.find((each) => candidateKey(each) === candidateValue) ?? null;
  const { maxAmount, floor } = limitsOf({ installment: installmentValue, candidate: candidateValue });
  const busy = register.isPending || stage === "sending";

  useEffect(() => {
    onBusy(busy);
  }, [busy, onBusy]);

  useEffect(() => {
    const group = document.getElementById(groupId);
    const target =
      group?.querySelector<HTMLElement>("[role='radio'][data-state='checked']:not([disabled])") ??
      group?.querySelector<HTMLElement>("[role='radio']:not([disabled])") ??
      null;
    target?.focus();
  }, [groupId]);

  useEffect(() => {
    if (stage === "review" && !problem) backButton.current?.focus();
    if (stage === "failed") retryButton.current?.focus();
  }, [stage, problem]);

  useEffect(() => {
    if (problem?.action === "refresh") problemAction.current?.focus();
  }, [problem]);

  const resetAmount = (nextInstallment: Installment | undefined, nextCandidate: EncontroCandidate | null) => {
    if (!nextInstallment || !nextCandidate) return;
    form.setValue("amount", Math.min(nextInstallment.open, nextCandidate.open_amount), { shouldDirty: true });
  };

  const toField = (field: keyof EncontroFormInput, message: string) => {
    setStage("fill");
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
    if (error.status === 404) {
      notify.error(TEXTS.gone);
      void refreshAfterEncontro(queryClient);
      onClose();
      return;
    }
    if (error.code === "invalid" && error.field && FIELD_OF[error.field]) {
      toField(FIELD_OF[error.field], error.message);
      return;
    }
    if (error.code === "settlement_exceeds_installment") {
      const side = sideOf(error.field);
      const base = error.message.replace(/\.$/, "");
      toField("amount", side ? `${base} ${TEXTS.exceedsSide[side]}.` : error.message);
      return;
    }
    if (error.code === "period_closed") {
      toField("date", `${error.message} ${TEXTS.periodClosedHint}`);
      return;
    }
    if (ALERT_CODES.includes(error.code)) {
      setProblem({ message: error.message, action: "close" });
      return;
    }
    if (error.code === "encontro_shareholder") {
      setProblem({ message: error.message, action: "close", shareholderOf: title.partner_id });
      return;
    }
    if (error.code === "encontro_partner_purged") {
      setProblem({ message: TEXTS.partnerPurged, action: "close" });
      return;
    }
    if (error.status === 403 && isOwnerRefusal(error.message)) {
      setStage("fill");
      void queryClient.invalidateQueries({ queryKey: encontroKeys.candidates(title.id) });
      setProblem({ message: error.message, action: "close" });
      return;
    }
    if (error.status === 403) {
      setProblem({ message: TEXTS.forbidden, action: "close" });
      return;
    }
    if (error.code === "conflict") {
      setProblem({ message: TEXTS.conflict, action: "refresh" });
      return;
    }
    if (error.code === NETWORK_ERROR_CODE) {
      setProblem({ message: TEXTS.network, action: null });
      return;
    }
    notify.error(error.message);
  };

  const finish = (withFile: boolean) => {
    notify.success(withFile ? TEXTS.registeredWithFile : TEXTS.registered);
    onDone?.();
    onClose();
  };

  const send = async (encontro: Encontro) => {
    const file = agreement.file;
    if (!file) return;
    const ids = [encontro.payable.settlement_id, encontro.receivable.settlement_id].filter(
      (id): id is string => typeof id === "string",
    );
    setStage("sending");
    setUploadError(null);
    try {
      await uploadAgreement(ids, file, ring.keyFor(`${encontro.id}:${file.name}:${file.size}`), {
        capturedAt: agreement.capturedAt,
      });
    } catch (error) {
      const failure = classifyAttachError(error);
      if (failure.kind === "key_reused") ring.reset();
      setUploadError(failure.message);
      setStage("failed");
      return;
    }
    await refreshAfterEncontro(queryClient);
    finish(true);
  };

  const lostChoice = () => {
    setProblem(null);
    if (!installment) {
      if (installments.length > 1) toField("installment", ENCONTRO_MESSAGES.installment);
      else setProblem({ message: TEXTS.conflict, action: "close" });
      return;
    }
    form.setValue("candidate", "");
    form.setValue("amount", null);
    toField("candidate", ENCONTRO_MESSAGES.candidate);
  };

  const confirm = async () => {
    if (!sent) return;
    if (!candidate || !installment) {
      lostChoice();
      return;
    }
    setProblem(null);
    const mine = { title_id: title.id, installment_number: installment.number, version: title.version };
    const other = {
      title_id: candidate.title_id,
      installment_number: candidate.installment_number,
      version: candidate.version,
    };
    const body: EncontroCreate = {
      purpose: "encontro",
      payable: kind === "payable" ? mine : other,
      receivable: kind === "payable" ? other : mine,
      amount: sent.amount,
      settled_on: sent.settled_on,
      reason: sent.reason,
    };
    let encontro: Encontro;
    try {
      encontro = await register.mutateAsync(body);
    } catch (error) {
      fail(error);
      return;
    }
    setSaved(encontro);
    void refreshAfterEncontro(queryClient);
    if (agreement.file) {
      await send(encontro);
      return;
    }
    finish(false);
  };

  const chooseFile = async (value: FileFieldValue) => {
    if (value === null) {
      setAgreement(NO_AGREEMENT);
      return;
    }
    if (!(value instanceof File)) {
      setAgreement({ ...NO_AGREEMENT, error: value.invalid });
      return;
    }
    if (namedLikeAPhoto(value) && value.size > PHOTO_MAX_BYTES) {
      setAgreement({ ...NO_AGREEMENT, error: TEXTS.photoTooLarge });
      return;
    }
    setAgreement({ ...NO_AGREEMENT, preparing: true });
    try {
      const prepared = await prepareUpload(value);
      setAgreement({ file: prepared.file, capturedAt: prepared.capturedAt, error: null, preparing: false });
    } catch (error) {
      setAgreement({
        ...NO_AGREEMENT,
        error: error instanceof DocumentPhotoError ? error.message : FILE_MESSAGES_NO_XML.type,
      });
    }
  };

  const refresh = async () => {
    setProblem(null);
    await Promise.all([
      queryClient.invalidateQueries({ queryKey: titleKeys.all }),
      queryClient.invalidateQueries({ queryKey: encontroKeys.candidates(title.id) }),
    ]);
    const fresh = queryClient.getQueryData<EncontroCandidate[]>(encontroKeys.candidates(title.id)) ?? [];
    const key = form.getValues("candidate");
    if (key !== "" && !fresh.some((each) => candidateKey(each) === key)) lostChoice();
  };

  const back = () => {
    setProblem(null);
    setStage("fill");
    window.setTimeout(() => form.setFocus("candidate"), 0);
  };

  const partner = title.partner_name ?? "";
  const sides: Sides | null =
    candidate && installment
      ? {
          [kind]: { description: title.description, installment: installment.number, open: installment.open },
          [kind === "payable" ? "receivable" : "payable"]: {
            description: candidate.description,
            installment: candidate.installment_number,
            open: candidate.open_amount,
          },
        } as Sides
      : null;

  if (stage === "failed" && saved) {
    return (
      <>
        <DialogHeader>
          <DialogTitle>{TEXTS.uploadFailedTitle}</DialogTitle>
          <DialogDescription className="sr-only">{TEXTS.uploadFailed}</DialogDescription>
        </DialogHeader>
        <Alert variant="warning" role="alert">
          <TriangleAlert aria-hidden="true" />
          <AlertDescription className="flex flex-col gap-1">
            <p>{TEXTS.uploadFailed}</p>
            {agreement.file ? (
              <p className="wrap-anywhere">{`${agreement.file.name} (${formatFileSize(agreement.file.size)})`}</p>
            ) : null}
            {uploadError ? <p>{uploadError}</p> : null}
          </AlertDescription>
        </Alert>
        <DialogFooter className="max-sm:flex-col-reverse max-sm:gap-2">
          <Button type="button" variant="outline" className="max-sm:h-11 max-sm:w-full" onClick={() => {
            onDone?.();
            onClose();
          }}>
            {TEXTS.finish}
          </Button>
          <Button ref={retryButton} type="button" className="max-sm:h-11 max-sm:w-full" onClick={() => void send(saved)}>
            {TEXTS.retry}
          </Button>
        </DialogFooter>
      </>
    );
  }

  const inReview = stage === "review" || stage === "sending";
  const closing = problem?.action === "close";
  const fieldsLocked = candidate === null;

  return (
    <>
      <DialogHeader>
        <DialogTitle className="wrap-anywhere">{inReview ? TEXTS.reviewTitle : TEXTS.title(partner)}</DialogTitle>
        <DialogDescription asChild>
          <div className="flex flex-col gap-4 wrap-anywhere">
            <span>
              {inReview
                ? TEXTS.title(partner)
                : installment
                  ? TEXTS.thisTitle(title.description, installment.number, installment.open)
                  : title.description}
            </span>
            {inReview && sent && sides ? (
              <div className="text-foreground">
                <ReviewView sides={sides} values={sent} agreement={agreement.file} />
              </div>
            ) : null}
          </div>
        </DialogDescription>
      </DialogHeader>
      <p className="sr-only" aria-live="polite">
        {stage === "review" ? TEXTS.stepTwo : stage === "sending" ? TEXTS.sending : ""}
      </p>
      {problem ? <ProblemAlert problem={problem} actionRef={problemAction} onRefresh={() => void refresh()} /> : null}
      <div hidden={inReview}>
        <form
          id={formId}
          noValidate
          className="flex flex-col gap-4"
          onSubmit={(event) => {
            event.stopPropagation();
            void form.handleSubmit((values) => {
              setProblem(null);
              setSent(values);
              setStage("review");
            })(event);
          }}
        >
          <fieldset disabled={busy} className="flex min-w-0 flex-col gap-4">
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
                      resetAmount(
                        installments.find((each) => String(each.number) === value),
                        candidate,
                      );
                    }}
                  >
                    <SelectTrigger
                      {...controlProps}
                      ref={field.ref}
                      className="w-full max-md:h-11 max-sm:min-h-11 max-sm:text-left max-sm:whitespace-normal max-sm:data-[size=default]:h-auto"
                    >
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
            <CandidatesField
              id={groupId}
              form={form}
              kind={kind}
              candidates={candidates}
              isOwner={isOwner}
              onChoose={(key) =>
                resetAmount(installment, candidates.find((each) => candidateKey(each) === key) ?? null)
              }
            />
            <fieldset disabled={fieldsLocked} className="flex min-w-0 flex-col gap-4">
              <div className="flex flex-col gap-1 sm:flex-row sm:items-start sm:gap-2">
                <FormField
                  control={form.control}
                  name="amount"
                  label={TEXTS.amount}
                  description={maxAmount !== null ? TEXTS.amountHelper(maxAmount) : undefined}
                  className="flex-1"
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
                <Button
                  type="button"
                  variant="link"
                  className="self-start max-sm:h-11 sm:mt-6"
                  onClick={() => {
                    if (maxAmount !== null) form.setValue("amount", maxAmount, { shouldValidate: true });
                  }}
                >
                  {TEXTS.all}
                </Button>
              </div>
              <div className="flex flex-col gap-1 sm:flex-row sm:items-start sm:gap-2">
                <FormField
                  control={form.control}
                  name="date"
                  label={TEXTS.date}
                  description={floor ? TEXTS.dateFloor(floor) : undefined}
                  className="flex-1"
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
                <Button
                  type="button"
                  variant="link"
                  className="self-start max-sm:h-11 sm:mt-6"
                  onClick={() => form.setValue("date", today, { shouldValidate: true, shouldDirty: true })}
                >
                  {TEXTS.today}
                </Button>
              </div>
              <NotChargedReasonField
                control={form.control}
                name="reason"
                label={TEXTS.reason}
                helper={TEXTS.reasonHelper}
                value={reason}
                touched={false}
              />
              <AgreementField agreement={agreement} disabled={busy || fieldsLocked} onChoose={(value) => void chooseFile(value)} />
            </fieldset>
          </fieldset>
        </form>
      </div>
      <DialogFooter className="max-sm:flex-col-reverse max-sm:gap-2">
        {closing ? (
          <Button type="button" variant="outline" className="max-sm:h-11 max-sm:w-full" onClick={onClose}>
            {TEXTS.close}
          </Button>
        ) : inReview ? (
          <>
            <Button
              ref={backButton}
              type="button"
              variant="outline"
              disabled={busy}
              className="max-sm:h-11 max-sm:w-full"
              onClick={back}
            >
              {TEXTS.back}
            </Button>
            <PendingButton
              type="button"
              pending={busy}
              pendingLabel={stage === "sending" ? TEXTS.sending : TEXTS.registering}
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
            <Button type="submit" form={formId} disabled={agreement.preparing} className="max-sm:h-11 max-sm:w-full">
              {TEXTS.check}
            </Button>
          </>
        )}
      </DialogFooter>
    </>
  );
}

function CandidatesSkeleton() {
  return (
    <div className="flex flex-col gap-2" aria-busy="true">
      <span className="sr-only">{TEXTS.loading}</span>
      <Skeleton className="h-16" />
      <Skeleton className="h-16" />
      <Skeleton className="h-16" />
    </div>
  );
}

function CandidatesRefusal({ error, partnerId, onClose }: { error: unknown; partnerId: string | null; onClose: () => void }) {
  const canSeeShareholder = useCan("shareholder_account:read");
  const shareholder = isApiError(error) && error.code === "encontro_shareholder";
  const message =
    isApiError(error) && error.code === "encontro_partner_purged"
      ? TEXTS.partnerPurged
      : isApiError(error) && error.status === 403 && !isOwnerRefusal(error.message)
        ? TEXTS.forbidden
        : errorMessage(error);
  return (
    <>
      <Alert variant="destructive" role="alert">
        <CircleAlert aria-hidden="true" />
        <AlertDescription className="flex flex-col items-start gap-2">
          <p>{message}</p>
          {shareholder && partnerId && canSeeShareholder ? (
            <Link href={`${SHAREHOLDER_POSITIONS_PATH}/${partnerId}`} className="font-medium">
              {TEXTS.seeShareholder}
            </Link>
          ) : null}
        </AlertDescription>
      </Alert>
      <DialogFooter>
        <Button type="button" variant="outline" className="max-sm:h-11 max-sm:w-full" onClick={onClose}>
          {TEXTS.close}
        </Button>
      </DialogFooter>
    </>
  );
}

function isRefusal(error: unknown): boolean {
  return isApiError(error) && (error.status === 422 || error.status === 403 || error.status === 404);
}

export function EncontroDialog({
  titleId,
  onOpenChange,
  onDone,
  onCloseAutoFocus,
}: {
  titleId: string | null;
  onOpenChange: (open: boolean) => void;
  onDone?: () => void;
  onCloseAutoFocus?: (event: Event) => void;
}) {
  const open = titleId !== null;
  const title = useTitle(titleId ?? "", { enabled: open });
  const candidates = useEncontroCandidates(titleId ?? "", { enabled: open });
  const register = useRegisterEncontro();
  const [busy, setBusy] = useState(false);
  const returnFocus = useReturnFocus(onCloseAutoFocus);
  const [session, setSession] = useState(0);
  const [wasOpen, setWasOpen] = useState(open);
  if (open !== wasOpen) {
    setWasOpen(open);
    if (open) setSession((count) => count + 1);
  }
  const data: EncontroTitle | null = title.data && title.data.id === titleId ? title.data : null;
  const kind = data && isTitleKind(data.kind) ? data.kind : null;
  const close = () => onOpenChange(false);
  const heading = data?.partner_name ? TEXTS.title(data.partner_name) : ENCONTRO_LABEL;

  let body: ReactNode;
  if (data && kind && data.can_encontro === false) {
    body = <CandidatesRefusal error={new Error(TEXTS.cannotEncontro)} partnerId={null} onClose={close} />;
  } else if (candidates.isError && isRefusal(candidates.error)) {
    body = <CandidatesRefusal error={candidates.error} partnerId={data?.partner_id ?? null} onClose={close} />;
  } else if (title.isError || candidates.isError) {
    const error = title.error ?? candidates.error;
    body = (
      <ErrorAlert
        message={errorMessage(error)}
        onRetry={() => {
          if (title.isError) void title.refetch();
          if (candidates.isError) void candidates.refetch();
        }}
      />
    );
  } else if (data && kind && candidates.data && candidates.data.length === 0) {
    body = (
      <>
        <EmptyState
          icon={ArrowLeftRight}
          headingLevel={3}
          title={TEXTS.emptyTitle}
          description={TEXTS.emptyText[kind](data.partner_name ?? "")}
        />
        <DialogFooter>
          <Button type="button" variant="outline" className="max-sm:h-11 max-sm:w-full" onClick={close}>
            {TEXTS.close}
          </Button>
        </DialogFooter>
      </>
    );
  } else if (data && kind && candidates.data) {
    body = (
      <EncontroFlow
        key={session}
        title={data}
        kind={kind}
        candidates={candidates.data}
        register={register}
        onBusy={setBusy}
        onClose={close}
        onDone={onDone}
      />
    );
  } else {
    body = <CandidatesSkeleton />;
  }

  const ownHeader = data && kind && candidates.data && candidates.data.length > 0 && data.can_encontro !== false && !candidates.isError;

  return (
    <Dialog
      open={open}
      onOpenChange={(next) => {
        if (busy && !next) return;
        onOpenChange(next);
      }}
    >
      <DialogContent
        className="max-h-[calc(100dvh-2rem)] overflow-y-auto max-sm:max-w-[calc(100%-2rem)] sm:max-w-lg"
        onOpenAutoFocus={(event) => {
          returnFocus.onOpenAutoFocus();
          const radio = (event.currentTarget as HTMLElement | null)?.querySelector<HTMLElement>(
            "[role='radio']:not([disabled])",
          );
          if (!radio) return;
          event.preventDefault();
          radio.focus();
        }}
        onCloseAutoFocus={returnFocus.onCloseAutoFocus}
        onEscapeKeyDown={(event) => {
          if (busy) event.preventDefault();
        }}
        onInteractOutside={(event) => {
          if (busy) event.preventDefault();
        }}
      >
        {ownHeader ? null : (
          <DialogHeader>
            <DialogTitle className="wrap-anywhere">{heading}</DialogTitle>
            <DialogDescription>
              {data ? TEXTS.thisTitle(data.description, openInstallmentsOf(data)[0]?.number ?? 1, data.open_amount) : TEXTS.loading}
            </DialogDescription>
          </DialogHeader>
        )}
        {body}
      </DialogContent>
    </Dialog>
  );
}

