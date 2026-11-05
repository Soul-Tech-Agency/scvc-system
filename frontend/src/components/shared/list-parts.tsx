"use client";

import { Plus, SearchX } from "lucide-react";
import Link from "next/link";
import type { ReactNode } from "react";

import { EmptyState } from "@/components/shared/empty-state";
import { CLEAR_FILTERS_LABEL } from "@/components/shared/filter-bar";
import { Button } from "@/components/ui/button";

export function FilteredEmpty({ description, onClear }: { description: ReactNode; onClear: () => void }) {
  return (
    <EmptyState
      icon={SearchX}
      title="Nada encontrado"
      description={description}
      action={
        <Button type="button" variant="outline" onClick={onClear}>
          {CLEAR_FILTERS_LABEL}
        </Button>
      }
    />
  );
}

export function CreateLink({ href, children }: { href: string; children: ReactNode }) {
  return (
    <Button asChild>
      <Link href={href}>
        <Plus aria-hidden="true" data-icon="inline-start" />
        {children}
      </Link>
    </Button>
  );
}

export function CreateButton({
  onClick,
  children,
  className,
}: {
  onClick: () => void;
  children: ReactNode;
  className?: string;
}) {
  return (
    <Button type="button" onClick={onClick} className={className}>
      <Plus aria-hidden="true" data-icon="inline-start" />
      {children}
    </Button>
  );
}

export function ListCount({ text }: { text: string | null }) {
  return <span aria-live="polite">{text}</span>;
}

export function FoundAnnouncement({ text }: { text: string }) {
  return (
    <p aria-live="polite" className="sr-only">
      {text}
    </p>
  );
}
