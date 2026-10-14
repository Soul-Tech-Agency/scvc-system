import { Ban } from "lucide-react";
import Link from "next/link";

import {
  EmptyState,
  type HeadingLevel,
} from "@/components/shared/empty-state";
import { Button } from "@/components/ui/button";

export function NotAvailableState({
  headingLevel = 1,
  className,
}: {
  headingLevel?: HeadingLevel;
  className?: string;
}) {
  return (
    <EmptyState
      icon={Ban}
      title="Esta área não existe para a sua companhia"
      description="Ela não faz parte do tipo de companhia que você usa."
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
