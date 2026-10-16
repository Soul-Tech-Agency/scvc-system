import { Button } from "@/components/ui/button";
import { cn } from "@/lib/utils";

export const REFRESH_LABEL = "Atualizar";

export function stillWaitingText(who: string): string {
  return `${who} ainda não respondeu. Isso pode levar alguns minutos.`;
}

export function StillWaitingNotice({
  who,
  onRefresh,
  refreshing = false,
  className,
}: {
  who: string;
  onRefresh: () => void;
  refreshing?: boolean;
  className?: string;
}) {
  return (
    <div className={cn("flex flex-wrap items-center gap-x-3 gap-y-2 text-sm", className)}>
      <p role="status" className="text-muted-foreground">
        {stillWaitingText(who)}
      </p>
      <Button
        type="button"
        variant="outline"
        size="sm"
        disabled={refreshing}
        onClick={onRefresh}
        className="max-md:h-11"
      >
        {REFRESH_LABEL}
      </Button>
    </div>
  );
}
