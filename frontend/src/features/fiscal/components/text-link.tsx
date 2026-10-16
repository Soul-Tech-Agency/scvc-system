import Link from "next/link";
import type { ReactNode } from "react";

import { cn } from "@/lib/utils";

export const LINK_CLASS =
  "rounded-sm font-medium text-primary underline-offset-4 hover:underline focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background";

export function TextLink({
  href,
  children,
  className,
  "aria-label": ariaLabel,
}: {
  href: string;
  children: ReactNode;
  className?: string;
  "aria-label"?: string;
}) {
  return (
    <Link href={href} aria-label={ariaLabel} className={cn(LINK_CLASS, className)}>
      {children}
    </Link>
  );
}
