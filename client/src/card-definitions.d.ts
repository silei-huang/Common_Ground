declare module "virtual:cg-card-definitions" {
  export const configHash: string;
  export const definitions: Record<string, Record<string, unknown>>;
  export const details: Record<
    string,
    {
      description: string | null;
      parameters: Record<string, unknown>;
      levels: Record<string, unknown>;
    }
  >;
  export const bookStats: { health: number; attack: number };
  export const placementOverrides: Record<string, Record<string, Record<string, number>>>;
}
