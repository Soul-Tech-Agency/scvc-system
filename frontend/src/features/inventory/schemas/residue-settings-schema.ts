import { z } from "zod";

import type { ResidueSetting, ResidueSettingItem } from "../api/residue-settings";

export const residueSettingsSchema = z.object({
  products: z.record(z.string(), z.string().nullable()),
});

export type ResidueSettingsValues = z.infer<typeof residueSettingsSchema>;

export function residueSettingsDefaults(settings: readonly ResidueSetting[]): ResidueSettingsValues {
  return {
    products: Object.fromEntries(settings.map((row) => [row.grain_product_id, row.residue_product_id])),
  };
}

export function changedResidueSettings(
  loaded: readonly ResidueSetting[],
  { products }: ResidueSettingsValues,
): ResidueSettingItem[] {
  return loaded
    .filter((row) => products[row.grain_product_id] !== row.residue_product_id)
    .map((row) => ({
      grain_product_id: row.grain_product_id,
      residue_product_id: products[row.grain_product_id],
      expected_residue_product_id: row.residue_product_id,
    }));
}
