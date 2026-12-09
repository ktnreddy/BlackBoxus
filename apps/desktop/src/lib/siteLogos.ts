import { invoke } from "@tauri-apps/api/core";

/**
 * A site's logo, drawn by the core (crates/app-core/src/logos.rs): a
 * square PNG and the tile it sits on.
 */
export interface SiteLogo {
  /** A data: URL of the picture. */
  src: string;
  /** "light" for a white tile, "dark" for a pale logo, "full" for a logo
   *  that is itself a square and fills its tile. */
  tile: "light" | "dark" | "full";
  /** For a "full" logo, its edge colour ("#e50914"), behind it, so its
   *  rounded edge shows no white rim. */
  fill: string | null;
}

// Drawn big enough for the item page's tile on a high-density screen.
const SIZE = 128;

// The logos ship inside the app; nothing is fetched from the internet.
const known = new Map<string, Promise<SiteLogo | null>>();
let waiting: { name: string; done: (logo: SiteLogo | null) => void }[] = [];

/** The picture for a logo name, asked for in one batch per screen update. */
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
  let found: Record<string, { png: string; tile: "light" | "dark" | "full"; fill?: string | null }> = {};
  try {
    found = await invoke("site_logos", { names: batch.map((w) => w.name), size: SIZE });
  } catch {
    // The letter stays; nothing else depends on a logo.
  }
  for (const w of batch) {
    const f = found[w.name];
    w.done(f ? { src: `data:image/png;base64,${f.png}`, tile: f.tile, fill: f.fill ?? null } : null);
  }
}
