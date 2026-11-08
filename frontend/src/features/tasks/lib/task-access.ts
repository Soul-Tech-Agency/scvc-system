export function canOpenTask(canReadTasks: boolean, task: { caller_is_responsible: boolean }): boolean {
  return canReadTasks || task.caller_is_responsible;
}
