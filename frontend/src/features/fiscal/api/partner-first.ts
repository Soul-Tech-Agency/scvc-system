import { useInfiniteQuery, type QueryKey } from "@tanstack/react-query";

export const CHOICES_PER_PAGE = 20;

type Cursor = { ofPartner: boolean; page: number };
type Page<TItem> = { data: TItem[]; meta: { total: number } };

export function usePartnerFirst<TItem extends { id: string }>({
  queryKey,
  hasPartner,
  fetchPage,
  keep,
  enabled,
}: {
  queryKey: QueryKey;
  hasPartner: boolean;
  fetchPage: (cursor: Cursor, signal: AbortSignal) => Promise<Page<TItem>>;
  keep: (item: TItem, ofPartner: boolean) => boolean;
  enabled: boolean;
}) {
  return useInfiniteQuery({
    queryKey,
    queryFn: async ({ pageParam, signal }) => {
      const items: TItem[] = [];
      let next: Cursor | null = pageParam;
      while (next !== null && items.length < CHOICES_PER_PAGE) {
        const { ofPartner, page }: Cursor = next;
        const { data, meta } = await fetchPage({ ofPartner, page }, signal);
        items.push(...data.filter((item) => keep(item, ofPartner)));
        if (page * CHOICES_PER_PAGE < meta.total) next = { ofPartner, page: page + 1 };
        else next = ofPartner ? { ofPartner: false, page: 1 } : null;
      }
      return { items, next };
    },
    initialPageParam: { ofPartner: hasPartner, page: 1 },
    getNextPageParam: ({ next }) => next,
    select: ({ pages }) => [
      ...new Map(pages.flatMap(({ items }) => items).map((item) => [item.id, item])).values(),
    ],
    enabled,
  });
}
