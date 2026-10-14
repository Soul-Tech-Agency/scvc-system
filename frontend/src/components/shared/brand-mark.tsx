import { APP_NAME } from "@/lib/brand";
import { cn } from "@/lib/utils";

export function BrandMark({ className }: { className?: string }) {
  return (
    <span
      aria-hidden="true"
      className={cn(
        "relative flex size-8 shrink-0 items-center justify-center overflow-hidden rounded-md bg-primary text-base font-semibold text-primary-foreground before:absolute before:inset-y-0 before:left-0 before:w-0.75 before:bg-grain",
        className,
      )}
    >
      {APP_NAME.charAt(0)}
    </span>
  );
}

export function Brand({
  className,
  nameClassName,
}: {
  className?: string;
  nameClassName?: string;
}) {
  return (
    <span className={cn("flex items-center gap-2", className)}>
      <BrandMark />
      <span
        className={cn(
          "truncate text-base font-semibold tracking-tight",
          nameClassName,
        )}
      >
        {APP_NAME}
      </span>
    </span>
  );
}
