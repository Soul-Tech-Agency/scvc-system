"use client";

import { LayoutDashboard, Lock } from "lucide-react";
import Link from "next/link";

import { EmptyState } from "@/components/shared/empty-state";
import { ErrorAlert } from "@/components/shared/error-state";
import { PendingButton } from "@/components/shared/pending-button";
import { Button } from "@/components/ui/button";

import { useCatalog } from "../api/dashboard";
import { NEW_CARD_PATH } from "../lib/paths";
import { ADD_CARD, CATALOG_FAILED, EMPTY, NOTHING_TO_READ, SUGGESTIONS } from "../lib/texts";

export function EmptyPanel({ suggesting, onSuggest }: { suggesting: boolean; onSuggest: () => void }) {
  const catalog = useCatalog();

  if (catalog.data?.metrics.length === 0) {
    return (
      <EmptyState
        icon={Lock}
        title={NOTHING_TO_READ.title}
        description={NOTHING_TO_READ.description}
        headingLevel={3}
        className="border"
      />
    );
  }

  const blocked = suggesting || !catalog.data;
  return (
    <div className="flex flex-col gap-4" aria-busy={suggesting || undefined}>
      {catalog.isError ? (
        <ErrorAlert message={CATALOG_FAILED} onRetry={() => void catalog.refetch()} />
      ) : null}
      <EmptyState
        icon={LayoutDashboard}
        title={EMPTY.title}
        description={EMPTY.description}
        headingLevel={3}
        className="border"
        action={
          <>
            <div className="flex w-full flex-col justify-center gap-2 sm:flex-row">
              <PendingButton
                type="button"
                className="max-md:h-11"
                pending={suggesting}
                pendingLabel={SUGGESTIONS.pending}
                disabled={blocked}
                onClick={onSuggest}
              >
                {EMPTY.suggest}
              </PendingButton>
              {blocked ? (
                <Button type="button" variant="outline" className="max-md:h-11" disabled>
                  {ADD_CARD}
                </Button>
              ) : (
                <Button asChild variant="outline" className="max-md:h-11">
                  <Link href={NEW_CARD_PATH}>{ADD_CARD}</Link>
                </Button>
              )}
            </div>
            <p className="text-sm text-muted-foreground">{EMPTY.help}</p>
          </>
        }
      />
    </div>
  );
}
