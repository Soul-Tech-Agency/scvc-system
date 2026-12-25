"use client";

import { useQuery } from "@tanstack/react-query";
import { CircleCheck } from "lucide-react";
import Link from "next/link";
import type { ReactNode } from "react";

import { ErrorAlert } from "@/components/shared/error-state";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardHeader, CardTitle } from "@/components/ui/card";
import { Skeleton } from "@/components/ui/skeleton";
import { useCan } from "@/lib/account/active-company-context";
import { isForbidden } from "@/lib/account/refresh-permissions";
import { ALL_HARVESTS_PARAM } from "@/lib/default-harvest";

import { signedQuery } from "../api/contract-attachments-contract";
import { contractListQueryOptions } from "../api/contracts";
import type { ContractListParams } from "../api/keys";
import { COMMERCIAL_PATHS } from "../lib/paths";
import { ContractsTotalsCard } from "./contracts-totals-card";

export const NOTICES_TEXTS = {
  section: "Avisos",
  card: "Contratos sem via assinada",
  line: "contratos abertos sem o arquivo do contrato assinado",
  link: "Ver contratos",
  none: "Todos os contratos abertos têm via assinada.",
  error: "Não foi possível contar os contratos.",
} as const;

const NOTICES_ID = "avisos";

export const UNSIGNED_COUNT_PARAMS: ContractListParams = {
  status: "open",
  per_page: 1,
  ...signedQuery(false),
};

export const UNSIGNED_CONTRACTS_HREF = `${COMMERCIAL_PATHS.contracts}?assinado=nao&safra=${ALL_HARVESTS_PARAM}`;

export function countText(total: number): string {
  return total === 1 ? "1 contrato aberto sem via assinada" : `${total} contratos abertos sem via assinada`;
}

function useUnsignedCount(enabled: boolean) {
  return useQuery({
    ...contractListQueryOptions(UNSIGNED_COUNT_PARAMS),
    enabled,
    refetchOnWindowFocus: true,
    retry: false,
  });
}

function CardBody({ count }: { count: ReturnType<typeof useUnsignedCount> }) {
  if (count.isPending) return <Skeleton className="h-9 w-16" />;
  if (count.isError || !count.data) {
    return (
      <ErrorAlert
        message={NOTICES_TEXTS.error}
        onRetry={() => void count.refetch()}
        className="wrap-anywhere *:min-w-0 [&_button]:h-auto [&_button]:min-h-9 max-md:[&_button]:min-h-11 [&_button]:max-w-full [&_button]:whitespace-normal"
      />
    );
  }
  const total = count.data.meta.total;
  if (total === 0) {
    return (
      <p className="flex items-center gap-2 text-sm">
        <CircleCheck aria-hidden="true" className="size-5 text-success" />
        {NOTICES_TEXTS.none}
      </p>
    );
  }
  return (
    <div className="flex flex-col items-start gap-3">
      <p className="flex flex-col gap-1">
        <span className="sr-only">{countText(total)}</span>
        <span aria-hidden="true" className="text-3xl font-semibold tabular-nums">
          {total}
        </span>
        <span aria-hidden="true" className="text-sm text-muted-foreground">
          {NOTICES_TEXTS.line}
        </span>
      </p>
      <Button asChild variant="link" className="h-auto p-0 max-md:min-h-11">
        <Link href={UNSIGNED_CONTRACTS_HREF}>{NOTICES_TEXTS.link}</Link>
      </Button>
    </div>
  );
}

export type NoticesState = "loading" | "visible" | "none";

export function useContractsNotices(): NoticesState {
  const canRead = useCan("contract:read");
  const count = useUnsignedCount(canRead);
  if (!canRead || isForbidden(count.error)) return "none";
  return count.isPending ? "loading" : "visible";
}

export function ContractsNotices({ attention }: { attention?: ReactNode }) {
  const state = useContractsNotices();
  const count = useUnsignedCount(state !== "none");

  if (state === "none") return null;
  if (state === "loading") {
    return (
      <div role="status" aria-label="Carregando" className="flex flex-col gap-3">
        <Skeleton className="h-7 w-24" />
        <Skeleton className="h-32 w-full md:w-1/2" />
      </div>
    );
  }

  return (
    <section aria-labelledby={NOTICES_ID} className="flex flex-col gap-3">
      <h2 id={NOTICES_ID} className="text-lg font-semibold">
        {NOTICES_TEXTS.section}
      </h2>
      <div className="grid grid-cols-1 gap-4 md:grid-cols-2">
        <Card>
          <CardHeader>
            <CardTitle role="heading" aria-level={3}>
              {NOTICES_TEXTS.card}
            </CardTitle>
          </CardHeader>
          <CardContent>
            <CardBody count={count} />
          </CardContent>
        </Card>
        {attention}
        <ContractsTotalsCard className="md:col-span-2" />
      </div>
    </section>
  );
}
