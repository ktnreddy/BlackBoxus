import { invoke } from "@tauri-apps/api/core";

/**
 * A site's logo, as the core draws it (crates/app-core/src/logos.rs): one
 * outline on a 24x24 grid, the tile's colour (null for the app's own
 * tile) and the logo's colour on it.
 */
export interface SiteLogo {
  path: string;
  tile: string | null;
  ink: string;
}

// The logos ship inside the app; nothing is fetched from the internet.
const known = new Map<string, Promise<SiteLogo | null>>();
let waiting: { name: string; done: (logo: SiteLogo | null) => void }[] = [];

/** The drawing for a logo name, asked for in one batch per screen update. */
export function siteLogo(name: string): Promise<SiteLogo | null> {
  let logo = known.get(name);
  if (!logo) {
    logo = new Promise((done) => {
      if (waiting.length === 0) queueMicrotask(askForWaiting);
      waiting.push({ name, done });
    });
    known.set(name, logo);
  }
  return logo;
}

async function askForWaiting(): Promise<void> {
  const batch = waiting;
  waiting = [];
  let found: Record<string, SiteLogo> = {};
  try {
    found = await invoke<Record<string, SiteLogo>>("site_logos", { names: batch.map((w) => w.name) });
  } catch {
    // The letter stays; nothing else depends on a logo.
  }
  for (const w of batch) w.done(found[w.name] ?? null);
}
