import { SearchX } from "lucide-react";
import Link from "next/link";
import type { ReactNode } from "react";

import {
  EmptyState,
  type HeadingLevel,
} from "@/components/shared/empty-state";
import { Button } from "@/components/ui/button";

export const NOT_FOUND_TITLE = "Registro não encontrado";
export const NOT_FOUND_DESCRIPTION =
  "Ele pode ter sido removido. Volte para a lista e tente de novo.";

export function NotFoundState({
  listName,
  listHref,
  headingLevel = 1,
  className,
  children,
}: {
  listName: string;
  listHref: string;
  headingLevel?: HeadingLevel;
  className?: string;
  children?: ReactNode;
}) {
  return (
    <EmptyState
      icon={SearchX}
      title={NOT_FOUND_TITLE}
      description={NOT_FOUND_DESCRIPTION}
      headingLevel={headingLevel}
      className={className}
      action={
        <>
          <Button asChild>
            <Link href={listHref}>{`Voltar para ${listName}`}</Link>
          </Button>
          {children}
        </>
      }
    />
  );
}
