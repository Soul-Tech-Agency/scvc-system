import type { LucideIcon } from "lucide-react";

import { Badge } from "@/components/ui/badge";
import { cn } from "@/lib/utils";

export type StatusBadgeVariant =
  | "outline"
  | "secondary"
  | "default"
  | "success"
  | "warning"
  | "destructive"
  | "info";

export type StatusBadgeProps = {
  variant: StatusBadgeVariant;
  icon: LucideIcon;
  label: string;
  title?: string;
  className?: string;
};

export function StatusBadge({
  variant,
  icon: Icon,
  label,
  title,
  className,
}: StatusBadgeProps) {
  return (
    <Badge variant={variant} title={title} className={cn(className)}>
      <Icon aria-hidden="true" data-icon="inline-start" />
      {label}
    </Badge>
  );
}
