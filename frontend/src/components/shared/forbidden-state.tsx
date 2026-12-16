import { Lock } from "lucide-react";
import Link from "next/link";

import type { ReactNode } from "react";

import {
  EmptyState,
  type HeadingLevel,
} from "@/components/shared/empty-state";
import { Button } from "@/components/ui/button";

export const FORBIDDEN_DESCRIPTION = "Peça a um dono da companhia para liberar o acesso.";

export function ForbiddenState({
  headingLevel = 1,
  className,
  description = FORBIDDEN_DESCRIPTION,
  action,
}: {
  headingLevel?: HeadingLevel;
  className?: string;
  description?: ReactNode;
  action?: ReactNode;
}) {
  return (
    <EmptyState
      icon={Lock}
      title="Sem permissão para ver esta página"
      description={description}
      headingLevel={headingLevel}
      className={className}
      action={
        action ?? (
          <Button asChild>
            <Link href="/">Voltar ao início</Link>
          </Button>
        )
      }
    />
  );
}
