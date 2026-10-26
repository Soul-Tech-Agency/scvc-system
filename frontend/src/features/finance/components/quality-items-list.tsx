import { cn } from "@/lib/utils";

import { qualityItemText, type QualityItem } from "../lib/quality";

export function QualityItemsList({
  items,
  emptyText,
  label,
  className,
}: {
  items: readonly QualityItem[];
  emptyText: string;
  label?: string;
  className?: string;
}) {
  if (items.length === 0) return <p className={cn("text-sm text-muted-foreground", className)}>{emptyText}</p>;
  return (
    <ul aria-label={label} className={cn("flex flex-col gap-1", className)}>
      {items.map((item, index) => (
        <li key={`${index}-${item.name}`} className="wrap-anywhere">
          {qualityItemText(item)}
        </li>
      ))}
    </ul>
  );
}
