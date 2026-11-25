/**
 * Game mode profiles as the settings store them (see
 * `aven_core::game_profiles`, which reads and checks them): one entry a
 * game, by its program's file name, with what game mode does while it is in
 * front. A field left out is what game mode does for every game.
 */
export type GameMode = "usual" | "ignore" | "pages" | "full";

export type GameProfile = {
  exe: string;
  mode: GameMode;
  /** Megabits per second, "0" for none; `null` keeps the usual limit. */
  network: string | null;
};

export const MODES: readonly GameMode[] = ["usual", "ignore", "pages", "full"];
export const NETWORK_LIMITS = ["0", "1", "2", "5", "10", "25", "50"] as const;

const EXE = /^[a-z0-9._ -]{1,60}\.exe$/u;

function list(value: string): unknown[] {
  if (!value) return [];
  try {
    const parsed: unknown = JSON.parse(value);
    return Array.isArray(parsed) ? parsed : [];
  } catch {
    return [];
  }
}

/** The profiles stored; what native would refuse is left out. */
export function readProfiles(value: string): GameProfile[] {
  const profiles: GameProfile[] = [];
  for (const entry of list(value)) {
    if (typeof entry !== "object" || entry === null) continue;
    const { exe, mode, network } = entry as Record<string, unknown>;
    if (typeof exe !== "string" || !EXE.test(exe) || profiles.some((p) => p.exe === exe)) continue;
    profiles.push({
      exe,
      mode: mode === "ignore" || mode === "pages" || mode === "full" ? mode : "usual",
      network:
        typeof network === "string" && (NETWORK_LIMITS as readonly string[]).includes(network)
          ? network
          : null,
    });
  }
  return profiles;
}

/** The games game mode saw, latest first. */
export function readSeen(value: string): string[] {
  return list(value).filter(
    (exe, index, all): exe is string =>
      typeof exe === "string" && EXE.test(exe) && all.indexOf(exe) === index,
  );
}

/** Every game to show: those seen, latest first, then any other with a profile. */
export function gamesShown(seen: string[], profiles: GameProfile[]): string[] {
  return [...seen, ...profiles.map((profile) => profile.exe).filter((exe) => !seen.includes(exe))];
}

/** The program's file name without `.exe`, as people know the game. */
export function gameName(exe: string): string {
  return exe.replace(/\.exe$/u, "");
}

/** The profile of `exe`, or what game mode does for every game. */
export function profileOf(profiles: GameProfile[], exe: string): GameProfile {
  return profiles.find((profile) => profile.exe === exe) ?? { exe, mode: "usual", network: null };
}

/**
 * The stored value once `exe`'s profile changed. A profile back to what game
 * mode does for every game is no profile at all, and leaves the list.
 */
export function withProfile(profiles: GameProfile[], next: GameProfile): string {
  const others = profiles.filter((profile) => profile.exe !== next.exe);
  const kept = next.mode === "usual" && next.network === null ? others : [...others, next];
  return kept.length === 0
    ? ""
    : JSON.stringify(
        kept.map(({ exe, mode, network }) => ({
          exe,
          ...(mode === "usual" ? {} : { mode }),
          ...(network === null ? {} : { network }),
        })),
      );
}

/** The stored lists once `exe` is forgotten: no profile, and not seen. */
export function forget(
  profiles: GameProfile[],
  seen: string[],
  exe: string,
): { profiles: string; seen: string } {
  const left = seen.filter((known) => known !== exe);
  return {
    profiles: withProfile(profiles, { exe, mode: "usual", network: null }),
    seen: left.length === 0 ? "" : JSON.stringify(left),
  };
}
