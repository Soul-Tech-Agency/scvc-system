import type { ReactNode, Ref } from "react";

import { Card as CardBox, CardAction, CardContent, CardHeader } from "@/components/ui/card";
import { cn } from "@/lib/utils";

import { cardTitleId } from "../lib/focus-card";

export function CardFrame({
  id,
  title,
  menu,
  busy = false,
  dimmed = false,
  large = false,
  className,
  children,
  ref,
}: {
  id: string;
  title: string;
  menu?: ReactNode;
  busy?: boolean;
  dimmed?: boolean;
  large?: boolean;
  className?: string;
  children: ReactNode;
  ref?: Ref<HTMLElement>;
}) {
  const titleId = cardTitleId(id);
  return (
    <section
      ref={ref}
      data-chart={large ? id : undefined}
      aria-labelledby={titleId}
      aria-busy={busy || undefined}
      className={cn("min-w-0", className)}
    >
      <CardBox size="sm" className="h-full border shadow-none ring-0">
        <CardHeader>
          <h3
            id={titleId}
            tabIndex={-1}
            title={title}
            className={cn(
              "line-clamp-2 rounded-sm wrap-anywhere outline-none focus-visible:ring-2 focus-visible:ring-ring",
              large ? "text-base font-semibold" : "text-sm font-medium",
            )}
          >
            {title}
          </h3>
          {menu ? <CardAction className="-mt-2 -mr-2">{menu}</CardAction> : null}
        </CardHeader>
        <CardContent className={cn(dimmed && "opacity-60")}>{children}</CardContent>
      </CardBox>
    </section>
  );
}
