import { Skeleton } from "@/components/ui/skeleton";
import { cn } from "@/lib/utils";

export function LoadingState({
  rows = 8,
  mobileRows = 5,
  className,
}: {
  rows?: number;
  mobileRows?: number;
  className?: string;
}) {
  return (
    <div
      role="status"
      aria-busy="true"
      className={cn("flex flex-col gap-2", className)}
    >
      <span className="sr-only">Carregando…</span>
      {Array.from({ length: rows }, (_, index) => (
        <Skeleton
          key={index}
          data-testid="loading-row"
          className={cn("h-10 max-md:h-14", index >= mobileRows && "max-md:hidden")}
        />
      ))}
    </div>
  );
}
