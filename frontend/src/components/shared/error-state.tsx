import { CircleAlert, TriangleAlert } from "lucide-react";

import {
  EmptyState,
  type HeadingLevel,
} from "@/components/shared/empty-state";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";

const RETRY_LABEL = "Tentar de novo";

export function ErrorState({
  onRetry,
  title = "Não foi possível carregar",
  description = "Tente de novo. Se continuar, avise quem cuida do sistema.",
  headingLevel = 1,
  className,
}: {
  onRetry: () => void;
  title?: string;
  description?: string;
  headingLevel?: HeadingLevel;
  className?: string;
}) {
  return (
    <EmptyState
      icon={TriangleAlert}
      title={title}
      description={description}
      headingLevel={headingLevel}
      className={className}
      action={
        <Button type="button" onClick={onRetry}>
          {RETRY_LABEL}
        </Button>
      }
    />
  );
}

export function ErrorAlert({
  message,
  onRetry,
  className,
}: {
  message: string;
  onRetry: () => void;
  className?: string;
}) {
  return (
    <Alert variant="destructive" role="status" className={className}>
      <CircleAlert aria-hidden="true" className="size-5" />
      <AlertDescription className="flex flex-col items-start gap-3">
        <p>{message}</p>
        <Button
          type="button"
          variant="outline"
          className="text-foreground max-md:h-auto max-md:min-h-12 max-md:whitespace-normal @max-[10rem]/alert:px-2"
          onClick={onRetry}
        >
          {RETRY_LABEL}
        </Button>
      </AlertDescription>
    </Alert>
  );
}
