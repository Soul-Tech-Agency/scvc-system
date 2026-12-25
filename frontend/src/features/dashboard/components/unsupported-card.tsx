import { CircleHelp } from "lucide-react";
import type { ReactNode } from "react";

import type { LayoutCard } from "../api/types";
import type { Place } from "../lib/grid/geometry";
import { CARD } from "../lib/texts";
import { CardFrame } from "./card-frame";

export const STATE_ICON = "mt-0.5 size-4 shrink-0 text-muted-foreground @max-[7rem]/state:hidden";
export const STATE_TEXT =
  "min-w-0 flex-1 hyphens-auto wrap-anywhere lg:line-clamp-(--state-lines) lg:@max-[7rem]/state:line-clamp-[calc(var(--state-lines)-1)]";

export function UnsupportedBody() {
  return (
    <div data-card-item="" className="@container/state flex items-start gap-2">
      <CircleHelp aria-hidden="true" className={STATE_ICON} />
      <p data-card-clamp="" className={STATE_TEXT}>
        {CARD.unsupported}
      </p>
    </div>
  );
}

export function UnsupportedCard({
  card,
  title,
  menu,
  place,
}: {
  card: LayoutCard;
  title: string;
  menu: ReactNode;
  place: Place;
}) {
  return (
    <CardFrame id={card.id} title={title} menu={menu} place={place}>
      <UnsupportedBody />
    </CardFrame>
  );
}
