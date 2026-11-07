/**
 * Whether the caller may open a task from a finding. The source is only `caller_is_responsible` (ADR 0021
 * Erratum 1: always present on `opened_task`, never derived from user ids, no fallback).
 */
export function canOpenTask(canReadTasks: boolean, task: { caller_is_responsible: boolean }): boolean {
  return canReadTasks || task.caller_is_responsible;
}
