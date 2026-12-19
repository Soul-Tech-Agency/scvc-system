import { toast } from "sonner";
import { describe, expect, it, vi } from "vitest";

import { SUCCESS_TOAST_DURATION, notify } from "./notify";

vi.mock("sonner", () => ({ toast: { success: vi.fn(), info: vi.fn(), error: vi.fn() } }));

describe("notify.success", () => {
  it("passes an action to the toast", () => {
    const onClick = vi.fn();
    notify.success("Ticket manual M-12 registrado.", { action: { label: "Ver ticket", onClick } });
    expect(toast.success).toHaveBeenCalledWith("Ticket manual M-12 registrado.", {
      duration: SUCCESS_TOAST_DURATION,
      action: { label: "Ver ticket", onClick },
    });
  });

  it("sends no action when none is given", () => {
    notify.success("Salvo.");
    expect(toast.success).toHaveBeenLastCalledWith("Salvo.", { duration: SUCCESS_TOAST_DURATION });
  });
});
