import type { PetState } from '../../services/pets.ts';

// Paying for an Orien and its food: Rays only, taken by the Market at once.
// The free shop accounts adopt and feed free.

/** What `item` costs in Rays, or nothing where the Market names no Rays
 *  price (one from before an Orien took Rays only), so nothing can be paid. */
export function raysCost(state: PetState, item: 'adopt' | 'food', meals: number): number | undefined {
  if (!state.prices.rays) return;
  // Another egg, once they have an Orien, costs the next egg's price.
  if (item === 'adopt') return state.pet ? state.prices.rays.egg ?? undefined : state.prices.rays.adopt;
  return state.prices.packs.find(p => p.meals === meals)?.rays;
}

/** Ready Rays still missing to pay `cost`; 0 when there are enough. */
export const raysShort = (state: PetState, cost: number) => Math.max(0, Math.ceil(cost - (state.rays?.balance ?? 0)));
