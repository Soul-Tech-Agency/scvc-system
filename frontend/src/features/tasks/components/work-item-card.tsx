import type { ReactNode } from "react";

import { Button } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";

import { TextLink } from "@/components/shared/text-link";

export function CardsSkeleton() {
  return (
    <div role="status" aria-busy="true" className="flex flex-col gap-3">
      <span className="sr-only">Carregando…</span>
      {Array.from({ length: 3 }, (_, index) => (
        <Skeleton key={index} className="h-36 rounded-lg" />
      ))}
    </div>
  );
}

export function WorkItemCard({
  id,
  title,
  href,
  context,
  badges,
  dateLine,
  action,
}: {
  id: string;
  title: string;
  href: string;
  context: ReactNode;
  badges?: ReactNode;
  dateLine?: ReactNode;
  action?: { label: string; name: string; onClick: () => void };
}) {
  return (
    <li className="flex min-h-18 flex-col gap-2 surface p-4">
      <TextLink href={href} data-work-item={id} className="line-clamp-3 self-start text-base">
        {title}
      </TextLink>
      <p className="text-sm text-muted-foreground">{context}</p>
      {badges ? <div className="flex flex-wrap gap-2">{badges}</div> : null}
      {dateLine ? <p className="text-sm">{dateLine}</p> : null}
      {action ? (
        <Button type="button" variant="outline" aria-label={action.name} className="w-full" onClick={action.onClick}>
          {action.label}
        </Button>
      ) : null}
    </li>
  );
}
