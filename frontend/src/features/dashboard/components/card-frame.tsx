"use client";

import { createContext, use, useState, type ComponentProps, type CSSProperties, type ReactNode } from "react";

import { Button } from "@/components/ui/button";
import { Card as CardBox, CardAction, CardContent, CardHeader } from "@/components/ui/card";
import { Dialog, DialogContent, DialogHeader, DialogTitle, DialogTrigger } from "@/components/ui/dialog";
import { cn } from "@/lib/utils";

import { cardTitleId } from "../lib/focus-card";
import type { Place, Size } from "../lib/grid/geometry";
import { CARD } from "../lib/texts";
import { useOverflow } from "../lib/use-overflow";

export const CLAMPED = { "data-card-item": "", "data-card-clamp": "", className: "lg:line-clamp-(--lines)" };
const HALF_WIDTH = 6;
const NARROW_WIDTH = 4;

function linesFor(h: number): number {
  return h <= 2 ? 1 : 1 + (h - 2) * 3;
}

export function placeStyle({ x, y, w, h }: Place): CSSProperties {
  return { gridColumn: `${x + 1} / span ${w}`, gridRow: `${y + 1} / span ${h}` };
}

export const CardSlot = createContext<{ place: Place; menu: ReactNode } | null>(null);

export function SlotMenu() {
  return use(CardSlot)?.menu;
}

function PlacedSection({ style, ...props }: ComponentProps<"section">) {
  const slot = use(CardSlot);
  return <section {...props} style={slot ? { ...style, ...placeStyle(slot.place) } : style} />;
}

export function CardFrame({
  id,
  title,
  isTitleHidden = false,
  menu,
  busy = false,
  dimmed = false,
  place,
  action,
  details,
  children,
}: {
  id: string;
  title: string;
  isTitleHidden?: boolean;
  menu?: ReactNode;
  busy?: boolean;
  dimmed?: boolean;
  place?: Size;
  action?: ReactNode;
  details?: { content: ReactNode; always: boolean };
  children: ReactNode;
}) {
  const titleId = cardTitleId(id);
  const [open, setOpen] = useState(false);
  const { ref, overflows } = useOverflow(place !== undefined);
  const offersAll = overflows || details?.always === true;
  return (
    <PlacedSection
      ref={ref}
      data-card-id={id}
      aria-labelledby={titleId}
      aria-busy={busy || undefined}
      data-narrow={place ? place.w < NARROW_WIDTH : undefined}
      style={place && ({ "--lines": linesFor(place.h), "--state-lines": linesFor(place.h) + 2 } as CSSProperties)}
      className={cn(
        "group/place min-w-0",
        place && "max-lg:row-auto! max-lg:min-h-36 lg:min-h-0",
        place && (place.w > HALF_WIDTH ? "max-sm:col-auto! sm:max-lg:col-span-2!" : "max-lg:col-auto!"),
      )}
    >
      <CardBox size="sm" className="h-full gap-2 has-data-[card-taken=true]:ring-2 has-data-[card-taken=true]:ring-ring">
        <CardHeader hidden={isTitleHidden}>
          <h3
            id={titleId}
            tabIndex={-1}
            title={title}
            data-card-clamp=""
            className={cn(
              "rounded-sm text-sm font-medium wrap-anywhere outline-none focus-visible:ring-2 focus-visible:ring-ring",
              "@max-[7rem]/card-header:col-span-full max-lg:group-has-data-[card-order]/card-header:col-span-full",
              place && "lg:line-clamp-2",
            )}
          >
            {title}
          </h3>
          {menu ? (
            <CardAction className="-mt-2 -mr-2 @max-[7rem]/card-header:col-start-1 @max-[7rem]/card-header:row-start-2 @max-[7rem]/card-header:-mb-2 @max-[7rem]/card-header:-ml-2 @max-[7rem]/card-header:justify-self-start max-lg:has-data-[card-order]:col-span-full max-lg:has-data-[card-order]:col-start-1 max-lg:has-data-[card-order]:row-start-2 max-lg:has-data-[card-order]:m-0 max-lg:has-data-[card-order]:justify-self-start">
              {menu}
            </CardAction>
          ) : null}
        </CardHeader>
        <CardContent data-card-body="" className={cn("min-h-0 flex-1 gap-0", dimmed && "**:text-muted-foreground!")}>
          <div
            data-card-content=""
            className={cn(
              "flex flex-col *:w-full *:shrink-0",
              place && "lg:min-h-0 lg:flex-wrap lg:overflow-clip lg:has-[[data-card-fill]]:grow",
            )}
          >
            {children}
          </div>
          <Dialog open={open} onOpenChange={setOpen}>
            <div className="@container/action flex shrink-0 flex-wrap items-center gap-x-3">
              {action ? (
                <div data-card-action="" className="pt-2 group-data-[narrow=true]/place:has-[a]:lg:hidden lg:@max-[7rem]/action:hidden">
                  {action}
                </div>
              ) : null}
              {offersAll || open ? (
                <DialogTrigger asChild>
                  <Button
                    type="button"
                    variant="link"
                    size="sm"
                    className="h-6 px-0"
                    aria-label={CARD.seeAllName(title)}
                  >
                    {CARD.seeAll}
                  </Button>
                </DialogTrigger>
              ) : null}
            </div>
            <DialogContent
              aria-describedby={undefined}
              className={cn(details && "sm:max-w-2xl")}
              onCloseAutoFocus={(event) => {
                if (offersAll) return;
                event.preventDefault();
                document.getElementById(titleId)?.focus();
              }}
            >
              <DialogHeader>
                <DialogTitle className="wrap-anywhere">{title}</DialogTitle>
              </DialogHeader>
              <div className="flex min-w-0 flex-col text-sm">{details?.content ?? children}</div>
              {action ? <div>{action}</div> : null}
            </DialogContent>
          </Dialog>
        </CardContent>
      </CardBox>
    </PlacedSection>
  );
}
