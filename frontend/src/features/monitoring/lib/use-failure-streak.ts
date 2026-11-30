import { useState } from "react";

type QueryTimes = { dataUpdatedAt: number; errorUpdatedAt: number };

export function useFailureStreak({ dataUpdatedAt, errorUpdatedAt }: QueryTimes): number {
  const [seen, setSeen] = useState({ dataUpdatedAt, errorUpdatedAt, streak: 0 });
  if (seen.dataUpdatedAt !== dataUpdatedAt || seen.errorUpdatedAt !== errorUpdatedAt) {
    const failedAgain = errorUpdatedAt !== seen.errorUpdatedAt && errorUpdatedAt > dataUpdatedAt;
    const streak = errorUpdatedAt > dataUpdatedAt ? seen.streak + (failedAgain ? 1 : 0) : 0;
    setSeen({ dataUpdatedAt, errorUpdatedAt, streak });
    return streak;
  }
  return seen.streak;
}

export const FAILURES_BEFORE_ERROR = 3;
