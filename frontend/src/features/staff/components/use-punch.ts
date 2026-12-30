import { onlineManager, useQueryClient } from "@tanstack/react-query";
import { useRef, useState } from "react";

import { errorMessage, isApiError, isHandledByTheShell } from "@/lib/api/api-error";
import { isEarlierRecordError, isLostAnswer } from "@/lib/api/register-key";
import { minutesBetween } from "@/lib/api/server-time";
import { formatTime } from "@/lib/formatters";
import { addMonths } from "@/lib/month";

import { ownTimeSheetOptions, useRegisterPunch, type OwnTimeSheetBody, type RegisteredPunch } from "../api/time-clock";
import { clearPunchMark, keepPunchMark, minutesSince, readPunchMark, type PunchMark, type PunchOwner } from "../lib/punch-mark";
import { firstRole, todayIn, type PunchRole } from "../lib/time";
import { lastPunchAt, todayView } from "../lib/today";

const NOT_REGISTERED = "O ponto não foi registrado.";
const NETWORK_PUNCH =
  "Sem conexão com o servidor. Confira a internet e toque em Registrar ponto de novo. Se continuar, avise seu gestor.";
const UNCERTAIN = "Não deu para confirmar o ponto.";
const CHECK_THE_LIST = "Confira a lista antes de tentar de novo.";
const PUNCHES_CHANGED = "punches_changed";
const READ_TIMEOUT = 10_000;
const FIVE_MINUTES = 5;
const SAME_TAP = 60_000;

type Punched = Pick<RegisteredPunch, "punched_at" | "role">;
type Result = { kind: "registered"; punch: Punched } | { kind: "failed"; title: string; text: string };
type LastPunchId = string | null | undefined;

export type PunchCompany = { id: string; name: string };
export type PunchTarget = { userId: string; company: PunchCompany; today: string; role?: PunchRole };
export type Outcome = Result & { company: PunchCompany };

const NOT_CONFIRMED: Result = { kind: "failed", title: UNCERTAIN, text: CHECK_THE_LIST };

function ownerOf({ userId, company }: PunchTarget): PunchOwner {
  return { userId, companyId: company.id };
}

function isOffline(): boolean {
  return !onlineManager.isOnline() || !navigator.onLine;
}

function isUncertain(error: unknown, offline: boolean): boolean {
  if (isApiError(error) && error.status === 0) return !offline;
  return isLostAnswer(error);
}

function failureOf(error: unknown): Result {
  if (isApiError(error) && error.code === PUNCHES_CHANGED) return { kind: "failed", title: error.message, text: "" };
  if (isApiError(error) && error.status === 0) return { kind: "failed", title: NOT_REGISTERED, text: NETWORK_PUNCH };
  if (isApiError(error) && error.code === "not_an_employee") return { kind: "failed", title: error.message, text: "" };
  return { kind: "failed", title: NOT_REGISTERED, text: errorMessage(error) };
}

function withinReadTimeout<T>(reading: Promise<T>): Promise<T | null> {
  return new Promise((resolve) => {
    const timer = setTimeout(() => resolve(null), READ_TIMEOUT);
    void reading
      .catch(() => null)
      .then((result) => {
        clearTimeout(timer);
        resolve(result);
      });
  });
}

function punchIds(sheets: OwnTimeSheetBody[]): Set<string> {
  const days = sheets.flatMap((sheet) => sheet.data.days);
  return new Set([
    ...days.flatMap((day) => day.pairs).flatMap((pair) => [pair.entrada.punch_id, ...(pair.saida ? [pair.saida.punch_id] : [])]),
    ...days.flatMap((day) => day.disregarded).map((punch) => punch.punch_id),
  ]);
}

function findPunch(sheets: OwnTimeSheetBody[], id: string) {
  const pairs = sheets.flatMap((sheet) => sheet.data.days).flatMap((day) => day.pairs);
  for (const pair of pairs) {
    const { entrada, saida } = pair;
    if (entrada.punch_id === id) return { ...entrada, role: firstRole(pair) };
    if (saida?.punch_id === id) return { ...saida, role: "saida" as const };
  }
  return null;
}

