"use client";

import { ChevronRight } from "lucide-react";
import { useEffect, useRef } from "react";

import {
  COMPANY_KIND_LABEL,
  CompanyKindBadge,
  ROLE_LABEL,
  RoleBadge,
} from "@/components/shared/company-badges";
import { Skeleton } from "@/components/ui/skeleton";
import type { Company } from "@/lib/account/queries";
import { documentTypeLabel, formatDocument } from "@/lib/formatters";
import { cn } from "@/lib/utils";

function rowName(company: Company): string {
  const parts = [company.name, COMPANY_KIND_LABEL[company.kind]];
  if (company.membership) parts.push(ROLE_LABEL[company.membership.role]);
  return `Abrir ${parts.join(", ")}`;
}

export function CompanyList({
  companies,
  onChoose,
  focusFirst = false,
  disabled = false,
  className,
}: {
  companies: readonly Company[];
  onChoose: (company: Company) => void;
  focusFirst?: boolean;
  disabled?: boolean;
  className?: string;
}) {
  const first = useRef<HTMLButtonElement>(null);

  useEffect(() => {
    if (focusFirst) first.current?.focus();
  }, [focusFirst]);

  return (
    <ul className={cn("flex flex-col gap-2", className)}>
      {companies.map((company, index) => (
        <li key={company.id}>
          <button
            ref={index === 0 ? first : undefined}
            type="button"
            disabled={disabled}
            aria-label={rowName(company)}
            onClick={() => onChoose(company)}
            className="flex min-h-16 w-full items-center gap-3 rounded-lg border bg-background px-4 py-3 text-left transition-colors hover:bg-accent focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background focus-visible:outline-none disabled:opacity-50"
          >
            <span className="flex min-w-0 flex-1 flex-col gap-1">
              <span className="flex flex-wrap items-center gap-2">
                <span className="font-medium break-words">{company.name}</span>
                <CompanyKindBadge kind={company.kind} />
              </span>
              <span className="flex flex-wrap items-center gap-x-4 gap-y-1 text-sm text-muted-foreground">
                <span className="tabular-nums">
                  {documentTypeLabel(company.document)} {formatDocument(company.document)}
                </span>
                {company.membership ? <RoleBadge role={company.membership.role} /> : null}
              </span>
            </span>
            <ChevronRight aria-hidden="true" className="size-5 shrink-0 text-muted-foreground" />
          </button>
        </li>
      ))}
    </ul>
  );
}

export function CompanyListSkeleton({ rows = 3 }: { rows?: number }) {
  return (
    <div role="status" aria-busy="true" className="flex flex-col gap-2">
      <span className="sr-only">Carregando…</span>
      {Array.from({ length: rows }, (_, index) => (
        <Skeleton key={index} className="h-16 rounded-lg" />
      ))}
    </div>
  );
}
