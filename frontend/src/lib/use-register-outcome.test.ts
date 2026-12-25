import { act, renderHook } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { endSharedSession } from "@/lib/active-company";
import { ApiError } from "@/lib/api/api-error";
import { notify } from "@/lib/notify";

import { useRegisterOutcome } from "./use-register-outcome";

const lost = new ApiError({ status: 0, code: "lost_answer", message: "Não recebemos a resposta." });
const spies = () => [vi.mocked(notify.success), vi.mocked(notify.info), vi.mocked(notify.error)];

function left() {
  const { result, unmount } = renderHook(() => useRegisterOutcome());
  unmount();
  return result.current;
}

describe("useRegisterOutcome, after the form was left", () => {
  beforeEach(() => {
    for (const kind of ["success", "info", "error"] as const) vi.spyOn(notify, kind).mockImplementation(() => 1);
  });

  it("tells the late answer when the session ended or the member went elsewhere", () => {
    const outcome = left();

    outcome.saved(false, "Baixa registrada.");
    expect(outcome.refusedAfterLeaving(lost)).toBe(true);

    expect(notify.success).toHaveBeenCalledWith("Baixa registrada.");
    expect(notify.error).toHaveBeenCalledWith(lost.message);
  });

  it("says nothing once the member signed out", () => {
    const outcome = left();
    act(endSharedSession);

    outcome.saved(false, "Baixa registrada.");
    outcome.saved(true, "Baixa registrada.");
    expect(outcome.refusedAfterLeaving(lost)).toBe(true);

    for (const spy of spies()) expect(spy).not.toHaveBeenCalled();
  });

  it("speaks again in a form opened after signing in", () => {
    act(endSharedSession);
    const outcome = left();

    outcome.saved(false, "Baixa registrada.");

    expect(notify.success).toHaveBeenCalledTimes(1);
  });
});