function newPunchSince(mark: PunchMark, sheets: OwnTimeSheetBody[], now: number): string | null {
  const meta = sheets.at(-1)?.meta;
  if (!meta?.last_punch_id || meta.last_punch_id === mark.lastPunchId) return null;
  const at = findPunch(sheets, meta.last_punch_id)?.at;
  if (!at) return null;
  if (mark.lastPunchId === null || (mark.lastPunchId && findPunch(sheets, mark.lastPunchId))) return at;
  const tappedAt = Date.parse(meta.server_time) - (now - mark.sentAt);
  return Date.parse(at) >= tappedAt - SAME_TAP ? at : null;
}

function arrivedPunch(
  before: OwnTimeSheetBody[],
  after: OwnTimeSheetBody[],
  sent: LastPunchId,
  sinceTheTap: number,
): Punched | null {
  const meta = after.at(-1)?.meta;
  const last = meta?.last_punch_id;
  if (sent === undefined || !meta || !last || last === sent || punchIds(before).has(last)) return null;
  const tappedAt = Date.parse(meta.server_time) - sinceTheTap;
  const found = findPunch(after, last);
  if (!found || found.adjusted || Math.abs(Date.parse(found.at) - tappedAt) > SAME_TAP) return null;
  return { punched_at: found.at, role: found.role };
}

function serverDay(sheets: OwnTimeSheetBody[]): string | null {
  const time = sheets.at(-1)?.meta.server_time;
  return time ? todayIn(time) : null;
}

function isAnotherMonth(day: string, other: string): boolean {
  return day.slice(0, 7) !== other.slice(0, 7);
}

export function sheetMonths(today: string): string[] {
  const month = today.slice(0, 7);
  return today.endsWith("-01") ? [addMonths(month, -1), month] : [month];
}

