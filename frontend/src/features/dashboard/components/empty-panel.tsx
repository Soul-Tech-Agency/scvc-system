"use client";

import { LayoutDashboard, Lock } from "lucide-react";
import Link from "next/link";

import { EmptyState } from "@/components/shared/empty-state";
import { ErrorAlert } from "@/components/shared/error-state";
import { Button } from "@/components/ui/button";

import { NEW_CARD_PATH } from "../lib/paths";
import { ADD_CARD, NOTHING_TO_READ, PANEL, READY } from "../lib/texts";
import { DashboardGridSkeleton } from "./dashboard-grid";

export type EmptyPanelState = "no_permission" | "preparing" | "failed" | "no_values" | "removed";

function AddCard() {
  return (
    <Button asChild variant="outline" className="max-md:h-11">
      <Link href={NEW_CARD_PATH}>{ADD_CARD}</Link>
    </Button>
  );
}

export function EmptyPanel({ state, onPrepare }: { state: EmptyPanelState; onPrepare: () => void }) {
  if (state === "no_permission") {
    return <EmptyState icon={Lock} {...NOTHING_TO_READ} headingLevel={3} className="border" />;
  }
  if (state === "preparing") {
    return (
      <div aria-hidden="true" className="flex flex-col gap-4">
        <p className="text-sm text-muted-foreground">{READY.pending}</p>
        <DashboardGridSkeleton />
      </div>
    );
  }
  if (state === "failed") {
    return (
      <div className="flex flex-col items-start gap-4">
        <ErrorAlert message={READY.failed} onRetry={onPrepare} />
        <AddCard />
      </div>
    );
  }
  return (
    <EmptyState
      icon={LayoutDashboard}
      {...(state === "removed" ? READY.removed : READY.noValues)}
      headingLevel={3}
      className="border"
      action={
        <div className="flex w-full flex-col justify-center gap-2 sm:flex-row">
          {state === "removed" ? (
            <Button type="button" className="max-md:h-11" onClick={onPrepare}>
              {PANEL.restore}
            </Button>
          ) : null}
          <AddCard />
        </div>
      }
    />
  );
}
