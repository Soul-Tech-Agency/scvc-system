import { onlineManager, useQueryClient } from "@tanstack/react-query";
import { useRef, useState } from "react";

import { NETWORK_ERROR_CODE, errorMessage, isApiError, isHandledByTheShell } from "@/lib/api/api-error";
import { minutesBetween } from "@/lib/api/server-time";
import { formatTime } from "@/lib/formatters";
import { addMonths } from "@/lib/month";

import { ownTimeSheetOptions, useRegisterPunch, type OwnTimeSheetBody, type RegisteredPunch } from "../api/time-clock";
import { clearPunchMark, keepPunchMark, minutesSince, readPunchMark, type PunchMark, type PunchOwner } from "../lib/punch-mark";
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
export type PunchTarget = { userId: string; company: PunchCompany; today: string };
export type Outcome = Result & { company: PunchCompany };

const NOT_CONFIRMED: Result = { kind: "failed", title: UNCERTAIN, text: CHECK_THE_LIST };

function ownerOf({ userId, company }: PunchTarget): PunchOwner {
  return { userId, companyId: company.id };
}

function isOffline(): boolean {
  return !onlineManager.isOnline() || !navigator.onLine;
}

function isUncertain(error: unknown, offline: boolean): boolean {
  if (!isApiError(error)) return true;
  if (error.code === NETWORK_ERROR_CODE) return !offline;
  return error.status >= 500;
}

function failureOf(error: unknown): Result {
  if (isApiError(error) && error.code === PUNCHES_CHANGED) return { kind: "failed", title: error.message, text: "" };
  if (isApiError(error) && error.code === NETWORK_ERROR_CODE) return { kind: "failed", title: NOT_REGISTERED, text: NETWORK_PUNCH };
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
  for (const { entrada, saida } of pairs) {
    if (entrada.punch_id === id) return { ...entrada, role: "entrada" as const };
    if (saida?.punch_id === id) return { ...saida, role: "saida" as const };
  }
  return null;
}

function newPunchSince(mark: PunchMark, sheets: OwnTimeSheetBody[], now: number): string | null {
  const meta = sheets.at(-1)?.meta;
  if (!meta?.last_punch_id || meta.last_punch_id === mark.lastPunchId) return null;
  const at = findPunch(sheets, meta.last_punch_id)?.at;
  if (!at) return null;
  if (mark.lastPunchId !== undefined) return at;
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
    const read = await withinReadTimeout(
      Promise.all(
        sheetMonths(today).map(async (month) => {
          const options = ownTimeSheetOptions(company.id, month);
          await queryClient.cancelQueries({ queryKey: options.queryKey, exact: true });
          return queryClient.fetchQuery({ ...options, staleTime: 0 });
        }),
      ),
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
    setOutcome(null);
    keepPunchMark(ownerOf(target), { sentAt: tappedAt, lastPunchId, saved: null });
    try {
      const saved = await register.mutateAsync({ companyId: company.id, lastPunchId });
      keepPunchMark(ownerOf(target), { sentAt: Date.now(), saved: { id: saved.id, punchedAt: saved.punched_at } });
      settle({ kind: "registered", punch: saved });
      await readAgain(target);
    } catch (error) {
      if (!isUncertain(error, offline)) {
        if (earlier) keepPunchMark(ownerOf(target), earlier);
        else clearPunchMark(ownerOf(target));
      }
      if (isApiError(error) && isHandledByTheShell(error)) return;
      if (isUncertain(error, offline)) {
        const after = await readAgain(target);
        const arrived = after ? arrivedPunch(before, after, lastPunchId, Date.now() - tappedAt) : null;
        if (arrived) {
          settle({ kind: "registered", punch: arrived });
          return;
        }
        keepPunchMark(ownerOf(target), { sentAt: tappedAt, lastPunchId, saved: null });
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

  const check = async (target: PunchTarget) => {
    const { company } = target;
    const earlier = readPunchMark(ownerOf(target));
    const read = unread.current.has(company.id) || earlier ? await readAgain(target) : null;
    const kept = readPunchMark(ownerOf(target));
    const mark = kept?.saved && isListNewerThan(kept, target) ? null : kept;
    const sheets = read ?? known(target);
    const latest = sheets.at(-1);
    if (!latest && mark && !mark.saved) {
      setOutcome({ ...NOT_CONFIRMED, company });
      return;
    }
    if (mark?.saved && minutesSince(mark, Date.now()) < FIVE_MINUTES) {
      setConfirming({ target, at: formatTime(mark.saved.punchedAt), lastPunchId: mark.saved.id, unconfirmed: null });
      return;
    }
    const unconfirmed = earlier && !earlier.saved ? earlier : null;
    const newPunch = unconfirmed ? newPunchSince(unconfirmed, sheets, Date.now()) : null;
    if (newPunch) {
      setConfirming({ target, at: formatTime(newPunch), lastPunchId: latest?.meta.last_punch_id, unconfirmed: null });
      return;
    }
    const time = latest?.meta.server_time;
    const last = time ? lastPunchAt(todayView(sheets, time)) : null;
    if (time && last && minutesBetween(last, time) < FIVE_MINUTES) {
      setConfirming({ target, at: formatTime(last), lastPunchId: mark?.saved?.id ?? latest.meta.last_punch_id, unconfirmed });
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
      if (confirming) void once(() => punch(confirming.target, confirming.lastPunchId, confirming.unconfirmed));
    },
    dismiss: () => setConfirming(null),
  };
}

export type Punching = ReturnType<typeof usePunch>;
