import { describe, expect, it } from "vitest";

import { shareholderCase } from "./shareholder-exemption";

describe("shareholderCase", () => {
  it("derives sem taxa and taxa manual from the mark and the fee", () => {
    expect(shareholderCase({ fee_exemption: "shareholder", charge: { fee_per_sack: 0, value: 0 } })).toBe("fee-free");
    expect(shareholderCase({ fee_exemption: "shareholder", charge: null })).toBe("fee-free");
    expect(shareholderCase({ fee_exemption: "shareholder", charge: { fee_per_sack: 150, value: 900 } })).toBe("manual");
    expect(shareholderCase({ fee_exemption: null, charge: { fee_per_sack: 0, value: 0 } })).toBeNull();
  });
});
