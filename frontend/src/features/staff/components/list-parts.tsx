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

export function FoundAnnouncement({ text }: { text: string }) {
  return (
    <p aria-live="polite" className="sr-only">
      {text}
    </p>
  );
}
