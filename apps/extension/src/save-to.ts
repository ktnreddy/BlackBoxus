// Which vault something new is saved in: a dropdown, for the save offers and
// the passkey window.

import type { SaveTarget } from "./background.js";

/** A dropdown of the vaults, starting with the usual one. `null` when there
 *  is nothing to choose: one vault, or an app that doesn't list them. */
export function saveTo(vaults: SaveTarget[] | undefined, chosen: string | undefined): HTMLSelectElement | null {
  if (!vaults || vaults.length < 2) return null;
  const select = document.createElement("select");
  select.className = "vault";
  select.setAttribute("aria-label", "Save in");
  // Only other people's vaults: one has to be picked.
  if (!vaults.some((v) => v.id === chosen)) {
    const ask = new Option("Choose a vault", "", true, true);
    ask.disabled = true;
    select.append(ask);
  }
  for (const v of vaults) select.append(new Option(v.shared ? `${v.name} (shared)` : v.name, v.id, v.id === chosen, v.id === chosen));
  return select;
}

/** Whether a vault still has to be picked; if so, opens the question. */
export function unpicked(select: HTMLSelectElement | null): boolean {
  if (!select || select.value) return false;
  select.focus();
  return true;
}
