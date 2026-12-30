import type { Planting } from "@/lib/records/plantings";

type Planted = Pick<Planting, "starts_on" | "ends_on" | "planted_area_m2">;

/** The largest area planted on one day of `planted`'s harvest, with the `others` whose harvests share that day. */
export function sharedAreaM2(planted: Planted, others: readonly Planted[]): number {
  const all = [planted, ...others];
  const { starts_on: from, ends_on: until } = planted;
  if (!from || !until) return planted.planted_area_m2;
  const days = all.flatMap(({ starts_on: day }) => (day && day >= from && day <= until ? [day] : []));
  const areas = days.map((day) =>
    all
      .filter((each) => each.starts_on && each.ends_on && each.starts_on <= day && each.ends_on >= day)
      .reduce((sum, each) => sum + each.planted_area_m2, 0),
  );
  return Math.max(...areas);
}
