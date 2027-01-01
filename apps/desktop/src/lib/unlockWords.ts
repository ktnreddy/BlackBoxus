import type { AppStatus } from "./api";

/** The words the screens use for the device's own unlock method. */
export interface UnlockWords {
  /** As a name: "Touch ID" or "Windows Hello". */
  name: string;
  /** At the start of a sentence. */
  Unlock: string;
  /** Mid-sentence. */
  unlock: string;
  /** What the check uses, such as "your fingerprint". */
  yours: string;
  /** What gets enrolled, such as "fingerprints". */
  things: string;
  /** "Mac" or "computer". */
  device: string;
  /** Where it is set up, for "… in {where}". */
  where: string;
  /** The icon to show. */
  icon: "fingerprint" | "hello";
  /** The prompt shown while waiting. */
  waiting: string;
}

export function unlockWords(status: Pick<AppStatus, "hello">): UnlockWords {
  switch (status.hello.kind) {
    case "touch_id":
      return {
        name: "Touch ID",
        Unlock: "Touch ID unlock",
        unlock: "Touch ID unlock",
        yours: "your fingerprint",
        things: "fingerprints",
        device: "Mac",
        where: "System Settings, under Touch ID & Password",
        icon: "fingerprint",
        waiting: "Touch the sensor…",
      };
    default:
      return {
        name: "Windows Hello",
        Unlock: "Windows Hello",
        unlock: "Windows Hello",
        yours: "your face, fingerprint or PIN",
        things: "sign-in methods",
        device: "computer",
        where: "Windows Settings, under Accounts › Sign-in options",
        icon: "hello",
        waiting: "Waiting for Windows Hello…",
      };
  }
}
