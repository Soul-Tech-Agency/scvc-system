import { Lock } from "lucide-react";
import Link from "next/link";

import {
  EmptyState,
  type HeadingLevel,
} from "@/components/shared/empty-state";
import { Button } from "@/components/ui/button";

export function ForbiddenState({
  headingLevel = 1,
  className,
}: {
  headingLevel?: HeadingLevel;
  className?: string;
}) {
  return (
    <EmptyState
      icon={Lock}
      title="Sem permissão para ver esta página"
      description="Peça a um dono da companhia para liberar o acesso."
      headingLevel={headingLevel}
      className={className}
      action={
        <Button asChild>
          <Link href="/">Voltar ao início</Link>
        </Button>
      }
    />
  );
}
