const ROOT = ["payroll"] as const;

export const payrollKeys = {
  all: ROOT,
};

export const chargeProfileKeys = {
  all: [...ROOT, "charge-profiles"] as const,
  list: () => [...chargeProfileKeys.all, "list"] as const,
};

export const rubricKeys = {
  all: [...ROOT, "rubrics"] as const,
  list: () => [...rubricKeys.all, "list"] as const,
};

export const runKeys = {
  all: [...ROOT, "runs"] as const,
  lists: () => [...runKeys.all, "list"] as const,
  list: (query: unknown) => [...runKeys.lists(), query] as const,
  details: () => [...runKeys.all, "detail"] as const,
  detail: (id: string, version: number | null) => [...runKeys.details(), id, version] as const,
  draft: (competence: string, runType: string) => [...runKeys.all, "draft", competence, runType] as const,
};

export const chargeKeys = {
  all: [...ROOT, "charges"] as const,
  month: (competence: string) => [...chargeKeys.all, competence] as const,
};

export const costCenterKeys = {
  all: [...ROOT, "cost-centers"] as const,
  list: () => [...costCenterKeys.all, "list"] as const,
  costs: (competence: string) => [...costCenterKeys.all, "costs", competence] as const,
};

export const allocationKeys = {
  all: [...ROOT, "allocations"] as const,
  month: (competence: string) => [...allocationKeys.all, competence] as const,
};

export const reconciliationKeys = {
  all: [...ROOT, "reconciliation"] as const,
  month: (competence: string) => [...reconciliationKeys.all, competence] as const,
  salaries: (month: string) => [...reconciliationKeys.all, "salaries", month] as const,
};

export const guideKeys = {
  all: [...ROOT, "guides"] as const,
  payables: (competence: string) => [...guideKeys.all, "payables", competence] as const,
  codes: () => [...ROOT, "revenue-codes"] as const,
};

export const provisionKeys = {
  all: [...ROOT, "provisions"] as const,
  list: (competence: string) => [...provisionKeys.all, "list", competence] as const,
  statement: (employeeId: string, from: string, to: string) =>
    [...provisionKeys.all, "statement", employeeId, from, to] as const,
};
