import { act, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";

import { clearActiveCompanyId, endSharedSession, setActiveCompanyId } from "@/lib/active-company";
import { ADDRESS_WAIT_LIMIT_MS, watchAddress } from "@/lib/address-settled";
import { notify } from "@/lib/notify";
import {
  HARNESS_COMPANY,
  HARNESS_FILLED,
  HARNESS_OTHER_COMPANY,
  dirtyAtReview,
  relaxTimeouts,
  renderStepForm,
} from "@/test/step-form-harness";

import { COMPANY_CHANGED_MESSAGE } from "./step-form";

relaxTimeouts();

let stopWatching = () => {};

function holdAddress(): () => void {
  let land = () => {};
  const landed = new Promise<void>((resolve) => (land = resolve));
  stopWatching = watchAddress(() => landed);
  return land;
}

const submit = () => screen.getByRole("button", { name: "Cadastrar parceiro" });

describe("a save while the step is still going to the address", () => {
  afterEach(() => {
    stopWatching();
    vi.restoreAllMocks();
    clearActiveCompanyId();
  });

  it("shows it is saving from the first click and saves once when the address lands", async () => {
    const onSave = vi.fn();
    renderStepForm({ onSave, defaults: HARNESS_FILLED });
    await dirtyAtReview();
    const land = holdAddress();

    await userEvent.dblClick(submit());

    expect(await screen.findByRole("button", { name: "Cadastrando…" })).toBeDisabled();
    expect(onSave).not.toHaveBeenCalled();
    await act(async () => land());
    await waitFor(() => expect(onSave).toHaveBeenCalledTimes(1));
  });

  it("saves once after the limit when the address never lands", async () => {
    const onSave = vi.fn();
    renderStepForm({ onSave, defaults: HARNESS_FILLED });
    await dirtyAtReview();
    const land = holdAddress();
    const start = performance.now();

    await userEvent.click(submit());

    await waitFor(() => expect(onSave).toHaveBeenCalledTimes(1));
    expect(performance.now() - start).toBeGreaterThanOrEqual(ADDRESS_WAIT_LIMIT_MS - 50);
    await act(async () => land());
    expect(onSave).toHaveBeenCalledTimes(1);
  });

  it.each([
    ["does not save in another company, and says so, when the company changes", () => setActiveCompanyId(HARNESS_OTHER_COMPANY.id), [[COMPANY_CHANGED_MESSAGE]]],
    ["neither saves nor speaks of the company when the member signs out", endSharedSession, []],
    ["neither saves nor speaks of a change when the company is removed", clearActiveCompanyId, []],
  ])("%s meanwhile", async (_name, change, notices) => {
    const onSave = vi.fn();
    const error = vi.spyOn(notify, "error").mockImplementation(() => 1);
    setActiveCompanyId(HARNESS_COMPANY.id);
    renderStepForm({ onSave, defaults: HARNESS_FILLED });
    await dirtyAtReview();
    const land = holdAddress();

    await userEvent.click(submit());
    await screen.findByRole("button", { name: "Cadastrando…" });
    act(change);
    await act(async () => land());

    expect(await screen.findByRole("button", { name: "Cadastrar parceiro" })).toBeEnabled();
    expect(onSave).not.toHaveBeenCalled();
    expect(error.mock.calls).toEqual(notices);
  });
});
