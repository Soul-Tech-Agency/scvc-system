"use client";

import { useId, useState } from "react";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { ErrorAlert } from "@/components/shared/error-state";
import { Money } from "@/components/shared/formatted-values";
import { PendingButton } from "@/components/shared/pending-button";
import { Button } from "@/components/ui/button";
import { Table, TableBody, TableCaption, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { errorMessage } from "@/lib/api/api-error";
import { notify } from "@/lib/notify";

import { useApplyFunrural, useSimulateFunrural } from "../api/period-close";
import type { FunruralGuide, KeptGuide } from "../lib/funrural";
import { FUNRURAL_TEXTS } from "../lib/texts";

const CODES = ["recompute_plan_changed", "recompute_too_large", "conflict", "invalid", "not_found", "forbidden", "network"];

function GuideTable({
  caption,
  before,
  after,
  guides,
}: {
  caption: string;
  before: string;
  after: string;
  guides: (FunruralGuide | KeptGuide)[];
}) {
  const withReason = guides.some((guide) => "reason" in guide);
  return (
    <Table>
      <TableCaption className="sr-only">{caption}</TableCaption>
      <TableHeader>
        <TableRow>
          <TableHead>{FUNRURAL_TEXTS.guide}</TableHead>
          <TableHead className="text-right">{before}</TableHead>
          <TableHead className="text-right">{after}</TableHead>
          <TableHead className="text-right">{FUNRURAL_TEXTS.difference}</TableHead>
          {withReason ? <TableHead>{FUNRURAL_TEXTS.reason}</TableHead> : null}
        </TableRow>
      </TableHeader>
      <TableBody>
        {guides.map((guide) => (
          <TableRow key={guide.key}>
            <TableCell>{FUNRURAL_TEXTS.guideName(guide.tax, guide.month)}</TableCell>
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
                {FUNRURAL_TEXTS.keptReason(guide.reason, guide.settled)}
              </TableCell>
            ) : null}
          </TableRow>
        ))}
      </TableBody>
    </Table>
  );
}

export function FunruralRecompute({ month }: { month: string }) {
  const titleId = useId();
  const simulate = useSimulateFunrural();
  const apply = useApplyFunrural();
  const [confirming, setConfirming] = useState(false);
  const preview = simulate.data;
  const canApply = preview != null && preview.planDigest !== null;

  return (
    <section aria-labelledby={titleId} className="flex flex-col gap-3">
      <h2 id={titleId} className="text-lg font-semibold">
        {FUNRURAL_TEXTS.title}
      </h2>
      <p className="max-w-prose text-sm text-muted-foreground">{FUNRURAL_TEXTS.intro}</p>
      <PendingButton
        type="button"
        variant="outline"
        className="self-start max-md:h-11 max-md:w-full"
        pending={simulate.isPending}
        pendingLabel={FUNRURAL_TEXTS.simulating}
        onClick={() => simulate.mutate(month)}
      >
        {FUNRURAL_TEXTS.simulate}
      </PendingButton>
      {simulate.isError ? <ErrorAlert message={errorMessage(simulate.error)} onRetry={() => simulate.mutate(month)} /> : null}
      <div role="status" className="flex flex-col gap-3 empty:hidden">
        {preview && preview.changed.length === 0 && (canApply || preview.kept.length === 0) ? (
          <p className="text-sm">{canApply ? FUNRURAL_TEXTS.onlyPurchases : FUNRURAL_TEXTS.nothing}</p>
        ) : null}
        {preview && preview.changed.length > 0 ? (
          <>
            <h3 className="font-medium">{FUNRURAL_TEXTS.changedCaption}</h3>
            <GuideTable
              caption={FUNRURAL_TEXTS.changedCaption}
              before={FUNRURAL_TEXTS.before}
              after={FUNRURAL_TEXTS.after}
              guides={preview.changed}
            />
          </>
        ) : null}
        {preview && preview.kept.length > 0 ? (
          <>
            <h3 className="font-medium">{FUNRURAL_TEXTS.keptCaption}</h3>
            <p className="max-w-prose text-sm text-muted-foreground">{FUNRURAL_TEXTS.keptIntro}</p>
            <GuideTable
              caption={FUNRURAL_TEXTS.keptCaption}
              before={FUNRURAL_TEXTS.today}
              after={FUNRURAL_TEXTS.expected}
              guides={preview.kept}
            />
          </>
        ) : null}
      </div>
      {canApply ? (
        <Button type="button" className="self-start max-md:h-11 max-md:w-full" onClick={() => setConfirming(true)}>
          {FUNRURAL_TEXTS.apply}
        </Button>
      ) : null}
      <ConfirmDialog
        open={confirming}
        onOpenChange={setConfirming}
        variant="default"
        title={FUNRURAL_TEXTS.confirmTitle}
        description={FUNRURAL_TEXTS.confirmBody(preview?.changed ?? [], month)}
        confirmLabel={FUNRURAL_TEXTS.apply}
        pendingLabel={FUNRURAL_TEXTS.applying}
        codes={CODES}
        onConfirm={async () => {
          if (!preview) return;
          await apply.mutateAsync(preview);
          notify.success(FUNRURAL_TEXTS.applied);
          simulate.reset();
        }}
      />
    </section>
  );
}
