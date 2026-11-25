import { describe, expect, it } from "vitest";
import {
  forget,
  gameName,
  gamesShown,
  profileOf,
  readProfiles,
  readSeen,
  withProfile,
} from "../lib/game-profiles";

describe("game mode profiles", () => {
  it("reads what native would keep and leaves out the rest", () => {
    const profiles = readProfiles(
      JSON.stringify([
        { exe: "robloxplayerbeta.exe", mode: "pages", network: "5" },
        { exe: "cs2.exe", network: "999" },
        { exe: "Bad.EXE", mode: "full" },
        { exe: "robloxplayerbeta.exe", mode: "ignore" },
      ]),
    );
    expect(profiles).toEqual([
      { exe: "robloxplayerbeta.exe", mode: "pages", network: "5" },
      { exe: "cs2.exe", mode: "usual", network: null },
    ]);
    expect(readProfiles("")).toEqual([]);
    expect(readProfiles("not json")).toEqual([]);
  });

  it("lists the games seen first, then any other with a profile, once each", () => {
    const seen = readSeen(JSON.stringify(["a.exe", "b.exe", "a.exe", "C.exe"]));
    expect(seen).toEqual(["a.exe", "b.exe"]);
    expect(gamesShown(seen, [{ exe: "z.exe", mode: "ignore", network: null }])).toEqual([
      "a.exe",
      "b.exe",
      "z.exe",
    ]);
    expect(gameName("robloxplayerbeta.exe")).toBe("robloxplayerbeta");
  });

  it("stores only what differs from every game, and drops a profile set back to usual", () => {
    const start = withProfile([], { exe: "a.exe", mode: "full", network: null });
    expect(JSON.parse(start)).toEqual([{ exe: "a.exe", mode: "full" }]);
    const profiles = readProfiles(start);
    const limited = withProfile(profiles, { exe: "a.exe", mode: "full", network: "0" });
    expect(JSON.parse(limited)).toEqual([{ exe: "a.exe", mode: "full", network: "0" }]);
    expect(withProfile(readProfiles(limited), { exe: "a.exe", mode: "usual", network: null })).toBe(
      "",
    );
    expect(profileOf([], "new.exe")).toEqual({ exe: "new.exe", mode: "usual", network: null });
  });

  it("forgets a game whole: its profile and its place among the games seen", () => {
    const profiles = readProfiles(JSON.stringify([{ exe: "a.exe", mode: "ignore" }]));
    expect(forget(profiles, ["a.exe", "b.exe"], "a.exe")).toEqual({
      profiles: "",
      seen: JSON.stringify(["b.exe"]),
    });
    expect(forget([], ["a.exe"], "a.exe")).toEqual({ profiles: "", seen: "" });
  });
});
