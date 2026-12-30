import { describe, expect, it } from "vitest";

import { sharedAreaM2 } from "./planting-overlap";

const planted = (starts_on: string | null, ends_on: string | null, planted_area_m2: number) => ({
  starts_on,
  ends_on,
  planted_area_m2,
});

describe("sharedAreaM2", () => {
  const soybean = planted("2025-09-01", "2026-04-30", 60);

  it("adds the plantings whose harvests share a day, the last one included", () => {
    expect(sharedAreaM2(soybean, [planted("2025-10-01", "2026-03-31", 50)])).toBe(110);
    expect(sharedAreaM2(soybean, [planted("2026-04-30", "2026-08-31", 50)])).toBe(110);
    expect(sharedAreaM2(soybean, [planted("2026-05-01", "2026-08-31", 50)])).toBe(60);
  });

  it("does not add two crops that follow one another inside a longer harvest", () => {
    const cane = planted("2025-01-01", "2026-12-31", 40);
    expect(sharedAreaM2(cane, [soybean, planted("2026-05-01", "2026-08-31", 50)])).toBe(100);
  });

  it("leaves out a harvest without dates", () => {
    expect(sharedAreaM2(soybean, [planted(null, null, 50)])).toBe(60);
    expect(sharedAreaM2(planted(null, null, 60), [soybean])).toBe(60);
  });
});
