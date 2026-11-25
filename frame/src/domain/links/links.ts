import { preferences } from "$domain/preferences";
import { commands } from "$shared/ipc/bindings";

/**
 * The address as it is copied: without its trackers while the person keeps
 * links clean. Which parameters track is native's to say; when it cannot
 * answer, the address goes as it was rather than not at all.
 */
export async function linkToCopy(url: string): Promise<string> {
  if (preferences.value("privacy.clean-links") === "false") return url;
  try {
    return (await commands.linkForCopy(url)) ?? url;
  } catch {
    return url;
  }
}

/** Copies a link, cleaned as above; whether it reached the clipboard. */
export async function copyLink(url: string | null | undefined): Promise<boolean> {
  if (!url) return false;
  try {
    await navigator.clipboard.writeText(await linkToCopy(url));
    return true;
  } catch {
    // A denied clipboard is a user-visible no-op, never a chrome failure.
    return false;
  }
}
