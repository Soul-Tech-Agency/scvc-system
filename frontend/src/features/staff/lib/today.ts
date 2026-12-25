import type { OwnTimeSheetBody, Pair } from "../api/time-clock";
import { addDays, todayIn } from "./time";

export type TodayView = {
  pairs: Pair[];
  carried: Pair | null;
  minutes: number;
  serverTime: string;
};

export function todayView(sheets: (OwnTimeSheetBody | undefined)[], serverTime: string): TodayView {
  const today = todayIn(serverTime);
  const yesterday = addDays(today, -1);
  const days = sheets.flatMap((sheet) => sheet?.data.days ?? []);
  const day = days.find((item) => item.date === today);
  const carried = days.find((item) => item.date === yesterday)?.pairs.find((pair) => pair.in_progress) ?? null;
  return { pairs: day?.pairs ?? [], carried, minutes: day?.minutes ?? 0, serverTime };
}

export function lastPunchAt(view: TodayView): string | null {
  const times = [...(view.carried ? [view.carried] : []), ...view.pairs].flatMap((pair) =>
    pair.saida ? [pair.entrada.at, pair.saida.at] : [pair.entrada.at],
  );
  return times.sort().at(-1) ?? null;
}
