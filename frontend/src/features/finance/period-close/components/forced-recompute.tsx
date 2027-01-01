"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { Plus } from "lucide-react";
import { useEffect, useId, useRef } from "react";
import { useForm } from "react-hook-form";

import { ErrorAlert } from "@/components/shared/error-state";
import { Form } from "@/components/shared/form";
import { FormField } from "@/components/shared/form-field";
import { Money } from "@/components/shared/formatted-values";
import { StatusBadge } from "@/components/shared/status-badge";
import { SubmitButton } from "@/components/shared/submit-button";
import { TextLink } from "@/components/shared/text-link";
import { Button } from "@/components/ui/button";
import { Table, TableBody, TableCaption, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { Textarea } from "@/components/ui/textarea";
import { errorMessage, isApiError } from "@/lib/api/api-error";
import type { ApiErrorOptions } from "@/lib/form-errors";
import { shortText } from "@/lib/short-text";
import { cn } from "@/lib/utils";

import { monthWithholdingsPath } from "../../lib/withholdings";
import { useSimulateForcedFunrural, type ForcedSimulation, type FunruralSimulation } from "../api/period-close";
import type { PlanGuide } from "../lib/funrural";
import { FORCED_TEXTS, FUNRURAL_TEXTS } from "../lib/texts";
import { forcedReasonSchema, type ForcedReasonInput, type ForcedReasonValues } from "../schemas/period-close-schemas";

const API_ERRORS: ApiErrorOptions<ForcedReasonInput> = { fallback: "none" };
const SCROLLS_ABOVE = 5;

export type ForcedStep = {
  base: FunruralSimulation;
  view: "offer" | "reason" | "result";
  note: string;
  result?: ForcedSimulation;
  again?: boolean;
};

export function TogetherNote({ month }: { month: string }) {
  return (
    <p className="text-sm">
      {FORCED_TEXTS.together}{" "}
      <TextLink href={monthWithholdingsPath(`${month}-01`)}>{FORCED_TEXTS.monthLink(month)}</TextLink>
    </p>
  );
}

function ResultHeading() {
  const heading = useRef<HTMLHeadingElement>(null);
  useEffect(() => heading.current?.focus(), []);
  return (
    <h3 ref={heading} tabIndex={-1} className="font-medium outline-none">
      {FORCED_TEXTS.title}
    </h3>
  );
}

function ReasonField({
  step,
  onBack,
  onSimulated,
}: {
  step: ForcedStep;
  onBack: () => void;
  onSimulated: (result: ForcedSimulation) => void;
}) {
  const formId = useId();
  const simulate = useSimulateForcedFunrural();
  const form = useForm<ForcedReasonInput, unknown, ForcedReasonValues>({
    resolver: zodResolver(forcedReasonSchema),
    defaultValues: { note: step.note },
  });
  const onTheForm = isApiError(simulate.error) && simulate.error.code === "invalid";

  const retry = () => {
    const element = document.getElementById(formId);
    if (element instanceof HTMLFormElement) element.requestSubmit();
  };

  return (
    <Form
      id={formId}
      form={form}
      onSubmit={async ({ note }) => {
        const { purchaseIds, companyId } = step.base;
        onSimulated(await simulate.mutateAsync({ purchaseIds, companyId, note }));
      }}
      apiErrors={API_ERRORS}
      warnOnLeave={false}
      className="max-w-prose gap-3"
    >
      <FormField
        control={form.control}
        name="note"
        label={FORCED_TEXTS.reasonLabel}
        description={FORCED_TEXTS.reasonHelp}
        render={({ field, controlProps }) => (
          <Textarea {...controlProps} {...field} rows={3} autoComplete="off" autoFocus={!step.again} />
        )}
      />
      {simulate.isError && !onTheForm ? (
        <ErrorAlert message={errorMessage(simulate.error)} onRetry={retry} />
      ) : null}
      <div className="flex gap-2 max-md:flex-col">
        <SubmitButton
          variant="outline"
          className="max-md:h-11"
          pendingLabel={FUNRURAL_TEXTS.simulating}
          autoFocus={step.again}
        >
          {FORCED_TEXTS.simulate}
        </SubmitButton>
        <Button
          type="button"
          variant="ghost"
          className="max-md:h-11"
          disabled={simulate.isPending}
          onClick={onBack}
        >
          {FORCED_TEXTS.back}
        </Button>
      </div>
    </Form>
  );
}

function FiguresTable({ guide, name }: { guide: PlanGuide; name: string }) {
  return (
    <Table>
      <TableCaption className="sr-only">{name}</TableCaption>
      <TableHeader>
        <TableRow>
          <TableCell />
          <TableHead scope="col" className="text-right">
            {FUNRURAL_TEXTS.before}
          </TableHead>
          <TableHead scope="col" className="text-right">
            {FUNRURAL_TEXTS.after}
          </TableHead>
        </TableRow>
      </TableHeader>
      <TableBody>
        {FORCED_TEXTS.figures.map(([key, label]) => (
          <TableRow key={key}>
            <TableHead scope="row" className="font-normal">
              {label}
            </TableHead>
            <TableCell className="text-right">
              <Money value={guide.before[key]} />
            </TableCell>
            <TableCell className="text-right">
              <Money
                value={guide.after[key]}
                className={guide.before[key] === guide.after[key] ? undefined : "font-medium"}
              />
            </TableCell>
          </TableRow>
        ))}
      </TableBody>
    </Table>
  );
}

function ForcedResult({
  result,
  applyLabel,
  onApply,
  onChangeReason,
  onBack,
}: {
  result: ForcedSimulation;
  applyLabel: string;
  onApply: () => void;
  onChangeReason: () => void;
  onBack: () => void;
}) {
  const id = useId();
  const keyOf = (guide: PlanGuide) => `${guide.tax_id}|${guide.month}|${guide.number}`;

  return (
    <>
      <div className="flex flex-wrap items-center gap-2 text-sm">
        <p className="min-w-0 wrap-anywhere">{FORCED_TEXTS.reasonLine(shortText(result.note))}</p>
        <Button type="button" variant="outline" size="sm" className="max-md:h-11" onClick={onChangeReason}>
          {FORCED_TEXTS.changeReason}
        </Button>
      </div>
      {result.changed.length > 0 ? (
        <>
          <h4 id={`${id}-changed`} className="font-medium">
            {FUNRURAL_TEXTS.changedCaption}
          </h4>
          <ul aria-labelledby={`${id}-changed`} className="divide-y surface">
            {result.changed.map((guide) => {
              const name = FORCED_TEXTS.guideName(guide);
              return (
                <li key={keyOf(guide)} className="flex flex-col gap-2 p-3">
                  <div className="flex flex-wrap items-center gap-2">
                    <span className="font-medium wrap-anywhere">{name}</span>
                    {guide.title_id === null ? (
                      <StatusBadge variant="outline" icon={Plus} label={FORCED_TEXTS.opens} />
                    ) : null}
                  </div>
                  <FiguresTable guide={guide} name={name} />
                  {guide.title_id === null ? (
                    <p className="text-sm text-muted-foreground">{FORCED_TEXTS.opensDue}</p>
                  ) : null}
                </li>
              );
            })}
          </ul>
        </>
      ) : null}
      {result.kept.length > 0 || result.periodClosed ? (
        <h4 id={`${id}-kept`} className="font-medium">
          {FUNRURAL_TEXTS.keptCaption}
        </h4>
      ) : null}
      {result.periodClosed ? <p className="text-sm">{FORCED_TEXTS.periodClosed}</p> : null}
      {result.kept.length > 0 ? (
        <ul aria-labelledby={`${id}-kept`} className="divide-y surface">
          {result.kept.map((guide) => (
            <li key={keyOf(guide)} className="flex flex-col gap-1 p-3 text-sm">
              <span className="font-medium wrap-anywhere">{FORCED_TEXTS.guideName(guide)}</span>
              <p>{FORCED_TEXTS.heldAmount(guide.held)}</p>
              {guide.notice ? <p>{guide.notice}</p> : null}
              {guide.together ? <TogetherNote month={guide.month.slice(0, 7)} /> : null}
            </li>
          ))}
        </ul>
      ) : null}
      <div className="flex gap-2 max-md:flex-col">
        {result.planDigest !== null ? (
          <Button type="button" className="max-md:h-11" onClick={onApply}>
            {applyLabel}
          </Button>
        ) : null}
        <Button type="button" variant="ghost" className="max-md:h-11" onClick={onBack}>
          {FORCED_TEXTS.backToNormal}
        </Button>
      </div>
    </>
  );
}

export function ForcedRecompute({
  step,
  onStep,
  onApply,
  applyLabel,
  onlyPurchases,
}: {
  step: ForcedStep;
  onStep: (step: ForcedStep) => void;
  onApply: () => void;
  applyLabel: string;
  onlyPurchases: string;
}) {
  const { base, view, note, result } = step;
  const back = () => onStep({ base, view: "offer", note, again: true });

  return (
    <div className="flex flex-col gap-3">
      {result ? <ResultHeading /> : null}
      <p role="status" className="text-sm empty:sr-only">
        {result ? FORCED_TEXTS.summary(result, onlyPurchases) : null}
      </p>
      {view === "offer" ? (
        <>
          <p className="max-w-prose text-sm text-muted-foreground">{FORCED_TEXTS.offer}</p>
          <Button
            type="button"
            variant="outline"
            className="self-start max-md:h-11 max-md:w-full"
            autoFocus={step.again}
            onClick={() => onStep({ base, view: "reason", note })}
          >
            {FORCED_TEXTS.open}
          </Button>
        </>
      ) : null}
      {view === "reason" ? (
        <ReasonField
          step={step}
          onBack={back}
          onSimulated={(simulated) => onStep({ base, view: "result", note: simulated.note, result: simulated })}
        />
      ) : null}
      {result ? (
        <ForcedResult
          result={result}
          applyLabel={applyLabel}
          onApply={onApply}
          onChangeReason={() => onStep({ base, view: "reason", note: result.note })}
          onBack={back}
        />
      ) : null}
    </div>
  );
}

export function ForcedChanges({ changed }: { changed: PlanGuide[] }) {
  const scrolls = changed.length > SCROLLS_ABOVE;
  return (
    <div className="flex flex-col gap-3 text-sm">
      <ul
        aria-label={FUNRURAL_TEXTS.changedCaption}
        tabIndex={scrolls ? 0 : undefined}
        className={cn(
          "list-disc pl-5",
          scrolls &&
            "max-h-60 overflow-y-auto rounded-sm focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none",
        )}
      >
        {changed.map((guide) => (
          <li key={`${guide.tax_id}|${guide.month}|${guide.number}`} className="wrap-anywhere">
            {FORCED_TEXTS.confirmLine(guide)}
          </li>
        ))}
      </ul>
      <p>{FORCED_TEXTS.confirmEnd}</p>
    </div>
  );
}
