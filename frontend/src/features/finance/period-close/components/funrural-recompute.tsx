"use client";

import { useId, useRef, useState, type RefObject } from "react";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { ErrorAlert } from "@/components/shared/error-state";
import { Money } from "@/components/shared/formatted-values";
import { PendingButton } from "@/components/shared/pending-button";
import { Button } from "@/components/ui/button";
import { Table, TableBody, TableCaption, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { errorMessage, isApiError } from "@/lib/api/api-error";
import { notify } from "@/lib/notify";
import { useMediaQuery } from "@/lib/use-media-query";

import { useApplyFunrural, useSimulateFunrural } from "../api/period-close";
import type { FunruralGuide, KeptGuide, RecomputeTarget } from "../lib/funrural";
import { FORCED_TEXTS, FUNRURAL_TEXTS, TAX_MONTH_TEXTS } from "../lib/texts";
import { ForcedChanges, ForcedRecompute, TogetherNote, type ForcedStep } from "./forced-recompute";

const PLAN_CHANGED = "recompute_plan_changed";
const CODES = [
  PLAN_CHANGED,
  "recompute_too_large",
  "period_closed",
  "conflict",
  "invalid",
  "not_found",
  "forbidden",
  "network",
];

type RecomputeTexts = typeof FUNRURAL_TEXTS | typeof TAX_MONTH_TEXTS;

type RecomputeProps = {
  target: RecomputeTarget;
  texts: RecomputeTexts;
  simulate: ReturnType<typeof useSimulateFunrural>;
};

function KeptWhy({ guide, texts }: { guide: KeptGuide; texts: RecomputeTexts }) {
  return (
    <>
      {guide.notice ?? texts.keptReason(guide.reason, guide.settled)}
      {guide.together ? <TogetherNote month={guide.month} /> : null}
    </>
  );
}

function GuideTable({
  caption,
  before,
  after,
  guides,
  texts,
}: {
  caption: string;
  before: string;
  after: string;
  guides: (FunruralGuide | KeptGuide)[];
  texts: RecomputeTexts;
}) {
  const isDesktop = useMediaQuery("(min-width: 768px)", true);
  const withReason = guides.some((guide) => "reason" in guide);

  if (!isDesktop) {
    return (
      <ul aria-label={caption} className="divide-y surface">
        {guides.map((guide) => (
          <li key={guide.key} className="flex flex-col gap-1 p-3">
            <span className="font-medium wrap-anywhere">{texts.guideName(guide.tax, guide.month)}</span>
            <dl className="grid grid-cols-[auto_1fr] gap-x-4 gap-y-1 text-sm">
              <dt>{before}</dt>
              <dd className="text-right">
                <Money value={guide.before} />
              </dd>
              <dt>{after}</dt>
              <dd className="text-right">
                <Money value={guide.after} />
              </dd>
              <dt>{texts.difference}</dt>
              <dd className="text-right">
                <Money value={guide.after - guide.before} />
              </dd>
              {"reason" in guide ? (
                <>
                  <dt>{texts.reason}</dt>
                  <dd>
                    <KeptWhy guide={guide} texts={texts} />
                  </dd>
                </>
              ) : null}
            </dl>
          </li>
        ))}
      </ul>
    );
  }

  return (
    <Table>
      <TableCaption className="sr-only">{caption}</TableCaption>
      <TableHeader>
        <TableRow>
          <TableHead>{texts.guide}</TableHead>
          <TableHead className="text-right">{before}</TableHead>
          <TableHead className="text-right">{after}</TableHead>
          <TableHead className="text-right">{texts.difference}</TableHead>
          {withReason ? <TableHead>{texts.reason}</TableHead> : null}
        </TableRow>
      </TableHeader>
      <TableBody>
        {guides.map((guide) => (
          <TableRow key={guide.key}>
            <TableCell>{texts.guideName(guide.tax, guide.month)}</TableCell>
            <TableCell className="text-right">
              <Money value={guide.before} />
            </TableCell>
            <TableCell className="text-right">
              <Money value={guide.after} />
            </TableCell>
            <TableCell className="text-right">
              <Money value={guide.after - guide.before} />
            </TableCell>
            {"reason" in guide ? (
              <TableCell className="whitespace-normal">
                <KeptWhy guide={guide} texts={texts} />
              </TableCell>
            ) : null}
          </TableRow>
        ))}
      </TableBody>
    </Table>
  );
}

export function SimulateButton({ target, texts, simulate }: RecomputeProps) {
  return (
    <PendingButton
      type="button"
      variant="outline"
      className="self-start text-foreground max-md:h-11 max-md:w-full"
      pending={simulate.isPending}
      pendingLabel={texts.simulating}
      onClick={() => simulate.mutate(target)}
    >
      {texts.simulate}
    </PendingButton>
  );
}

export function SimulationResult({
  target,
  texts,
  simulate,
  month,
  focusAfter,
  corrected = false,
}: RecomputeProps & { month: string; focusAfter?: RefObject<HTMLElement | null>; corrected?: boolean }) {
  const apply = useApplyFunrural();
  const applied = useRef(false);
  const [confirming, setConfirming] = useState(false);
  const planChanged = useRef(false);
  const [lastStep, setLastStep] = useState<ForcedStep | null>(null);
  const simulated = simulate.data;
  const step: ForcedStep | null = !simulated?.canForce
    ? null
    : lastStep?.base === simulated
      ? lastStep
      : { base: simulated, view: "offer", note: "" };
  const forced = step?.result;
  const preview = forced ? undefined : simulated;
  const canApply = preview != null && preview.planDigest !== null;

  const finish = () => {
    simulate.reset();
    planChanged.current = false;
    applied.current = forced !== undefined || "purchaseId" in target;
  };

  const focusOnce = (event: Event) => {
    if (planChanged.current && step && forced) {
      planChanged.current = false;
      event.preventDefault();
      setLastStep({ base: step.base, view: "reason", note: forced.note, again: true });
      return;
    }
    if (!applied.current) return;
    applied.current = false;
    if (!focusAfter?.current) return;
    event.preventDefault();
    focusAfter.current.focus();
  };

  return (
    <>
      {simulate.isError ? (
        <ErrorAlert message={errorMessage(simulate.error)} onRetry={() => simulate.mutate(target)} />
      ) : null}
      <div role="status" className="flex flex-col gap-3 empty:sr-only">
        {preview && preview.changed.length === 0 && (canApply || preview.kept.length === 0) ? (
          <p className="text-sm">{canApply ? texts.onlyPurchases : texts.nothing}</p>
        ) : null}
        {preview && preview.changed.length > 0 ? (
          <>
            <h3 className="font-medium">{texts.changedCaption}</h3>
            <GuideTable
              caption={texts.changedCaption}
              before={texts.before}
              after={texts.after}
              guides={preview.changed}
              texts={texts}
            />
          </>
        ) : null}
        {preview && preview.kept.length > 0 ? (
          <>
            <h3 className="font-medium">{texts.keptCaption}</h3>
            <p className="max-w-prose text-sm text-muted-foreground">{texts.keptIntro}</p>
            <GuideTable
              caption={texts.keptCaption}
              before={texts.today}
              after={texts.expected}
              guides={preview.kept}
              texts={texts}
            />
          </>
        ) : null}
      </div>
      {step ? (
        <ForcedRecompute
          step={step}
          onStep={setLastStep}
          onApply={() => setConfirming(true)}
          applyLabel={texts.apply}
          onlyPurchases={texts.onlyPurchases}
        />
      ) : null}
      {canApply ? (
        <Button type="button" className="self-start max-md:h-11 max-md:w-full" onClick={() => setConfirming(true)}>
          {texts.apply}
        </Button>
      ) : null}
      <ConfirmDialog
        open={confirming}
        onOpenChange={(open) => {
          setConfirming(open);
          if (!open && corrected) finish();
        }}
        variant="default"
        title={forced ? FORCED_TEXTS.confirmTitle : texts.confirmTitle}
        description={
          !forced
            ? texts.confirmBody(preview?.changed ?? [], month)
            : forced.changed.length > 0
              ? FORCED_TEXTS.confirmIntro(forced.changed.length)
              : `${FORCED_TEXTS.summary(forced, texts.onlyPurchases)} ${FORCED_TEXTS.confirmEnd}`
        }
        notice={forced && forced.changed.length > 0 ? <ForcedChanges changed={forced.changed} /> : null}
        noticeDescribes
        confirmLabel={texts.apply}
        pendingLabel={texts.applying}
        codes={CODES}
        codeHints={forced ? { period_closed: FORCED_TEXTS.todayClosed } : undefined}
        onError={(error) => {
          planChanged.current = forced !== undefined && isApiError(error) && error.code === PLAN_CHANGED;
        }}
        onConfirm={async () => {
          const simulation = forced ?? preview;
          if (!simulation) return;
          await apply.mutateAsync(simulation);
          notify.success(texts.applied);
          finish();
        }}
        onCloseAutoFocus={focusOnce}
      />
    </>
  );
}

export function FunruralRecompute({ month, reopened }: { month: string; reopened: boolean }) {
  const titleId = useId();
  const heading = useRef<HTMLHeadingElement>(null);
  const simulate = useSimulateFunrural();
  const recompute = { target: { month }, texts: FUNRURAL_TEXTS, simulate };

  return (
    <section aria-labelledby={titleId} className="flex flex-col gap-3">
      <h2 id={titleId} ref={heading} tabIndex={-1} className="text-lg font-semibold outline-none">
        {FUNRURAL_TEXTS.title}
      </h2>
      <p className="max-w-prose text-sm text-muted-foreground">
        {reopened ? FUNRURAL_TEXTS.introReopened : FUNRURAL_TEXTS.introOpen}
      </p>
      <SimulateButton {...recompute} />
      <SimulationResult {...recompute} month={month} focusAfter={heading} />
    </section>
  );
}