export function usePunch(onNotAnEmployee: () => void) {
  const queryClient = useQueryClient();
  const register = useRegisterPunch();
  const [outcome, setOutcome] = useState<Outcome | null>(null);
  const [confirming, setConfirming] = useState<{
    target: PunchTarget;
    at: string;
    lastPunchId: LastPunchId;
    unconfirmed: PunchMark | null;
    isNewPunch: boolean;
  } | null>(null);
  const [tapping, setTapping] = useState(false);
  const busy = useRef(false);
  const unread = useRef(new Set<string>());

  const known = ({ company, today }: PunchTarget): OwnTimeSheetBody[] =>
    sheetMonths(today).flatMap((month) => queryClient.getQueryData(ownTimeSheetOptions(company.id, month).queryKey) ?? []);

  const isListNewerThan = (mark: PunchMark, { company, today }: PunchTarget): boolean =>
    sheetMonths(today).every(
      (month) => (queryClient.getQueryState(ownTimeSheetOptions(company.id, month).queryKey)?.dataUpdatedAt ?? 0) > mark.sentAt,
    );

  const readAgain = async (target: PunchTarget): Promise<OwnTimeSheetBody[] | null> => {
    const { company, today } = target;
    const readMonths = (day: string) =>
      Promise.all(
        sheetMonths(day).map(async (month) => {
          const options = ownTimeSheetOptions(company.id, month);
          await queryClient.cancelQueries({ queryKey: options.queryKey, exact: true });
          return queryClient.fetchQuery({ ...options, staleTime: 0 });
        }),
      );
    const read = await withinReadTimeout(
      readMonths(today).then((sheets) => {
        const day = serverDay(sheets);
        return day && isAnotherMonth(day, today) ? readMonths(day) : sheets;
      }),
    );
    if (read) {
      unread.current.delete(company.id);
      clearPunchMark(ownerOf(target));
    } else unread.current.add(company.id);
    return read;
  };

  const punch = async (target: PunchTarget, lastPunchId: LastPunchId, unconfirmed: PunchMark | null) => {
    const { company } = target;
    const settle = (result: Result) => setOutcome({ ...result, company });
    const before = known(target);
    const offline = isOffline();
    const tappedAt = Date.now();
    const earlier = unconfirmed ?? readPunchMark(ownerOf(target));
    const age = unconfirmed ? minutesSince(unconfirmed, tappedAt) : null;
    const sameTap = age !== null && age >= 0 && age < FIVE_MINUTES;
    const sentAt = sameTap && unconfirmed ? unconfirmed.sentAt : tappedAt;
    setOutcome(null);
    keepPunchMark(ownerOf(target), { sentAt, lastPunchId, saved: null });
    try {
      const saved = await register.mutateAsync({ companyId: company.id, lastPunchId, role: target.role, sameTap });
      keepPunchMark(ownerOf(target), { sentAt: Date.now(), saved: { id: saved.id, punchedAt: saved.punched_at } });
      settle({ kind: "registered", punch: saved });
      await readAgain(target);
    } catch (error) {
      if (!isUncertain(error, offline)) {
        if (earlier) keepPunchMark(ownerOf(target), earlier);
        else clearPunchMark(ownerOf(target));
      }
      if (isApiError(error) && isHandledByTheShell(error)) return;
      if (isApiError(error) && isEarlierRecordError(error.code)) {
        clearPunchMark(ownerOf(target));
        settle(NOT_CONFIRMED);
        await readAgain(target);
        return;
      }
      if (isUncertain(error, offline)) {
        const after = await readAgain(target);
        const arrived = after ? arrivedPunch(before, after, lastPunchId, Date.now() - tappedAt) : null;
        if (arrived) {
          settle({ kind: "registered", punch: arrived });
          return;
        }
        keepPunchMark(ownerOf(target), { sentAt, lastPunchId, saved: null });
        unread.current.add(company.id);
        settle(NOT_CONFIRMED);
        return;
      }
      settle(failureOf(error));
      if (isApiError(error) && error.code === PUNCHES_CHANGED) {
        await readAgain(target);
        if (unconfirmed) keepPunchMark(ownerOf(target), unconfirmed);
      } else if (isApiError(error) && error.code === "not_an_employee") onNotAnEmployee();
      else unread.current.add(company.id);
    }
  };

  const once = async (action: () => Promise<void>) => {
    if (busy.current) return;
    busy.current = true;
    setTapping(true);
    try {
      await action();
    } finally {
      busy.current = false;
      setTapping(false);
    }
  };

  const check = async (tapped: PunchTarget) => {
    const { company } = tapped;
    const earlier = readPunchMark(ownerOf(tapped));
    const read = unread.current.has(company.id) || earlier ? await readAgain(tapped) : null;
    const target = { ...tapped, today: (read && serverDay(read)) ?? tapped.today };
    const kept = readPunchMark(ownerOf(target));
    const mark = kept?.saved && isListNewerThan(kept, target) ? null : kept;
    const sheets = read ?? known(target);
    const latest = sheets.at(-1);
    const listMonth = latest?.data.month;
    const isIncomplete = listMonth !== target.today.slice(0, 7) || listMonth !== serverDay(sheets)?.slice(0, 7);
    if (isIncomplete && mark && !mark.saved) {
      setOutcome({ ...NOT_CONFIRMED, company });
      return;
    }
    if (mark?.saved && minutesSince(mark, Date.now()) < FIVE_MINUTES) {
      setConfirming({ target, at: formatTime(mark.saved.punchedAt), lastPunchId: mark.saved.id, unconfirmed: null, isNewPunch: false });
      return;
    }
    const unconfirmed = earlier && !earlier.saved ? earlier : null;
    const newPunch = unconfirmed ? newPunchSince(unconfirmed, sheets, Date.now()) : null;
    const ask = (at: string, isNewPunch: boolean) => {
      if (unconfirmed) keepPunchMark(ownerOf(target), unconfirmed);
      const lastPunchId = mark?.saved?.id ?? latest?.meta.last_punch_id;
      setConfirming({ target, at: formatTime(at), lastPunchId, unconfirmed: isNewPunch ? null : unconfirmed, isNewPunch });
    };
    if (newPunch) {
      ask(newPunch, true);
      return;
    }
    const time = latest?.meta.server_time;
    const last = time ? lastPunchAt(todayView(sheets, time)) : null;
    if (time && last && minutesBetween(last, time) < FIVE_MINUTES) {
      ask(last, false);
      return;
    }
    await punch(target, mark?.saved?.id ?? latest?.meta.last_punch_id, unconfirmed);
  };

  return {
    outcome,
    confirming,
    tapping,
    tap: (target: PunchTarget) => void once(() => check(target)),
    confirm: () => {
      if (!confirming) return;
      if (confirming.isNewPunch) clearPunchMark(ownerOf(confirming.target));
      void once(() => punch(confirming.target, confirming.lastPunchId, confirming.unconfirmed));
    },
    dismiss: () => {
      if (confirming?.isNewPunch && !busy.current) clearPunchMark(ownerOf(confirming.target));
      setConfirming(null);
    },
  };
}

export type Punching = ReturnType<typeof usePunch>;
